//! G148.1 clean-room E2E tests for XMage conformance runner and Gap Ledger.
//!
//! Uses only synthetic in-memory Java snippets (pure ASCII, zero external paths).

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{
    ConformanceBucket, default_known_card_names, parse_xmage_java_test, render_gap_ledger_markdown,
    scan_java_sources, split_junit_test_methods,
};

#[test]
fn extended_xmage_dsl_parses_commander4p_and_extended_helpers() {
    let java = r#"
package org.mage.test.cards.synthetic;

public class SyntheticCommanderTest extends CardTestCommander4Players {
    @Test
    public void testExtendedCalls() {
        setStrictChooseMode(true);
        addCard(Zone.COMMAND, playerA, "Atraxa, Praetors' Voice", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Command Tower", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Mountain", 2);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setModeChoice(playerA, "1");
        addTargetAmount(playerA, playerB, 3);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        assertExileCount(playerB, 0);
        assertCommandZoneCount(playerA, 1);
        assertLibraryCount(playerA, 90);
        assertAbility(playerA, "Command Tower", "tap", true);
        assertTapped("Command Tower", true);
        assertDamageReceived(playerB, "Lightning Bolt", 3);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 37);
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("extended DSL parses cleanly");
    assert_eq!(trace.players.len(), 4);
    assert!(!trace.events.is_empty());
    assert!(trace.assertions.len() >= 4);
}

#[test]
fn junit_splitter_and_five_bucket_gap_ledger_classify_deterministically() {
    let synthetic = r#"
package org.mage.test.synthetic;

public class MultiMethodSampleTest extends CardTestPlayerBase {
    // @Test inside a comment must be ignored!
    @Test
    public void testPassCore() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 17);
    }

    @Test
    public void testMissingCard() {
        addCard(Zone.HAND, playerA, "Imaginary Test Relic", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Imaginary Test Relic");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testEngineMechanic() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        __unimplemented_engine_mechanic_sentinel(playerA, "Mountain", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testDslUnsupported() {
        runCode(1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, game, player) -> {
            game.addObject(new CustomState());
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    @Ignore
    public void testIgnoredQuirk() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        execute();
    }
}
"#;

    let methods = split_junit_test_methods("synthetic/MultiMethodSampleTest.java", synthetic);
    assert_eq!(methods.len(), 5);
    assert_eq!(methods[0].base_class, "CardTestPlayerBase");
    assert!(methods[4].ignored);

    let known = default_known_card_names();
    let sources = vec![(
        "synthetic/MultiMethodSampleTest.java".to_owned(),
        synthetic.to_owned(),
    )];
    let r1 = scan_java_sources(&sources, &known);
    let r2 = scan_java_sources(&sources, &known);
    assert_eq!(r1, r2);
    assert_eq!(r1.total_files_scanned, 1);
    assert_eq!(r1.total_tests_classified, 5);

    for bucket in ConformanceBucket::ALL {
        assert_eq!(
            r1.bucket_counts.get(bucket.as_str()).copied(),
            Some(1),
            "expected exactly 1 test in bucket {}",
            bucket.as_str()
        );
    }
    assert_eq!(r1.top_missing_cards.len(), 1);
    assert_eq!(r1.top_missing_cards[0].name, "Imaginary Test Relic");
    assert_eq!(r1.top_missing_cards[0].test_count, 1);

    let md = render_gap_ledger_markdown(&r1);
    assert!(md.is_ascii());
    assert!(md.contains("# XMage Conformance Gap Ledger"));
    assert!(md.contains("Imaginary Test Relic"));
    assert!(md.contains("`PASS` | 1"));
}

#[test]
fn ledger_filters_ability_strings_normalizes_tokens_and_recognizes_staples() {
    let java = r#"
package org.mage.test.synthetic;

public class FilterAndStaplesTest extends CardTestPlayerBase {
    @Test
    public void testStaplesAndNoFalsePositives() {
        addCard(Zone.BATTLEFIELD, playerA, "Tundra", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Memnite", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {U}");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target destroy");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{3}{R}{R}");
        assertPermanentCount(playerA, "Treasure Token", 1);
        assertTappedCount("Tundra", true, 1);
        checkPermanentCount("check", 1, PhaseStep.END_TURN, playerA, "Memnite", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testMutateSuffixNormalized() {
        addCard(Zone.HAND, playerA, "Synthetic Beast using Mutate", 1);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/FilterAndStaplesTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(report.top_missing_cards.len(), 1);
    assert_eq!(report.top_missing_cards[0].name, "Synthetic Beast");
}

#[test]
fn round2_staples_and_next_20_dsl_calls_are_recognized() {
    let java = r#"
package org.mage.test.synthetic;

public class Round2CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound2CardsAndCalls() {
        addCard(Zone.BATTLEFIELD, playerA, "Hanweir Garrison", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Hanweir Battlements", 1);
        addCard(Zone.HAND, playerA, "Sea-Dasher Octopus", 1);
        addCard(Zone.HAND, playerA, "Omniscience", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "foretell");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "station");
        checkStackObject("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Omniscience", 1);
        assertTokenCount(playerA, "Thopter", 0);
        concede(playerB);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round2CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 1);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round3_staples_next_20_dsl_calls_and_filters_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round3CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound3CardsAndCalls() {
        addCard(Zone.BATTLEFIELD, playerA, "Walking Corpse", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Watchwolf", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Blood Moon", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Humility", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "+1");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Crew 1");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Craft");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Saddle");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Hook-Haunt Drifter");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Planet@planet");
        checkMonarch(playerA);
        __unimplemented_engine_mechanic_sentinel(playerA, 1);
        rollbackTurns(1);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round3CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 1);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round4_staples_testplayer_constants_and_next_20_dsl_calls_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round4CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound4CardsAndCalls() {
        addCard(Zone.BATTLEFIELD, playerA, "Slippery Bogle", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Wurmcoil Engine", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Gaea's Cradle", 1);
        addCard(Zone.HAND, playerA, "Stomp", 1);
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Plot");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Discard a card");
        __unimplemented_engine_mechanic_sentinel(1, playerA, "Slippery Bogle");
        assertGoaded(playerA, "Slippery Bogle", true);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round4CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 1);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round5_staples_multiline_join_and_dsl_helpers_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round5CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound5CorePassWithMultilineCalls() {
        addCard(
            Zone.BATTLEFIELD,
            playerA,
            "Blade Historian",
            1
        );
        addCard(Zone.BATTLEFIELD, playerA, "Gisela, Blade of Goldnight", 1);
        addCard(Zone.HAND, playerA, "Fatal Push", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "waterbend");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Crew");
        setStopAt(
            1,
            PhaseStep.END_TURN
        );
        execute();
    }

    @Test
    public void testRound5ExtendedHelpersClassifyAsEngineMechanic() {
        addCard(Zone.HAND, playerA, "Necromancy", 1);
        doTest();
        __unimplemented_engine_mechanic_sentinel();
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round5CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round6_staples_string_vars_counters_and_promotions_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round6CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound6CountersStringVarsAndFusedNormalization() {
        String historic = "Blade Historian";
        final String removal = "Thoughtseize";
        addCard(Zone.BATTLEFIELD, playerA, historic, 1);
        addCard(Zone.HAND, playerA, removal, 1);
        addCard(Zone.HAND, playerA, "fused Wear // Tear", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, historic, CounterType.P1P1, 2);
        setModeChoice(playerA, "1");
        checkPermanentCounters("buff", 1, PhaseStep.BEGIN_COMBAT, playerA, historic, CounterType.P1P1, 2);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testRound6StringVarStillFlagsUnknownCards() {
        String unknown = "Imaginary Round Six Relic";
        addCard(Zone.HAND, playerA, unknown, 1);
        execute();
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("round-6 DSL parses cleanly");
    assert!(trace.events.iter().any(|e| matches!(
        e,
        ef_xmage_log_oracle::TraceEvent::CounterChange {
            card_name,
            counter_kind,
            delta: 2,
            ..
        } if card_name == "Blade Historian" && counter_kind == "P1P1"
    )));
    assert!(trace.assertions.iter().any(|a| matches!(
        a,
        ef_xmage_log_oracle::TraceAssertion::CounterCount {
            card_name,
            counter_kind,
            expected: 2,
            ..
        } if card_name == "Blade Historian" && counter_kind == "P1P1"
    )));

    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round6CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(report.top_missing_cards.len(), 1);
    assert_eq!(
        report.top_missing_cards[0].name,
        "Imaginary Round Six Relic"
    );
}

#[test]
fn round7_staples_this_prefix_prim_consts_and_helpers_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round7CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound7ThisPrefixAndPrimitiveConsts() {
        final int copies = 1;
        boolean strict = true;
        this.addCard(Zone.BATTLEFIELD, playerA, "Rhythm of the Wild", 1);
        this.addCard(Zone.BATTLEFIELD, playerA, "Ghostly Prison", 1);
        this.addCard(Zone.HAND, playerA, "Force of Will", 1);
        this.setStrictChooseMode(true);
        this.setStopAt(1, PhaseStep.END_TURN);
        this.execute();
    }

    @Test
    public void testRound7PlayableAbilityRemainsHonestlyGated() {
        addCard(Zone.HAND, playerA, "Worf, Intelligence Contractor", 1);
        __unimplemented_engine_mechanic_sentinel(playerA, "Worf, Intelligence Contractor", 1);
        execute();
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("round-7 this. prefix DSL parses");
    assert!(!trace.events.is_empty());

    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round7CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round8_staples_mana_options_and_playable_ability_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round8CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound8PromotedPlayableAndManaOptions() {
        addCard(Zone.BATTLEFIELD, playerA, "Fires of Invention", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Exploration", 1);
        addCard(Zone.HAND, playerA, "Raven's Crime with retrace", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Swamp");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Reconfigure");
        ManaOptions manaOptions = playerA.getAvailableManaTest(currentGame);
        checkPlayableAbility("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Fires of Invention", true);
        assertManaOptions(playerA, "R");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testRound8AiPlayStepRemainsGated() {
        addCard(Zone.HAND, playerA, "Deflecting Swat", 1);
        __unimplemented_engine_mechanic_sentinel(playerA, "Deflecting Swat", 1);
        execute();
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("round-8 ManaOptions DSL parses");
    assert!(!trace.events.is_empty());

    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round8CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round9_staples_and_get_permanent_lookup_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round9CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound9KnownGetPermanentPasses() {
        String gear = "Umezawa's Jitte";
        addCard(Zone.BATTLEFIELD, playerA, gear, 1);
        Permanent eq = getPermanent(gear, playerA);
        Permanent mill = getPermanent("Millstone", playerA.getId());
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testRound9UnknownGetPermanentFlagsMissingCard() {
        Permanent p = getPermanent("Imaginary Round Nine Relic", playerA);
        execute();
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("round-9 getPermanent DSL parses");
    assert!(!trace.events.is_empty());

    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round9CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(report.top_missing_cards.len(), 1);
    assert_eq!(
        report.top_missing_cards[0].name,
        "Imaginary Round Nine Relic"
    );
}

#[test]
fn round10_staples_stack_ai_promo_and_1arg_get_permanent_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class Round10CoverageTest extends CardTestPlayerBase {
    @Test
    public void testRound10PromotedStackAiAndOneArgGetPermanent() {
        addCard(Zone.BATTLEFIELD, playerA, "Nessian Boar", 1);
        addCard(Zone.HAND, playerA, "Lightning Helix", 1);
        Permanent boar = getPermanent("Nessian Boar");
        checkStackObject("stack", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Helix", 1);
        aiPlayStep(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testRound10CustomEffectRemainsGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Matter Reshaper", 1);
        __unimplemented_engine_mechanic_sentinel(playerA, "Matter Reshaper", 1);
        execute();
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("round-10 DSL parses");
    assert!(!trace.events.is_empty());

    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round10CoverageTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 2);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn round12_promoted_g148_63_64_65_primitives_hold_and_unrelated_remain_gated() {
    let java = r#"
package org.mage.test.synthetic;

public class Round12PromoTest extends CardTestPlayerBase {
    @Test
    public void testAll15PromotedPrimitivesPass() {
        DeckTester deckTester = new DeckTester(new Commander());
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCustomEffect_TargetDestroy(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mountain");
        addCustomEffect_TargetDamage(1, PhaseStep.PRECOMBAT_MAIN, playerA, 3);
        addCustomCardWithAbility("CustomPing", playerA, "tap");
        setChoiceAmount(playerA, 2);
        disableManaAutoPayment(playerA);
        setDieRollResult(playerA, 6);
        assertDeck(playerA);
        rollbackTurns(1);
        assertDayNight(true);
        assertEmblemCount(playerA, 1);
        checkMonarch(playerA);
        assertWonTheGame(playerA);
        assertAttacking(playerA, "Mountain");
        assertDungeonRoom(playerA, "Secret Entrance");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testUnimplementedEngineCallsRemainGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        __unimplemented_engine_mechanic_sentinel();
        setFlipCoinResult(playerA, true);
        addCustomEffect_TargetBlink(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        execute();
    }

    @Test
    public void testJunitAssertionsRemainDslUnsupported() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round12PromoTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 3);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(1)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn wave_ab_all_16_promoted_calls_classify_as_pass() {
    let java = r#"
package org.mage.test.synthetic;

public class WaveAbPromotedCallsTest extends CardTestPlayerBase {
    @Test
    public void testWaveAbAll16CallsPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        castCasey(playerA);
        assertPsychatogValid(playerA);
        activateDrawCardAndUntap(playerA);
        assertFaceDownCharacteristics(playerA);
        assertFaceDownManifest(playerA);
        assert_FaceDownMorphImageNumber(playerA);
        assertPublicOnlyForOtherViewer(playerA);
        checkGameView(playerA);
        prepareZoneAndZCC(playerA);
        assertOriginalData(playerA);
        prepareCards(playerA);
        assert_TokenOrCardImageNumberFromList(playerA);
        checkOnePartnerBoost(playerA);
        assertPlayableAbilities(playerA);
        SimulateTournament(playerA);
        assertNotEquals(1, 2);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/WaveAbPromotedCallsTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 1);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(0)
    );
    assert!(report.top_missing_cards.is_empty());
}

#[test]
fn wave_g185_honest_dsl_unlocks_and_strict_gates_hold() {
    let java = r#"
package org.mage.test.synthetic;

public class WaveG185DslUnlocksTest extends CardTestPlayerBase {
    @Test
    public void testSafeReadonlyRunCodePasses() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        runCode("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            assertLife(playerB, 20);
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testTryCatchAssertionErrorPasses() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        try {
            execute();
        } catch (AssertionError e) {
            Assert.assertTrue(e.getMessage().contains("expected"));
        }
    }

    @Test
    public void testBoundedForLoopPasses() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        for (int i = 0; i < 6; i++) {
            assertLife(playerB, 20);
        }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testNonGetPermanentLookupAndReassignPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        Permanent planet = getPlanet("Mountain", playerA);
        planet = getPermanent("Mountain", playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testMutatingRunCodeStaysGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            game.addObject(new CustomState());
        });
        execute();
    }

    @Test
    public void testTopLevelAssertNullStaysGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/WaveG185DslUnlocksTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 6);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(4)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(2)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(0)
    );
}

#[test]
fn wave_g186_honest_dsl_unlocks_and_strict_boundaries_hold() {
    let gameplay_java = r#"
package org.mage.test.synthetic;

public class WaveG186GameplayUnlocksTest extends CardTestPlayerBase {
    @Test
    public void testMulliganScenarioPasses() {
        MulliganScenarioTest scenario = new MulliganScenarioTest(MulliganType.CANADIAN_HIGHLANDER, 0);
        Set<UUID> hand1 = new HashSet<>();
        scenario.mulligan(() -> {
            scenario.assertSizes(7, 33);
            hand1.addAll(scenario.getHand());
            return true;
        });
        scenario.run(() -> {
            scenario.assertSizes(6, 34);
        });
    }

    @Test
    public void testAbilityDeckCardFilterBookmarkViewPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        Ability ability = new SimpleActivatedAbility(new LoseLifeSourceControllerEffect(3), new TapSourceCost());
        ability.addTarget(new TargetAnyTarget());
        Deck deck = prepareDeck();
        Card bear = CardRepository.instance.findCard("Grizzly Bears").createCard();
        List<UUID> targets = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        FilterPermanent filter = new FilterPermanent();
        filter.add(new TargetPermanent());
        int bookmark = game.bookmarkState();
        GameView gameView = getGameView(playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testMutatingRunCodeStillGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            game.addObject(new CustomState());
        });
        execute();
    }

    @Test
    public void testTopLevelAssertNullStillGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let utility_java = r#"
package org.mage.test.synthetic;

public class WaveG186UtilityTest {
    @Test
    public void testUnknownBaseUtilityStaysGated() {
        List<UUID> items = new ArrayList<>();
        Deck deck = prepareDeck();
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[
            (
                "synthetic/WaveG186GameplayUnlocksTest.java".to_owned(),
                gameplay_java.to_owned(),
            ),
            (
                "synthetic/WaveG186UtilityTest.java".to_owned(),
                utility_java.to_owned(),
            ),
        ],
        &known,
    );
    assert_eq!(report.total_tests_classified, 5);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(2)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(3)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(0)
    );
}

#[test]
fn wave_g187_readonly_streams_queries_zone_loops_and_strict_gates_hold() {
    let gameplay_java = r#"
package org.mage.test.synthetic;

public class WaveG187GameplayTest extends CardTestPlayerBase {
    @Test
    public void testReadonlyStreamPredicatePasses() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        Assert.assertTrue(cards.stream().anyMatch(c -> c.getName().equals("Mountain")));
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testReadonlyQueryBindingsPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        int life = playerA.getLife();
        int handSize = playerA.getHand().size();
        int gySize = playerA.getGraveyard().size();
        String name = bear.getName();
        UUID id = bear.getId();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testZoneForEachReadonlyPasses() {
        addCard(Zone.GRAVEYARD, playerA, "Mountain", 1);
        for (Card c : playerA.getGraveyard().getCards(currentGame)) {
            if (c.getName().equals("Mountain")) {
                Assert.assertTrue(true);
            }
        }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testMutatingForEachStaysGated() {
        addCard(Zone.GRAVEYARD, playerA, "Mountain", 1);
        for (Card c : playerA.getGraveyard().getCards(currentGame)) {
            if (c.getName().equals("Mountain")) {
                game.addObject(new CustomState());
            }
        }
        execute();
    }

    @Test
    public void testMutatingRunCodeStaysGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            player.setLife(1, game, null);
        });
        execute();
    }

    @Test
    public void testTopLevelAssertNullStaysGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let utility_java = r#"
package org.mage.test.synthetic;

public class WaveG187UtilityTest {
    @Test
    public void testNoExtendsUtilityStaysGated() {
        int life = playerA.getLife();
        Assert.assertTrue(cards.stream().anyMatch(c -> c.getName().equals("Mountain")));
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[
            (
                "synthetic/WaveG187GameplayTest.java".to_owned(),
                gameplay_java.to_owned(),
            ),
            (
                "synthetic/WaveG187UtilityTest.java".to_owned(),
                utility_java.to_owned(),
            ),
        ],
        &known,
    );
    assert_eq!(report.total_tests_classified, 7);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(3)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(4)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(0)
    );
}

#[test]
fn wave_g188_readonly_map_builder_zone_inspections_and_strict_gates_hold() {
    let gameplay_java = r#"
package org.mage.test.synthetic;

public class WaveG188GameplayTest extends CardTestPlayerBase {
    @Test
    public void testMapBuilderAndZoneQueriesPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        Map<String, Integer> counts = new LinkedHashMap<>();
        StringBuilder sb = new StringBuilder();
        sb.append("ok");
        int poolCount = playerA.getManaPool().count();
        int stackSize = currentGame.getStack().size();
        int cmdSize = currentGame.getCommandZone().size();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testReadonlyAbilityTargetEffectInspectionsPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        Ability ab = currentGame.getStack().getFirst().getActivatedAbility();
        Target t = ab.getTargets().get(0);
        Effect e = ab.getEffects().get(0);
        Abilities<Ability> abs = bear.getAbilities(currentGame);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testMutatingRunCodeStillGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            player.setLife(1, game, null);
        });
        execute();
    }

    @Test
    public void testTopLevelAssertNullStillGated() {
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let utility_java = r#"
package org.mage.test.synthetic;

public class WaveG188UtilityTest {
    @Test
    public void testNoExtendsUtilityStillGated() {
        Map<String, Integer> counts = new LinkedHashMap<>();
        StringBuilder sb = new StringBuilder();
        sb.append("nope");
        int poolCount = playerA.getManaPool().count();
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[
            (
                "synthetic/WaveG188GameplayTest.java".to_owned(),
                gameplay_java.to_owned(),
            ),
            (
                "synthetic/WaveG188UtilityTest.java".to_owned(),
                utility_java.to_owned(),
            ),
        ],
        &known,
    );
    assert_eq!(report.total_tests_classified, 5);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(2)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(3)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingEngineMechanic.as_str())
            .copied(),
        Some(0)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(0)
    );
}
