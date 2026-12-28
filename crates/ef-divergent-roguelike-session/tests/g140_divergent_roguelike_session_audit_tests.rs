#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-divergent-roguelike-session`.

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    CurioTriggerEvent, CurrencyLedger, DivergentRunSession, NodeId, NodeKind, RunConfig, RunError,
    RunPhase, RunRng, StarMapGenerator, WalletMode, curio_by_id, discounted_price,
    evaluate_curio_trigger,
};
use ef_mtg_rules::PlayerId;

#[test]
fn next_range_u64_full_span_does_not_overflow_or_div_by_zero() {
    let mut rng = RunRng::new(0x1234_5678_9ABC_DEF0);
    let _ = rng.next_range_u64(0, u64::MAX);
    assert_eq!(rng.next_range_u64(5, 5), 5);
    assert_eq!(rng.next_range_u64(10, 2), 10);
    let bounded = rng.next_range_u64(u64::MAX - 3, u64::MAX);
    assert!(bounded >= u64::MAX - 3);
}

#[test]
fn economy_u128_tax_discount_interest_and_checked_conservation() {
    let expected_half_discount =
        u64::try_from((u128::from(u64::MAX) * 5_000_u128) / 10_000_u128).expect("fits in u64");
    assert_eq!(
        discounted_price(u64::MAX, 5_000),
        u64::MAX - expected_half_discount
    );

    let p1 = PlayerId(1);
    let mut ledger = CurrencyLedger::new(WalletMode::SharedPool, &[p1], 0);
    let (net, tax) = ledger
        .mint_with_tax(p1, u64::MAX, 1_000)
        .expect("exact u128 mint_with_tax succeeds");
    let expected_tax =
        u64::try_from((u128::from(u64::MAX) * 1_000_u128) / 10_000_u128).expect("fits in u64");
    assert_eq!(tax, expected_tax);
    assert_eq!(net, u64::MAX - expected_tax);
    ledger
        .verify_conservation()
        .expect("conservation holds after exact u128 tax");

    let piston = curio_by_id("curio_rubert_empire_piston").expect("piston exists");
    let outcome = evaluate_curio_trigger(&piston, CurioTriggerEvent::OnRewardPayout, u64::MAX);
    let expected_piston_tax =
        u64::try_from((u128::from(u64::MAX) * 1_200_u128) / 10_000_u128).expect("fits in u64");
    assert_eq!(outcome.tax_fragments, expected_piston_tax);

    let mut interest_ledger = CurrencyLedger::new(WalletMode::SharedPool, &[p1], 10_000);
    let interest = interest_ledger
        .accrue_interest(p1, u32::MAX)
        .expect("extreme bonus_interest_bps caps cleanly");
    assert!(interest > 0);
    interest_ledger
        .verify_conservation()
        .expect("conservation holds after extreme interest");

    let tampered = CurrencyLedger {
        mode: WalletMode::SharedPool,
        shared_balance: u64::MAX,
        player_balances: std::collections::BTreeMap::new(),
        total_minted: u64::MAX,
        total_spent: 1,
        total_taxed: 0,
        total_interest: 0,
    };
    assert!(matches!(
        tampered.verify_conservation(),
        Err(RunError::ConservationViolated { .. })
    ));
}

#[test]
fn individual_wallet_overflow_at_session_creation_fails_closed() {
    let cfg = RunConfig {
        seed: 42,
        players: vec![
            (PlayerId(1), "A".to_owned(), DeckId::AstralExpress),
            (PlayerId(2), "B".to_owned(), DeckId::BelobogCitadel),
        ],
        wallet_mode: WalletMode::Individual,
        regular_floors_per_act: 6,
        starting_fragments: (u64::MAX / 2) + 1,
        starting_hp: 40,
    };
    assert!(matches!(
        DivergentRunSession::new(cfg),
        Err(RunError::FragmentOverflow { .. })
    ));
}

