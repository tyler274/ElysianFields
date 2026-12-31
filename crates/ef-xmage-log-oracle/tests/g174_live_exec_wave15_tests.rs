//! Wave G174.1 integration tests for alias-prefixed mana/ping abilities,
//! Nykthos devotion mana source, Argent Dais exile activation, Royal Assassin
//! activated destroy, Bile Urchin sacrifice drain, Hypnotic Grifter connive,
//! and trailing `addTarget` lookahead for `target destroy`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn alias_prefixed_mana_and_ping_abilities_execute() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain@mana", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Embermage Goblin@goblin", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion@lion", 1);

        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "@mana.2 {T}: Add {R}");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "@goblin.1 {T}: {this} deals", "@lion");

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertPermanentCount(playerB, "Silvercoat Lion", 1);
    "#;
    let res = execute_single_java_test(
        "Wave15AliasTest.java",
        "testAliasManaAndPing",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn nykthos_devotion_mana_source_taps_and_adds_mana() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Nykthos, Shrine to Nyx", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 3);

        setChoice(playerA, "Green");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, {T}: Choose a color. Add an amount of mana");

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertTapped("Nykthos, Shrine to Nyx", true);
    "#;
    let res = execute_single_java_test(
        "Wave15ManaSourcesTest.java",
        "testNykthosDevotion",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn royal_assassin_destroys_tapped_creature() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Royal Assassin", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Prodigal Pyromancer", 1);

        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerB, "{T}: {this} deals 1 damage to ", playerA);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Destroy target tapped creature.", "Prodigal Pyromancer");

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertGraveyardCount(playerB, "Prodigal Pyromancer", 1);
        assertTapped("Royal Assassin", true);
    "#;
    let res = execute_single_java_test(
        "Wave15DestroyTest.java",
        "testRoyalAssassinDestroy",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn argent_dais_exiles_target_and_bile_urchin_drains_life() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Argent Dais", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Bile Urchin", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm", 1);

        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, {T}, Sacrifice another creature", "Craw Wurm");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice Bile Urchin: Target player loses 1 life.", playerB);

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertExileCount("Craw Wurm", 1);
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test(
        "Wave15DaisUrchinTest.java",
        "testDaisAndUrchin",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn hypnotic_grifter_connives_and_trailing_add_target_feeds_destroy() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Hypnotic Grifter", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.HAND, playerA, "Ledger Shredder", 1);
        addCustomEffect_TargetDestroy(playerA, 1);
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion", 1);

        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{3}");
        setChoice(playerA, "Ledger Shredder");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target destroy");
        addTarget(playerA, "Silvercoat Lion");

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertCounterCount("Hypnotic Grifter", CounterType.P1P1, 1);
        assertGraveyardCount(playerA, "Ledger Shredder", 1);
        assertGraveyardCount(playerB, "Silvercoat Lion", 1);
    "#;
    let res = execute_single_java_test(
        "Wave15ConniveDestroyTest.java",
        "testConniveAndTrailingTarget",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
