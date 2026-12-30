#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_oracle::ingest_atomic_cards_json;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, build_oracle_hydration_map, execute_java_sources_with_hydration,
    execute_single_java_test, execute_single_java_test_with_hydration,
};

#[test]
fn hydrated_top_staples_resolve_effects_subtypes_keywords_and_etb_tapped() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Stoke the Flames");
        addCard(Zone.HAND, playerA, "Chaplain's Blessing");
        addCard(Zone.HAND, playerA, "Boomerang");
        addCard(Zone.HAND, playerA, "Skyline Cascade");
        addCard(Zone.BATTLEFIELD, playerA, "Colossal Dreadmaw");
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stoke the Flames", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Chaplain's Blessing");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Boomerang", "Silvercoat Lion");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Skyline Cascade");
        assertLife(playerB, 16);
        assertLife(playerA, 25);
        assertGraveyardCount(playerA, "Stoke the Flames", 1);
        assertGraveyardCount(playerA, "Chaplain's Blessing", 1);
        assertGraveyardCount(playerA, "Boomerang", 1);
        assertPermanentCount(playerB, "Silvercoat Lion", 0);
        assertHandCount(playerB, "Silvercoat Lion", 1);
        assertTapped(playerA, "Skyline Cascade", true);
        assertAbility(playerA, "Colossal Dreadmaw", TrampleAbility.getInstance(), true);
        assertSubtype(playerA, "Colossal Dreadmaw", SubType.DINOSAUR);
    "#;
    let res = execute_single_java_test(
        "g156_hydrated.java",
        "G156::hydrated_staples",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 10);
}

#[test]
fn disfigure_and_redcap_melee_kill_small_creatures_via_sba() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Disfigure");
        addCard(Zone.HAND, playerA, "Redcap Melee");
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Disfigure", "Silvercoat Lion");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Redcap Melee", "Grizzly Bears");
        assertPermanentCount(playerB, "Silvercoat Lion", 0);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerA, "Disfigure", 1);
        assertGraveyardCount(playerA, "Redcap Melee", 1);
        assertGraveyardCount(playerB, 2);
    "#;
    let res = execute_single_java_test(
        "g156_sba.java",
        "G156::removal_sba",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 5);
}

#[test]
fn atomic_cards_json_hydration_overlays_oracle_keywords_and_subtypes_deterministically() {
    let atomic_json = r#"{
        "data": {
            "Thraben Inspector": [{
                "name": "Thraben Inspector",
                "layout": "normal",
                "manaCost": "{W}",
                "type": "Creature - Human Soldier",
                "power": "1",
                "toughness": "2",
                "keywords": ["Vigilance"],
                "text": "Vigilance"
            }],
            "Mind Stone": [{
                "name": "Mind Stone",
                "layout": "normal",
                "manaCost": "{2}",
                "type": "Artifact",
                "text": "{T}: Add {C}."
            }]
        }
    }"#;
    let compiled = ingest_atomic_cards_json(atomic_json).expect("valid synthetic atomic json");
    let hydration = build_oracle_hydration_map(&compiled);
    assert!(hydration.contains_key("thraben inspector"));
    assert!(hydration.contains_key("mind stone"));

    let empty = BTreeMap::new();
    let empty_hydration = BTreeMap::new();
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Thraben Inspector");
        assertAbility(playerA, "Thraben Inspector", VigilanceAbility.getInstance(), true);
        assertSubtype(playerA, "Thraben Inspector", SubType.SOLDIER);
    "#;

    // Without hydration, Thraben Inspector has no Vigilance -> honest mismatch.
    let unhydrated = execute_single_java_test_with_hydration(
        "g156_json.java",
        "G156::hydration_check",
        "CardTestPlayerBase",
        body,
        &empty,
        &empty_hydration,
    );
    assert_eq!(
        unhydrated.bucket,
        LiveExecBucket::EngineMismatch,
        "{unhydrated:?}"
    );

    // With hydration, Vigilance overlays cleanly -> PASS.
    let hydrated = execute_single_java_test_with_hydration(
        "g156_json.java",
        "G156::hydration_check",
        "CardTestPlayerBase",
        body,
        &empty,
        &hydration,
    );
    assert_eq!(hydrated.bucket, LiveExecBucket::Pass, "{hydrated:?}");

    // Batch digest determinism check.
    let src = format!(
        "class HydrateBatchTest extends CardTestPlayerBase {{ @Test public void t() {{ {body} }} }}"
    );
    let sources = vec![("HydrateBatchTest.java".to_owned(), src)];
    let r1 = execute_java_sources_with_hydration(&sources, None, &hydration);
    let r2 = execute_java_sources_with_hydration(&sources, None, &hydration);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.bucket_counts.get("PASS").copied(), Some(1));
}
