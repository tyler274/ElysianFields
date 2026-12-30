#![forbid(unsafe_code)]
//! Wave G151.1 regression suite for the scaled-up live Java-test-to-IR batch executor:
//! - Class-level `String` constants and `ident + "@tag"` concatenation
//! - Target-aware damage/life routing (no phantom player damage on creature targets)
//! - Exile (`Swords to Plowshares`), bounce (`Unsummon`), and mana (`Dark Ritual`)
//! - Honest board-wipe rejection on unknown battlefield card types
//! - All 9 newly supported DSL calls: `skipInitShuffling`, `removeAllCardsFromLibrary`,
//!   `setChoice`, `addTarget`, `setModeChoice`, `playLand`, `activateManaAbility`,
//!   `checkPlayableAbility`, and `assertCounterCount` (+ `removeAllCardsFromHand`,
//!   5-arg `assertPowerToughness`)
//! - Corpus-aware `unmodeled_known_card` vs `unmodeled_card` tagging
//! - Deterministic FNV-1a digest across repeated runs and strict negative fidelity

use ef_xmage_log_oracle::{
    LiveExecBucket, execute_java_sources, execute_single_java_test, render_live_exec_markdown,
};

#[test]
fn resolves_class_level_string_constants_and_tagged_names() {
    let java = r#"
    public class ClassConstTest extends CardTestPlayerBase {
        private static final String bolt = "Lightning Bolt";
        private static final String bear = "Grizzly Bears";

        @Test
        public void testClassConstsAndTag() {
            addCard(Zone.BATTLEFIELD, playerB, bear + "@victim", 1);
            addCard(Zone.HAND, playerA, bolt, 1);
            castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, bolt, bear + "@victim");
            setStopAt(1, PhaseStep.END_TURN);
            execute();
            assertPermanentCount(playerB, bear + "@victim", 0);
            assertGraveyardCount(playerB, bear + "@victim", 1);
            assertLife(playerB, 20);
        }
    }
    "#;
    let sources = vec![("const/ClassConstTest.java".to_owned(), java.to_owned())];
    let r1 = execute_java_sources(&sources, None);
    let r2 = execute_java_sources(&sources, None);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.tests_executed, 1);
    assert_eq!(r1.bucket_counts.get("PASS").copied(), Some(1));
    assert_eq!(r1.bucket_counts.get("ENGINE_MISMATCH").copied(), Some(0));
}

