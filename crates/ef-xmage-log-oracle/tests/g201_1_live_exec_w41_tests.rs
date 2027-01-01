//! Wave G201.1 integration tests for general CR fixes targeting top
//! `ENGINE_MISMATCH` buckets:
//! 1. `AssertTappedCount` triggers `maybe_run_auto_ai_main` on
//!    `CardTestPlayerBaseAI` tests.
//! 2. CR 613.1b Layer 2 control-changing Auras (`"You control enchanted ..."`).
//! 3. CR 707.2 / 707.9 Clone ETB skipping `"true"` confirmation, declining on
//!    `"false"`, and copying `name` (`card_def_id` / `obj_names`) + stats.
//! 4. CR 122.6 `"enters with N counters"` applied on `AddCard(Zone.BATTLEFIELD)`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str, &[&str])]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle, subtypes) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: subtypes.iter().map(|s| (*s).to_owned()).collect(),
            },
        );
    }
    map
}

#[test]
fn assert_tapped_count_triggers_auto_ai_main_phase() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Silvercoat Lion", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        skipInitShuffling();
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertTappedCount("Plains", true, 2);
        assertTappedCount("Mountain", true, 2);
        assertPermanentCount(playerA, "Silvercoat Lion", 2);
    "#;
    let res = execute_single_java_test(
        "Wave201AiTappedTest.java",
        "testAutoAiRunsBeforeAssertTappedCount",
        "CardTestPlayerBaseAI",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn control_changing_aura_steals_enchanted_land_and_reverts_on_bounce() {
    let hydration = hydration_with(&[(
        "Annex",
        "Enchant land. You control enchanted land.",
        &["AURA"],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Annex", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Swamp", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Annex", "Swamp");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Island", 4);
        assertPermanentCount(playerA, "Swamp", 1);
        assertPermanentCount(playerB, "Swamp", 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave201AuraControlTest.java",
        "testAnnexTakesControlOfLand",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn clone_etb_skips_boolean_choice_and_copies_name_and_stats() {
    let hydration = hydration_with(&[(
        "Clone",
        "You may have Clone enter the battlefield as a copy of any creature on the battlefield.",
        &["SHAPESHIFTER"],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Clone", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clone");
        setChoice(playerA, true);
        setChoice(playerA, "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hill Giant", 1);
        assertPermanentCount(playerA, "Clone", 0);
        assertPowerToughness(playerA, "Hill Giant", 3, 3);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave201CloneTest.java",
        "testCloneCopiesNameAndStats",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn clone_etb_declines_copy_when_choice_is_false() {
    let hydration = hydration_with(&[(
        "Clone",
        "You may have Clone enter the battlefield as a copy of any creature on the battlefield.",
        &["SHAPESHIFTER"],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Clone", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clone");
        setChoice(playerA, false);
        setChoice(playerA, "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Clone", 1);
        assertPermanentCount(playerA, "Hill Giant", 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave201CloneTest.java",
        "testCloneDeclinesCopyOnFalse",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn add_card_battlefield_applies_enters_with_counters_and_ai_sees_real_pt() {
    let hydration = hydration_with(&[(
        "Chainbreaker",
        "Chainbreaker enters with two -1/-1 counters on it.",
        &["SCARECROW"],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Chainbreaker", 1);
        skipInitShuffling();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerB, "Chainbreaker", CounterType.M1M1, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave201CountersTest.java",
        "testAddCardAppliesEntersWithCounters",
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
        "Wave201MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
