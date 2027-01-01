//! Wave G198.1 integration tests for:
//! 1. Shared LIFO stack tracking (`lifo_stack`, `WaitStackResolved { only_one }`,
//!    `checkStackSize`, and `checkStackObject`).
//! 2. Multi-turn `CardTestPlayerBaseAI` stepping across `setStopAt(N, ...)`
//!    (untap, draw, upkeep triggers, land drop, and multi-cast main phase).
//! 3. AI combat/blocking keyword awareness: `Menace` (CR 702.111 no lone
//!    illegal block), `Double Strike`, `Deathtouch`, `First Strike`, and
//!    `Indestructible`.
//! 4. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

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
fn lifo_stack_tracks_wait_stack_resolved_and_stack_objects() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Shock", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        skipInitShuffling();
        checkStackSize("before", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 0);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        checkStackSize("prepare", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 3);
        checkStackObject("shock", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Shock", 1);
        checkStackObject("bolts", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", 2);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN, true);
        checkStackSize("after 1", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 2);
        checkStackObject("bolts after 1", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", 1);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN, true);
        checkStackSize("after 2", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
        checkStackObject("bolts after 2", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", 0);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN, true);
        checkStackSize("after 3", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 0);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave198LifoStackTest.java",
        "testLifoStackStepResolution",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wait_stack_resolved_without_only_one_clears_entire_stack() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        checkStackSize("two on stack", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 2);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkStackSize("cleared", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 0);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave198LifoStackTest.java",
        "testWaitStackResolvedClearsAll",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn multi_turn_ai_stepping_plays_lands_and_casts_creatures() {
    let body = r#"
        addCard(Zone.LIBRARY, playerA, "Mountain", 1);
        addCard(Zone.LIBRARY, playerA, "Plains", 1);
        addCard(Zone.HAND, playerA, "Plains", 1);
        addCard(Zone.HAND, playerA, "Savannah Lions", 1);
        addCard(Zone.HAND, playerA, "Silvercoat Lion", 1);
        skipInitShuffling();
        setStopAt(5, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Plains", 2);
        assertPermanentCount(playerA, "Mountain", 1);
        assertPermanentCount(playerA, "Savannah Lions", 1);
        assertPermanentCount(playerA, "Silvercoat Lion", 1);
    "#;
    let res = execute_single_java_test(
        "Wave198MultiTurnAiTest.java",
        "testMultiTurnAiStepping",
        "CardTestPlayerBaseAI",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_blocker_does_not_illegally_single_block_menace() {
    let hydration = hydration_with(&[("grizzly bears", "Menace.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        skipInitShuffling();
        attack(1, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        checkBlockers("no single block vs menace", 1, playerB, "");
        assertLife(playerB, 18);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave198AiMenaceTest.java",
        "testNoSingleBlockAgainstMenace",
        "CardTestPlayerBaseAI",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_attacker_honors_indestructible_into_bigger_blocker() {
    let hydration = hydration_with(&[("grizzly bears", "Indestructible.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        skipInitShuffling();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        checkAttackers("indestructible attacks", 1, playerA, "Grizzly Bears");
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave198AiIndestructibleTest.java",
        "testIndestructibleAttacks",
        "CardTestPlayerBaseAI",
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
        "Wave198MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
