//! Integration tests for Wave G160.1 live batch executor AI combat,
//! expanded hydrated card catalog, and Top-12 unsupported call execution.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn hydrated_catalog_exceeds_460_unique_ascii_entries() {
    assert!(
        HYDRATED_CORPUS_CARDS.len() >= 460,
        "expected >= 460 hydrated staples, got {}",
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
fn ai_combat_declares_attackers_and_blockers_deterministically() {
    let body_atk = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Balduvian Bears", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Arbor Elf", 1);
        checkAttackers("x2 attack", 1, playerA, "Balduvian Bears", "Balduvian Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20);
        assertLife(playerB, 20 - 2 - 2);
    "#;
    let res = execute_single_java_test(
        "AI/AttackAndBlockByAITest.java",
        "test_Attack_2_big_vs_1_small",
        "CardTestPlayerBaseAI",
        body_atk,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");

    let body_hold = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Arbor Elf", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Balduvian Bears", 1);
        checkAttackers("no attack", 1, playerA, "");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20);
        assertLife(playerB, 20);
    "#;
    let res_hold = execute_single_java_test(
        "AI/AttackAndBlockByAITest.java",
        "test_Attack_1_small_vs_1_big",
        "CardTestPlayerBaseAI",
        body_hold,
    );
    assert_eq!(res_hold.bucket, LiveExecBucket::Pass, "got: {res_hold:?}");

    let body_block = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Piker", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Spectral Bears", 1);
        attack(1, playerA, "Goblin Piker", playerB);
        checkBlockers("x1 optimal blocker", 1, playerB, "Spectral Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res_blk = execute_single_java_test(
        "AI/AttackAndBlockByAITest.java",
        "test_Block_optimal",
        "CardTestPlayerBaseAI",
        body_block,
    );
    assert_eq!(res_blk.bucket, LiveExecBucket::Pass, "got: {res_blk:?}");
}

#[test]
fn top12_tokens_flashback_sacrifice_equip_and_dynamic_exprs() {
    let body_tokens = r#"
        addCard(Zone.HAND, playerA, "Raise the Alarm", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Raise the Alarm");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTokenCount(playerA, "Soldier Token", 2);
        assertLife(playerA, currentGame.getStartingLife());
    "#;
    let res_tok = execute_single_java_test(
        "TokensTest.java",
        "testRaiseTheAlarmTokens",
        "CardTestPlayerBase",
        body_tokens,
    );
    assert_eq!(res_tok.bucket, LiveExecBucket::Pass, "got: {res_tok:?}");

    let body_flashback = r#"
        addCard(Zone.GRAVEYARD, playerA, "Lingering Souls", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Flashback");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertExileCount(playerA, "Lingering Souls", 1);
        assertTokenCount(playerA, "Spirit Token", 2);
    "#;
    let res_fb = execute_single_java_test(
        "FlashbackTest.java",
        "testLingeringSoulsFlashback",
        "CardTestPlayerBase",
        body_flashback,
    );
    assert_eq!(res_fb.bucket, LiveExecBucket::Pass, "got: {res_fb:?}");

    let body_sac = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mind Stone", 1);
        addCard(Zone.LIBRARY, playerA, "Plains", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}, {T}, Sacrifice");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Mind Stone", 1);
        assertHandCount(playerA, "Plains", 1);
    "#;
    let res_sac = execute_single_java_test(
        "SacrificeTest.java",
        "testMindStoneSacDraw",
        "CardTestPlayerBase",
        body_sac,
    );
    assert_eq!(res_sac.bucket, LiveExecBucket::Pass, "got: {res_sac:?}");

    let body_equip = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Bonesplitter", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip {1}", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAttachedTo(playerA, "Bonesplitter", "Grizzly Bears", true);
    "#;
    let res_eq = execute_single_java_test(
        "EquipTest.java",
        "testBonesplitterEquip",
        "CardTestPlayerBase",
        body_equip,
    );
    assert_eq!(res_eq.bucket, LiveExecBucket::Pass, "got: {res_eq:?}");

    let body_target_amt = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addTargetAmount(playerA, "Grizzly Bears", 3);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt");
        setChoiceAmount(playerA, 3);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res_amt = execute_single_java_test(
        "TargetAmountTest.java",
        "testAddTargetAmountAndChoiceAmount",
        "CardTestPlayerBase",
        body_target_amt,
    );
    assert_eq!(res_amt.bucket, LiveExecBucket::Pass, "got: {res_amt:?}");
}

#[test]
fn planeswalker_combat_routes_honestly_and_rejects_unknown_defender() {
    let body_pw = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Jace Beleren", 1);
        addCounters(1, PhaseStep.UPKEEP, playerB, "Jace Beleren", CounterType.LOYALTY, 3);
        attack(1, playerA, "Grizzly Bears", "Jace Beleren");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerB, "Jace Beleren", CounterType.LOYALTY, 1);
    "#;
    let res_pw = execute_single_java_test(
        "PlaneswalkerCombatTest.java",
        "testAttackPlaneswalker",
        "CardTestPlayerBase",
        body_pw,
    );
    assert_eq!(res_pw.bucket, LiveExecBucket::Pass, "got: {res_pw:?}");

    let body_bad_def = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        attack(1, playerA, "Grizzly Bears", "Nonexistent Target");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 20);
    "#;
    let res_bad = execute_single_java_test(
        "PlaneswalkerCombatTest.java",
        "testRejectUnknownDefender",
        "CardTestPlayerBase",
        body_bad_def,
    );
    assert_eq!(
        res_bad.bucket,
        LiveExecBucket::UnsupportedCall,
        "expected honest reject, got: {res_bad:?}"
    );
    assert_eq!(res_bad.primary_reason, "unmodeled_defender_target");
}