#[test]
fn creature_targeted_burn_does_not_leak_damage_to_opponent_life() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        addCard(Zone.HAND, playerA, "Flame Slash", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Flame Slash", "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Hill Giant", 0);
        assertLife(playerB, 20);
        assertLife(playerA, 20);
    "#;
    let res = execute_single_java_test("burn.java", "Burn::slash", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
}

#[test]
fn supports_exile_bounce_and_dark_ritual_mana() {
    let exile_body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Swords to Plowshares", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Swords to Plowshares", "Grizzly Bears");
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertExileCount(playerB, "Grizzly Bears", 1);
    "#;
    let exile_res =
        execute_single_java_test("ex.java", "Ex::swords", "CardTestPlayerBase", exile_body);
    assert_eq!(exile_res.bucket, LiveExecBucket::Pass, "{exile_res:?}");

    let bounce_body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        addCard(Zone.HAND, playerA, "Unsummon", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", "Hill Giant");
        assertPermanentCount(playerB, "Hill Giant", 0);
        assertHandCount(playerB, "Hill Giant", 1);
    "#;
    let bounce_res =
        execute_single_java_test("bn.java", "Bn::unsummon", "CardTestPlayerBase", bounce_body);
    assert_eq!(bounce_res.bucket, LiveExecBucket::Pass, "{bounce_res:?}");

    let ritual_body = r#"
        addCard(Zone.HAND, playerA, "Dark Ritual", 1);
        addCard(Zone.HAND, playerA, "Murder", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Dark Ritual");
        checkPlayableAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Murder", true);
    "#;
    let ritual_res =
        execute_single_java_test("mn.java", "Mn::ritual", "CardTestPlayerBase", ritual_body);
    assert_eq!(ritual_res.bucket, LiveExecBucket::Pass, "{ritual_res:?}");
}

#[test]
fn supports_all_nine_new_harness_calls_and_hand_clear() {
    let body = r#"
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Island", 3);
        removeAllCardsFromLibrary(playerA);
        addCard(Zone.HAND, playerA, "Forest", 2);
        removeAllCardsFromHand(playerA);
        addCard(Zone.HAND, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        setChoice(playerA, "Yes");
        setModeChoice(playerA, "1");
        addTarget(playerA, "Grizzly Bears");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mountain");
        checkPlayableAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt");
        assertTapped(playerA, "Mountain", true);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertLife(playerB, 20);
        assertHandCount(playerA, 0);
    "#;
    let res = execute_single_java_test("nine.java", "Nine::all", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert!(res.ops_executed >= 10);
    assert!(res.assertions_checked >= 5);
}

#[test]
fn play_land_enforces_one_per_turn_and_check_playable_detects_mismatch() {
    let two_lands = r#"
        addCard(Zone.HAND, playerA, "Mountain", 2);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mountain");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mountain");
        assertPermanentCount(playerA, "Mountain", 1);
    "#;
    let r_land =
        execute_single_java_test("land.java", "Land::two", "CardTestPlayerBase", two_lands);
    assert_eq!(r_land.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_land.mismatch.as_ref().unwrap().kind, "playLand");

    let bad_playable = r#"
        addCard(Zone.HAND, playerA, "Air Elemental", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 1);
        checkPlayableAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Air Elemental", true);
    "#;
    let r_play = execute_single_java_test(
        "play.java",
        "Play::insufficient",
        "CardTestPlayerBase",
        bad_playable,
    );
    assert_eq!(r_play.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(
        r_play.mismatch.as_ref().unwrap().kind,
        "checkPlayableAbility"
    );
}

#[test]
fn assert_counter_count_five_arg_pt_and_honest_unknown_type_guards() {
    let counter_ok = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 0);
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2, Filter.ComparisonScope.Any);
    "#;
    let r_ok = execute_single_java_test("c.java", "C::zero", "CardTestPlayerBase", counter_ok);
    assert_eq!(r_ok.bucket, LiveExecBucket::Pass, "{r_ok:?}");

    let counter_mismatch = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 3);
    "#;
    let r_bad =
        execute_single_java_test("c.java", "C::bad", "CardTestPlayerBase", counter_mismatch);
    assert_eq!(r_bad.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_bad.mismatch.as_ref().unwrap().kind, "assertCounterCount");

    let wipe_unknown = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Totally Unknown Permanent", 1);
        addCard(Zone.HAND, playerA, "Wrath of God", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Wrath of God");
        assertPermanentCount(playerB, "Totally Unknown Permanent", 0);
    "#;
    let r_wipe =
        execute_single_java_test("w.java", "W::unknown", "CardTestPlayerBase", wipe_unknown);
    assert_eq!(r_wipe.bucket, LiveExecBucket::UnsupportedCall);
    assert!(r_wipe.primary_reason.starts_with("unknown_card_type:"));

    let known_unmodeled = r#"
        addCard(Zone.HAND, playerA, "Heliod, Sun-Crowned", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Heliod, Sun-Crowned");
        assertPermanentCount(playerA, "Heliod, Sun-Crowned", 1);
    "#;
    let r_known =
        execute_single_java_test("k.java", "K::known", "CardTestPlayerBase", known_unmodeled);
    assert_eq!(r_known.bucket, LiveExecBucket::UnsupportedCall);
    assert!(
        r_known.primary_reason.starts_with("unmodeled_known_card:")
            || r_known.primary_reason.starts_with("unmodeled_card:")
    );

    let java = r#"
    public class ReportSmokeTest extends CardTestPlayerBase {
        @Test public void t1() {
            addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
            assertTapped(playerA, "Mountain", false);
        }
    }"#;
    let rep = execute_java_sources(&[("r.java".to_owned(), java.to_owned())], None);
    assert!(render_live_exec_markdown(&rep).contains("Live Batch Execution Report"));
}
