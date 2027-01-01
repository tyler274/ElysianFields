//! Wave G195.1 integration tests for:
//! 1. `addTarget(player, TestPlayer.TARGET_SKIP)` skip parity (matching
//!    `addTargetAmount`).
//! 2. CR 601.2i cast triggers (`whenever you cast a spell / instant or sorcery
//!    / noncreature / creature / artifact / enchantment`) reusing
//!    `TriggerExecCtx` / `exec_trigger_clause_effects`.
//! 3. CR 701.12 Fight (`exec_fight`) dealing mutual effective power damage
//!    with SBA cleanup.
//! 4. Spell draw fallback (`ir_drew_cards`) including `"each player draws"`.
//! 5. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str)]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: Vec::new(),
            },
        );
    }
    map
}

#[test]
fn add_target_skips_target_skip_sentinel() {
    let hydration = hydration_with(&[("giant growth", "You gain 3 life.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        addTarget(playerA, TestPlayer.TARGET_SKIP);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 23);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave195TargetSkipTest.java",
        "testTargetSkipIgnored",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cast_triggers_fire_for_noncreature_and_instant_sorcery() {
    let hydration = hydration_with(&[
        (
            "grizzly bears",
            "Whenever you cast an instant or sorcery spell, create a 1/1 red Elemental creature token.",
        ),
        (
            "silvercoat lion",
            "Whenever you cast a noncreature spell, it deals 2 damage to each opponent.",
        ),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Elemental Token", 1);
        assertLife(playerB, 15);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave195CastTriggerTest.java",
        "testCastTriggersFire",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn noncreature_cast_trigger_ignores_creature_spells() {
    let hydration = hydration_with(&[(
        "silvercoat lion",
        "Whenever you cast a noncreature spell, it deals 2 damage to each opponent.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 20);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave195CastTriggerTest.java",
        "testNoncreatureTriggerIgnoresCreature",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn fight_spell_deals_mutual_power_damage_and_destroys_lethal() {
    let hydration = hydration_with(&[(
        "giant growth",
        "Target creature you control fights target creature you don't control.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth", "Serra Angel^Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Serra Angel", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave195FightTest.java",
        "testFightMutualDamage",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn spell_draw_fallback_handles_each_player_draws() {
    let hydration = hydration_with(&[("unsummon", "Each player draws a card.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.LIBRARY, playerA, "Forest");
        addCard(Zone.LIBRARY, playerB, "Plains");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertHandCount(playerB, 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave195EachDrawTest.java",
        "testEachPlayerDraws",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn honest_mismatch_and_unhydrated_heliod_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test(
        "Wave195MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
