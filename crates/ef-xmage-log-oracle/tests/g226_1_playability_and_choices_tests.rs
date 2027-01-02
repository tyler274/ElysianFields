//! Wave G226.1 integration tests for general playability legality,
//! static casting restrictions, kicker/conditional ETB counter gating,
//! and static zone/free-cast permissions inside `live_batch_executor`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn play_land_and_sorcery_timing_enforce_main_phase_and_own_turn() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);

        checkPlayableAbility("land ok t1 main", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Forest", true);
        checkPlayableAbility("land blocked upkeep", 1, PhaseStep.UPKEEP, playerA, "Play Forest", false);
        checkPlayableAbility("land blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Forest", false);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Forest");
        checkPlayableAbility("land used t1", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Play Forest", false);
        checkPlayableAbility("land ok t3", 3, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Forest", true);

        checkPlayableAbility("sorcery ok t1 main", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        checkPlayableAbility("sorcery blocked combat", 1, PhaseStep.BEGIN_COMBAT, playerA, "Cast Grizzly Bears", false);
        checkPlayableAbility("sorcery blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", false);
        checkPlayableAbility("instant ok opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "G226TimingTest.java",
        "testLandAndSorceryTiming",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn activated_ability_checks_color_and_morph_uses_three_generic() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Branchloft Pathway", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.HAND, playerA, "Willbender", 1);

        checkPlayableAbility("white ok", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {W}", true);
        checkPlayableAbility("wrong color blocked", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{R}: Add {W}", false);
        checkPlayableAbility("morph needs 3", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Willbender using Morph", true);
        checkPlayableAbility("morph blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Willbender using Morph", false);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "G226ColorMorphTest.java",
        "testColorAndMorphCost",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn kicker_choice_and_conditional_enters_with_counters_gate_properly() {
    let kicked_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 5);
        addCard(Zone.HAND, playerA, "Aether Figment");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Aether Figment");
        setChoice(playerA, true);

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPermanentCount(playerA, "Aether Figment", 1);
        assertCounterCount("Aether Figment", CounterType.P1P1, 2);
        assertPowerToughness(playerA, "Aether Figment", 3, 3);
    "#;
    let kicked = execute_single_java_test(
        "G226KickerTest.java",
        "testKickedTrue",
        "CardTestPlayerBase",
        kicked_body,
    );
    assert_eq!(kicked.bucket, LiveExecBucket::Pass, "got {kicked:?}");

    let unkicked_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 5);
        addCard(Zone.HAND, playerA, "Aether Figment");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Aether Figment");
        setChoice(playerA, false);

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPermanentCount(playerA, "Aether Figment", 1);
        assertCounterCount("Aether Figment", CounterType.P1P1, 0);
        assertPowerToughness(playerA, "Aether Figment", 1, 1);
    "#;
    let unkicked = execute_single_java_test(
        "G226KickerTest.java",
        "testKickedFalse",
        "CardTestPlayerBase",
        unkicked_body,
    );
    assert_eq!(unkicked.bucket, LiveExecBucket::Pass, "got {unkicked:?}");

    let epoch_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.HAND, playerA, "Epochrasite");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Epochrasite");

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPermanentCount(playerA, "Epochrasite", 1);
        assertCounterCount("Epochrasite", CounterType.P1P1, 0);
    "#;
    let epoch = execute_single_java_test(
        "G226ConditionalCounterTest.java",
        "testConditionalEntersWithFailClosed",
        "CardTestPlayerBase",
        epoch_body,
    );
    assert_eq!(epoch.bucket, LiveExecBucket::Pass, "got {epoch:?}");
}

#[test]
fn split_second_and_static_cast_restrictions_block_illegal_casts() {
    let split_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Volcanic Island", 4);
        addCard(Zone.HAND, playerA, "Sudden Shock");
        addCard(Zone.HAND, playerA, "Counterspell");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sudden Shock", playerB);
        checkPlayableAbility("blocked by split second", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Counterspell", false);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Counterspell", "Sudden Shock");

        setStopAt(1, PhaseStep.END_TURN);
        try {
            execute();
            Assert.fail("must throw");
        } catch (Throwable e) {
        }
    "#;
    let split = execute_single_java_test(
        "G226SplitSecondTest.java",
        "testSplitSecondBlocksCast",
        "CardTestPlayerBase",
        split_body,
    );
    assert_eq!(split.bucket, LiveExecBucket::Pass, "got {split:?}");

    let even_mv_body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Void Winnower");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.HAND, playerA, "Jayemdae Tome");

        checkPlayableAbility("even mv blocked", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Jayemdae Tome", false);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Jayemdae Tome");

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        try {
            execute();
            Assert.fail("must throw");
        } catch (Throwable e) {
        }
    "#;
    let even_mv = execute_single_java_test(
        "G226CantCastTest.java",
        "testEvenMvBlocked",
        "CardTestPlayerBase",
        even_mv_body,
    );
    assert_eq!(even_mv.bucket, LiveExecBucket::Pass, "got {even_mv:?}");
}

#[test]
fn top_of_library_free_cast_and_muldrotha_own_turn_gate() {
    let owtm_body = r#"
        addCard(Zone.HAND, playerA, "One with the Multiverse");
        addCard(Zone.BATTLEFIELD, playerA, "Volcanic Island", 11);
        addCard(Zone.LIBRARY, playerA, "Gray Ogre", 2);
        addCard(Zone.HAND, playerA, "Goblin Piker", 1);

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "One with the Multiverse");
        checkPlayableAbility("free from top", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Gray Ogre", true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Gray Ogre");
        setChoice(playerA, "One with the Multiverse");
        checkPlayableAbility("still has free", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Goblin Piker", true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Goblin Piker");
        setChoice(playerA, "Without paying manacost");
        checkPlayableAbility("no mana no free", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Gray Ogre", false);

        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();

        assertPermanentCount(playerA, "Gray Ogre", 1);
        assertPermanentCount(playerA, "Goblin Piker", 1);
        assertLibraryCount(playerA, "Gray Ogre", 1);
        assertHandCount(playerA, "Goblin Piker", 0);
    "#;
    let owtm = execute_single_java_test(
        "G226OwtmTest.java",
        "testNormalThenFreeWithPermissionChoice",
        "CardTestPlayerBase",
        owtm_body,
    );
    assert_eq!(owtm.bucket, LiveExecBucket::Pass, "got {owtm:?}");

    let muld_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Muldrotha, the Gravetide");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerA, "Mountain");

        checkPlayableAbility("perm ok own turn", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        checkPlayableAbility("land ok own turn", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Mountain", true);
        checkPlayableAbility("perm blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", false);
        checkPlayableAbility("land blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Mountain", false);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let muld = execute_single_java_test(
        "G226MuldrothaTest.java",
        "testOwnTurnGate",
        "CardTestPlayerBase",
        muld_body,
    );
    assert_eq!(muld.bucket, LiveExecBucket::Pass, "got {muld:?}");
}

#[test]
fn review_m1_m2_m3_flash_qualifiers_triggered_top_and_blocked_cast_zone() {
    // M1: Creature-only flash grant (Vivien) allows creatures but not sorceries on opponent's turn;
    // unmodeled qualifier (Aluren "with mana value 3 or less") fails closed.
    let flash_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Vivien, Champion of the Wilds");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 3);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Divination");

        checkPlayableAbility("creature ok opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        checkPlayableAbility("sorcery blocked opp turn", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Divination", false);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let flash_res = execute_single_java_test(
        "G226ReviewM1Test.java",
        "testQualifiedFlash",
        "CardTestPlayerBase",
        flash_body,
    );
    assert_eq!(flash_res.bucket, LiveExecBucket::Pass, "got {flash_res:?}");

    let aluren_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Aluren");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");

        checkPlayableAbility("unmodeled mv qualifier fails closed", 2, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", false);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let aluren_res = execute_single_java_test(
        "G226ReviewM1AlurenTest.java",
        "testAlurenFailsClosed",
        "CardTestPlayerBase",
        aluren_body,
    );
    assert_eq!(
        aluren_res.bucket,
        LiveExecBucket::Pass,
        "got {aluren_res:?}"
    );

    // M2: Unsolved Case / triggered library clause must not grant top-of-library casting permission.
    let trig_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Neera, Wild Mage");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.LIBRARY, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);

        checkPlayableAbility("triggered clause must not allow top cast", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", false);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let trig_res = execute_single_java_test(
        "G226ReviewM2Test.java",
        "testNoFalseTopCastFromTrigger",
        "CardTestPlayerBase",
        trig_body,
    );
    assert_eq!(trig_res.bucket, LiveExecBucket::Pass, "got {trig_res:?}");

    // M3a: Blocked cast must leave the card in hand (never orphan it before legality checks).
    let orphan_body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Void Winnower");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.HAND, playerA, "Jayemdae Tome");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Jayemdae Tome");
        assertHandCount(playerA, "Jayemdae Tome", 1);

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    "#;
    let orphan_res = execute_single_java_test(
        "G226ReviewM3OrphanTest.java",
        "testBlockedCastKeepsCardInHand",
        "CardTestPlayerBase",
        orphan_body,
    );
    assert_eq!(
        orphan_res.bucket,
        LiveExecBucket::EngineMismatch,
        "expected restriction mismatch, got {orphan_res:?}"
    );
    assert_eq!(
        orphan_res.mismatch.as_ref().map(|m| m.kind.as_str()),
        Some("cant_cast_even_mv"),
        "expected cant_cast_even_mv mismatch (not hand count drop), got {orphan_res:?}"
    );

    // M3b: Face-down Morph cast has mana value 0 on the stack (blocked by Void Winnower's even-MV lock).
    let morph_even_body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Void Winnower");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 3);
        addCard(Zone.HAND, playerA, "Willbender");

        checkPlayableAbility("face-down mv 0 blocked as even", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Willbender using Morph", false);

        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    "#;
    let morph_even_res = execute_single_java_test(
        "G226ReviewM3MorphTest.java",
        "testMorphStackMvZeroIsEven",
        "CardTestPlayerBase",
        morph_even_body,
    );
    assert_eq!(
        morph_even_res.bucket,
        LiveExecBucket::Pass,
        "got {morph_even_res:?}"
    );

    // M3c: WaitStackResolved(only_one = true) clears split_second_on_stack.
    let ss_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Volcanic Island", 4);
        addCard(Zone.HAND, playerA, "Sudden Shock");
        addCard(Zone.HAND, playerA, "Counterspell");

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sudden Shock", playerB);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN, true);
        checkPlayableAbility("cleared after single resolve", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Counterspell", true);

        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let ss_res = execute_single_java_test(
        "G226ReviewM3SplitSecondTest.java",
        "testOnlyOneWaitClearsSplitSecond",
        "CardTestPlayerBase",
        ss_body,
    );
    assert_eq!(ss_res.bucket, LiveExecBucket::Pass, "got {ss_res:?}");
}
