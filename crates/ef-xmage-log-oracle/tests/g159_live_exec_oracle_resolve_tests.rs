#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn hydrated_corpus_cards_contains_160_plus_pure_ascii_entries() {
    assert!(HYDRATED_CORPUS_CARDS.len() >= 160);
    for c in HYDRATED_CORPUS_CARDS {
        assert!(c.name.is_ascii());
        assert_eq!(c.name, c.name.to_ascii_lowercase());
        assert!(c.oracle_text.is_ascii());
    }
}

#[test]
fn card_test_player_base_ai_auto_runs_main_phase_and_casts_creature() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Silvercoat Lion");
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Silvercoat Lion", 1);
    "#;
    let res = execute_single_java_test(
        "CastCreaturesTest.java",
        "CastCreaturesTest::testSimpleCast",
        "CardTestPlayerBaseAI",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 1);
}

#[test]
fn resolves_tokens_discard_flicker_ping_sacrifice_and_dual_lands() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Raise the Alarm");
        addCard(Zone.HAND, playerA, "Raven's Crime");
        addCard(Zone.HAND, playerB, "Plains");
        addCard(Zone.BATTLEFIELD, playerA, "Prodigal Pyromancer");
        addCard(Zone.BATTLEFIELD, playerA, "Carrion Feeder");
        addCard(Zone.BATTLEFIELD, playerA, "Volcanic Island");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Raise the Alarm");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Raven's Crime", playerB);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: {this} deals 1 damage", playerB);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice a creature");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {U}.");
        assertPermanentCount(playerA, "Soldier Token", 2);
        assertHandCount(playerB, 0);
        assertGraveyardCount(playerB, 1);
        assertLife(playerB, 19);
        assertManaPool(playerA, ManaType.BLUE, 1);
    "#;
    let res = execute_single_java_test(
        "g159_effects.java",
        "G159::effects",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 5);
}

#[test]
fn supports_die_roll_command_zone_check_hand_check_attackers_and_disable_auto_pay() {
    let body = r#"
        disableManaAutoPayment(playerA);
        setDieRollResult(playerA, 6);
        addCard(Zone.BATTLEFIELD, playerA, "Balduvian Bears");
        attack(1, playerA, "Balduvian Bears");
        checkAttackers("bear attacks", 1, playerA, "Balduvian Bears");
        assertCommandZoneCount(playerA, "Balduvian Bears", 0);
        checkHandCardCount("empty hand", 1, PhaseStep.BEGIN_COMBAT, playerA, "Lightning Bolt", 0);
    "#;
    let res =
        execute_single_java_test("g159_top10.java", "G159::top10", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 3);
}
