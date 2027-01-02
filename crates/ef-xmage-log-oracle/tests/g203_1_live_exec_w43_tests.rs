//! Wave G203.1 integration tests for general CR / harness fixes:
//! 1. CR 305.1 `checkPlayableAbility("Play <land>")` allows graveyard land
//!    drops when a permanent grants `"you may play lands from your graveyard"`.
//! 2. CR 702.34 / 702.138 `checkPlayableAbility("Cast <card> using flashback")`
//!    strips cast-mode suffixes before looking up oracle text, MV, and colors.
//! 3. CR 601.2f `checkPlayableAbility` requires all colors for multicolor
//!    spells without off-color activated abilities.
//! 4. CR 707.2 AI fallback on Clone ETB picks the highest-power other creature
//!    when no choice is scripted.
//! 5. CR 701.10 `run_ai_main_phase` triggers counter doublers on ETB while
//!    skipping `-1/-1` counters on own permanents.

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
fn check_playable_allows_land_from_graveyard_with_crucible() {
    let hydration = hydration_with(&[(
        "Crucible of Worlds",
        "You may play lands from your graveyard.",
        &[],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Crucible of Worlds", 1);
        addCard(Zone.GRAVEYARD, playerA, "Forest", 1);
        skipInitShuffling();
        checkPlayableAbility("play forest from gy", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Forest", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave203CrucibleTest.java",
        "testPlayLandFromGraveyard",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_strips_flashback_suffix_for_graveyard_lookup() {
    let hydration = hydration_with(&[(
        "Faithless Looting",
        "Draw two cards, then discard two cards. Flashback {2}{R}.",
        &[],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        addCard(Zone.GRAVEYARD, playerA, "Faithless Looting", 1);
        skipInitShuffling();
        checkPlayableAbility("flashback", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Faithless Looting using flashback", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave203FlashbackTest.java",
        "testCheckPlayableFlashback",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_rejects_multicolor_spell_missing_required_color() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Terminate", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 2);
        skipInitShuffling();
        checkPlayableAbility("missing red", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Terminate", false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave203MulticolorTest.java",
        "testMissingColorRejected",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_clone_etb_picks_highest_power_creature_when_unscripted() {
    let hydration = hydration_with(&[(
        "Clone",
        "You may have Clone enter the battlefield as a copy of any creature on the battlefield.",
        &["SHAPESHIFTER"],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Clone", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clone");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hill Giant", 1);
        assertPowerToughness(playerA, "Hill Giant", 3, 3);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave203AiCloneTest.java",
        "testAiClonePicksBiggestCreature",
        "CardTestPlayerBaseAI",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_main_phase_doubles_positive_counters_on_etb() {
    let hydration = hydration_with(&[(
        "Deepglow Skate",
        "When Deepglow Skate enters, double the number of each kind of counter on any number of target permanents.",
        &["FISH"],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Deepglow Skate", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 2);
        skipInitShuffling();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 4);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave203AiDoubleTest.java",
        "testAiDoubleCountersOnEtb",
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
        "Wave203MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