#[test]
fn solo_player_id_99_does_not_collide_with_encounter_opponent() {
    let cfg = RunConfig {
        seed: 0x0099_0099,
        players: vec![(PlayerId(99), "Edge Seat".to_owned(), DeckId::AstralExpress)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments: 100,
        starting_hp: 50,
    };
    let mut run = DivergentRunSession::new(cfg).expect("solo run with seat 99 creates cleanly");
    let first = run.reachable_next_nodes()[0];
    run.move_to_node(first).expect("move to first combat node");
    let res = run
        .resolve_node_duel(12)
        .expect("encounter opponent seat avoids PlayerId(99) collision");
    assert!(!res.summary.is_empty());
}

#[test]
fn star_map_verify_invariants_rejects_dangling_cross_act_and_non_forward_edges() {
    let base = StarMapGenerator::generate(0x1111_2222, 6).expect("valid map");

    let mut dangling = base.clone();
    let start_id = dangling.acts[0].start;
    dangling.acts[0]
        .get_mut(start_id)
        .expect("start exists")
        .next
        .push(NodeId {
            act: 1,
            floor: 99,
            lane: 0,
        });
    assert!(matches!(
        dangling.verify_invariants(),
        Err(RunError::MapInvariantViolated { .. })
    ));

    let mut non_forward = base.clone();
    let target_id = non_forward.acts[0]
        .get(start_id)
        .expect("start")
        .next
        .first()
        .copied()
        .expect("edge exists");
    non_forward.acts[0]
        .get_mut(target_id)
        .expect("target exists")
        .next
        .push(start_id);
    assert!(matches!(
        non_forward.verify_invariants(),
        Err(RunError::MapInvariantViolated { .. })
    ));

    let mut cross_act = base;
    let act2_start = cross_act.acts[1].start;
    cross_act.acts[0]
        .get_mut(start_id)
        .expect("start exists")
        .next
        .push(act2_start);
    assert!(matches!(
        cross_act.verify_invariants(),
        Err(RunError::MapInvariantViolated { .. })
    ));
}

#[test]
fn extreme_hp_action_log_cap_and_overhealed_respite_stay_safe() {
    let lead = PlayerId(1);
    let mut cfg = RunConfig::solo(0xBEEF_4096, DeckId::AstralExpress);
    cfg.starting_hp = i32::MAX;
    let mut run = DivergentRunSession::new(cfg).expect("valid max hp run");

    let first = run.reachable_next_nodes()[0];
    run.move_to_node(first).expect("move to first node");
    let _ = run
        .resolve_node_duel(8)
        .expect("combat with i32::MAX hp does not overflow");
    let hp_after_duel = run.player(lead).expect("lead").hp;
    assert!(hp_after_duel > 0 && hp_after_duel < i32::MAX);

    if matches!(run.phase(), RunPhase::BlessingDraft { .. }) {
        let _ = run.pick_blessing(lead, 0).expect("pick blessing");
    }

    // Walk to a Respite node and spam zero-heal calls to verify log bounding.
    let mut entered_respite = false;
    for _ in 0..40 {
        match run.phase().clone() {
            RunPhase::MapSelection => {
                let next = run.reachable_next_nodes();
                let preferred = next
                    .iter()
                    .copied()
                    .find(|id| {
                        run.star_map()
                            .act(id.act)
                            .and_then(|a| a.get(*id))
                            .is_some_and(|n| n.kind == NodeKind::Respite)
                    })
                    .unwrap_or(next[0]);
                let kind = run
                    .star_map()
                    .act(preferred.act)
                    .and_then(|a| a.get(preferred))
                    .map(|n| n.kind);
                run.move_to_node(preferred).expect("move");
                if kind == Some(NodeKind::Respite) {
                    entered_respite = true;
                    break;
                }
            }
            RunPhase::InCombat { .. } => {
                let _ = run.resolve_node_duel(8).expect("duel");
            }
            RunPhase::BlessingDraft { player } => {
                let _ = run.pick_blessing(player, 0).expect("pick");
            }
            RunPhase::OccurrenceChoice { .. } => {
                let _ = run.choose_occurrence_option(lead, 0).expect("occ");
            }
            RunPhase::Shop { .. } => {
                run.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                entered_respite = true;
                break;
            }
            RunPhase::RewardVault { .. } => {
                let _ = run.claim_reward_vault(lead).expect("vault");
            }
            RunPhase::Victory | RunPhase::Defeat => break,
        }
    }
    assert!(entered_respite, "must reach a respite node in Act 1");
    for _ in 0..4_200 {
        let _ = run.respite_heal(lead, 0).expect("zero heal succeeds");
    }
    assert!(
        run.action_log().len() <= 4_096,
        "action log must remain bounded, got {}",
        run.action_log().len()
    );

    // Tampered deserialized state with hp > max_hp must not lose HP on respite_heal.
    let mut val = serde_json::to_value(&run).expect("serialize");
    val["players"][0]["hp"] = serde_json::json!(60);
    val["players"][0]["max_hp"] = serde_json::json!(40);
    let mut tampered: DivergentRunSession = serde_json::from_value(val).expect("deserialize");
    let healed = tampered.respite_heal(lead, 5).expect("respite heal");
    assert_eq!(healed, 0);
    assert_eq!(tampered.player(lead).expect("lead").hp, 60);
}
