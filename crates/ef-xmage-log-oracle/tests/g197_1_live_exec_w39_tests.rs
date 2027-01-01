//! Wave G197.1 integration tests for:
//! 1. Multi-occurrence, sentence-scoped word-count parsing in `parse_ping_damage`,
//!    `parse_gain_life`, `parse_lose_life`, `parse_draw_count`, and
//!    `parse_mill_count` (both `"mills "` and imperative `"mill "`).
//! 2. CR 702.41 `affinity for artifacts` generic cost reduction in
//!    `static_spell_cost_reduction` (`CastSpell`, `checkPlayableAbility`, and
//!    `run_ai_main_phase`).
//! 3. `run_ai_main_phase` multi-creature casting (bounded loop), highest-MV
//!    preference, cost-reduction integration, and color-priority land tapping.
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
fn multi_sentence_and_word_count_life_damage_and_mill_parsers() {
    let hydration = hydration_with(&[
        (
            "giant growth",
            "Target creature can't gain hexproof. You gain two life.",
        ),
        (
            "shock",
            "Target opponent can't lose the game. Target opponent loses three life.",
        ),
        ("unsummon", "Mill two cards."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.LIBRARY, playerB, "Plains", 2);
        addCard(Zone.HAND, playerA, "Giant Growth");
        addCard(Zone.HAND, playerA, "Shock");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 22);
        assertLife(playerB, 17);
        assertGraveyardCount(playerB, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave197ParsersTest.java",
        "testWordCountAndMultiSentence",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn abbreviated_activate_ability_handles_imperative_mill() {
    let hydration = hydration_with(&[("grizzly bears", "{T}: Mill two cards.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Forest", 2);
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Mill two cards.");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave197MillActTest.java",
        "testImperativeMillAbility",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn affinity_for_artifacts_reduces_cast_and_playable_cost() {
    let hydration = hydration_with(&[("hill giant", "Affinity for artifacts.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        addCard(Zone.BATTLEFIELD, playerA, "Arcane Signet");
        addCard(Zone.HAND, playerA, "Hill Giant");
        skipInitShuffling();
        checkPlayableAbility("affinity giant", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Hill Giant", true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hill Giant", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave197AffinityTest.java",
        "testAffinityForArtifacts",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_main_phase_casts_multiple_affordable_creatures() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Silvercoat Lion", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Silvercoat Lion", 2);
        assertTappedCount(playerA, "Plains", true, 2);
        assertTappedCount(playerA, "Mountain", true, 2);
    "#;
    let res = execute_single_java_test(
        "Wave197AiMultiCastTest.java",
        "testAiCastsBothCreatures",
        "CardTestPlayerBaseAI",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_main_phase_uses_cost_reduction_and_color_priority() {
    let hydration = hydration_with(&[("hill giant", "Affinity for artifacts.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        addCard(Zone.BATTLEFIELD, playerA, "Arcane Signet");
        addCard(Zone.HAND, playerA, "Hill Giant");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Hill Giant", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave197AiAffinityTest.java",
        "testAiCastsAffinityCreature",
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
        "Wave197MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
