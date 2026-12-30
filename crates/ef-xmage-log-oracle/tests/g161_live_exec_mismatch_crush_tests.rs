//! Integration tests for Wave G161.2 live batch executor mismatch reduction,
//! expanded 750+ hydrated catalog, Aura CR 704.5m SBA cleanup, ETB/dies triggers,
//! AI combat blocker phases, and checkHandCount/checkPermanentTapped/Count.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn hydrated_catalog_exceeds_750_unique_ascii_entries() {
    assert!(
        HYDRATED_CORPUS_CARDS.len() >= 750,
        "expected >= 750 hydrated staples, got {}",
        HYDRATED_CORPUS_CARDS.len()
    );
    let mut seen = BTreeSet::new();
    for spec in HYDRATED_CORPUS_CARDS {
        assert!(spec.name.is_ascii(), "non-ASCII name: {}", spec.name);
        assert_eq!(
            spec.name,
            spec.name.to_ascii_lowercase(),
            "name must be lowercase: {}",
            spec.name
        );
        assert!(
            seen.insert(spec.name),
            "duplicate hydrated card name: {}",
            spec.name
        );
        assert!(
            spec.oracle_text.is_ascii(),
            "non-ASCII oracle text on {}",
            spec.name
        );
    }
}

#[test]
fn ai_play_step_declare_blockers_honors_stats_and_deathtouch() {
    let body_basic = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Arbor Elf", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Balduvian Bears", 1);
        attack(1, playerA, "Arbor Elf");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        checkBlockers("x1 blocker", 1, playerB, "Balduvian Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20);
        assertLife(playerB, 20);
        assertGraveyardCount(playerA, "Arbor Elf", 1);
    "#;
    let res = execute_single_java_test(
        "AI/BlockSimulationAITest.java",
        "test_Block_1_small_attacker_vs_1_big_blocker",
        "CardTestPlayerBaseWithAIHelps",
        body_basic,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");

    let body_dt = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Colossal Dreadmaw", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Graveblade Marauder", 1);
        attack(1, playerA, "Colossal Dreadmaw");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        checkBlockers("deathtouch blocker", 1, playerB, "Graveblade Marauder");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Colossal Dreadmaw", 1);
    "#;
    let res_dt = execute_single_java_test(
        "AI/BlockSimulationAITest.java",
        "test_Block_deathtouch",
        "CardTestPlayerBaseWithAIHelps",
        body_dt,
    );
    assert_eq!(res_dt.bucket, LiveExecBucket::Pass, "got: {res_dt:?}");
}

#[test]
fn aura_sba_cleanup_etb_bounce_tokens_and_dies_triggers_execute() {
    let body_aura = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Unholy Strength", 1);
        addCard(Zone.HAND, playerA, "Murder", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unholy Strength", "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerA, "Unholy Strength", 1);
    "#;
    let res_aura = execute_single_java_test(
        "AuraSbaTest.java",
        "testAuraDetachesToGraveyardOnHostDeath",
        "CardTestPlayerBase",
        body_aura,
    );
    assert_eq!(res_aura.bucket, LiveExecBucket::Pass, "got: {res_aura:?}");

    let body_etb = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Man-o'-War", 1);
        addTarget(playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Man-o'-War");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertHandCount(playerB, "Grizzly Bears", 1);
    "#;
    let res_etb = execute_single_java_test(
        "EtbBounceTest.java",
        "testManOWarBounce",
        "CardTestPlayerBase",
        body_etb,
    );
    assert_eq!(res_etb.bucket, LiveExecBucket::Pass, "got: {res_etb:?}");

    let body_dies = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Doomed Dissenter", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Carrion Feeder", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice a creature", "Doomed Dissenter");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Doomed Dissenter", 1);
        assertTokenCount(playerA, "Zombie Token", 1);
        assertCounterCount(playerA, "Carrion Feeder", CounterType.P1P1, 1);
    "#;
    let res_dies = execute_single_java_test(
        "DiesTriggerTest.java",
        "testDoomedDissenterSacrifice",
        "CardTestPlayerBase",
        body_dies,
    );
    assert_eq!(res_dies.bucket, LiveExecBucket::Pass, "got: {res_dies:?}");
}

#[test]
fn check_hand_count_permanent_tapped_count_and_spell_fallbacks() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mana Vault", 1);
        addCard(Zone.HAND, playerA, "Diabolic Edict", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        checkPermanentTapped("untapped start", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mana Vault", false, 1);
        checkHandCount("before cast", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Diabolic Edict");
        checkPermanentCount("bear sacrificed", 1, PhaseStep.POSTCOMBAT_MAIN, playerB, "Grizzly Bears", 0);
        checkHandCount("after cast", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, 0);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "ChecksAndEdictTest.java",
        "testCheckCallsAndEdict",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
