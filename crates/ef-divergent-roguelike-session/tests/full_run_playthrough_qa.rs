//! End-to-end scripted playthrough QA gauntlet for `ef-divergent-roguelike-session`.
//!
//! Covers:
//! - Complete 3-Act (3-plane) solo playthrough to `RunPhase::Victory`, exercising
//!   Combat, Elite, Occurrence, CurioShop, Respite, RewardVault, and ActBoss nodes.
//! - Path Blessing drafts & rerolls, Path Resonances, Dual-Path Divergent Equations,
//!   Curios, and exact integer Currency Wars conservation invariants at every step.
//! - 4-player Co-op (`WalletMode::Individual`) Respite trading & fragment transfers.
//! - Deterministic seed replay (identical digests & action logs).
//! - Mid-run JSON checkpoint/resume round-trip matching live session digest.
//! - Defeat / phase-guard / unreachable-node checks confirming zero softlocks.

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    DEFAULT_MAX_DUEL_BOT_STEPS, DivergentRunSession, HsrPath, NodeKind, RunConfig, RunError,
    RunPhase, WalletMode,
};
use ef_mtg_rules::PlayerId;

fn drive_run_to_completion(
    session: &mut DivergentRunSession,
    lead: PlayerId,
) -> (usize, usize, usize, usize) {
    let mut visited_occurrences = 0usize;
    let mut visited_shops = 0usize;
    let mut visited_respites = 0usize;
    let mut visited_vaults = 0usize;

    let mut steps = 0usize;
    while !matches!(session.phase(), RunPhase::Victory | RunPhase::Defeat) {
        steps += 1;
        assert!(steps < 250, "run must terminate without softlocking");

        session
            .verify_invariants()
            .expect("star-map and ledger conservation invariants must hold at every step");

        match session.phase().clone() {
            RunPhase::MapSelection => {
                let reachable = session.reachable_next_nodes();
                assert!(
                    !reachable.is_empty(),
                    "non-terminal MapSelection must never dead-end"
                );
                // Prefer non-combat utility nodes when available to maximize coverage.
                let act_map = session
                    .star_map()
                    .act(session.current_act())
                    .expect("current act map");
                let target = reachable
                    .iter()
                    .copied()
                    .find(|&id| {
                        matches!(
                            act_map.get(id).map(|n| n.kind),
                            Some(
                                NodeKind::Occurrence
                                    | NodeKind::CurioShop
                                    | NodeKind::Respite
                                    | NodeKind::RewardVault
                            )
                        )
                    })
                    .unwrap_or(reachable[0]);
                session
                    .move_to_node(target)
                    .expect("move to reachable node");
            }
            RunPhase::InCombat { .. } => {
                let res = session
                    .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
                    .expect("resolve node duel");
                assert!(!res.summary.is_empty());
            }
            RunPhase::BlessingDraft { player } => {
                let offer = session.active_draft().expect("active draft offer");
                if offer.rerolls_used == 0
                    && session.ledger().balance_for(player) >= offer.reroll_cost + 60
                {
                    let _ = session
                        .reroll_blessing_draft(player)
                        .expect("reroll blessing draft");
                }
                let _ = session
                    .pick_blessing(player, 0)
                    .expect("pick first blessing option");
            }
            RunPhase::OccurrenceChoice { .. } => {
                visited_occurrences += 1;
                let _ = session
                    .choose_occurrence_option(lead, 0)
                    .expect("resolve occurrence choice");
            }
            RunPhase::Shop { .. } => {
                visited_shops += 1;
                if let Some(shop) = session.active_shop()
                    && !shop.curios.is_empty()
                    && session.ledger().balance_for(lead) >= shop.curios[0].price
                {
                    let _ = session.shop_buy_curio(lead, 0).expect("buy shop curio");
                }
                if let Some(shop) = session.active_shop()
                    && !shop.card_packs.is_empty()
                    && !shop.card_packs[0].cards.is_empty()
                    && session.ledger().balance_for(lead) >= shop.card_packs[0].cards[0].shop_price
                {
                    let _ = session.shop_buy_card(lead, 0, 0).expect("buy shop card");
                }
                if let Some(shop) = session.active_shop()
                    && session.ledger().balance_for(lead) >= shop.upgrade_price
                    && let Some(idx) = session
                        .player(lead)
                        .expect("lead player")
                        .deck
                        .iter()
                        .position(|c| !c.upgraded)
                {
                    let _ = session
                        .shop_upgrade_card(lead, idx)
                        .expect("upgrade card at shop");
                }
                session.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                visited_respites += 1;
                let _ = session.respite_heal(lead, 10).expect("respite heal");
                if let Some(idx) = session
                    .player(lead)
                    .expect("lead player")
                    .deck
                    .iter()
                    .position(|c| !c.upgraded)
                {
                    let _ = session
                        .respite_upgrade_card(lead, idx)
                        .expect("respite upgrade");
                }
                session.leave_respite().expect("leave respite");
            }
            RunPhase::RewardVault { .. } => {
                visited_vaults += 1;
                let outcome = session
                    .claim_reward_vault(lead)
                    .expect("claim reward vault");
                assert!(outcome.draft_opened);
            }
            RunPhase::Victory | RunPhase::Defeat => unreachable!(),
        }
    }

    session
        .verify_invariants()
        .expect("final invariants must hold");
    (
        visited_occurrences,
        visited_shops,
        visited_respites,
        visited_vaults,
    )
}

#[test]
fn full_three_act_solo_playthrough_with_resonances_and_equations() {
    let lead = PlayerId(1);
    let mut session =
        DivergentRunSession::new(RunConfig::solo(0x2026_0741, DeckId::BelobogCitadel))
            .expect("create solo run");

    // Seed two HSR Paths to verify Path Resonance (3+) and Divergent Equation evaluation.
    for _ in 0..3 {
        let _ = session
            .grant_path_blessing(lead, HsrPath::Preservation)
            .expect("grant preservation blessing");
        let _ = session
            .grant_path_blessing(lead, HsrPath::Abundance)
            .expect("grant abundance blessing");
    }
    assert!(
        !session.active_resonances(lead).is_empty(),
        "3+ blessings of a path must activate Path Resonance"
    );

    let (occ, shops, respites, vaults) = drive_run_to_completion(&mut session, lead);
    assert_eq!(session.phase(), &RunPhase::Victory);
    assert_eq!(session.current_act(), 3);
    assert!(session.duels_won() >= 3, "must defeat all 3 Act bosses");
    assert!(session.nodes_cleared() >= 18);
    assert!(
        occ + shops + respites + vaults > 0,
        "must visit utility nodes"
    );
    assert!(session.ledger().total_minted >= session.ledger().total_spent);
}

#[test]
fn deterministic_seed_replay_and_mid_run_json_round_trip() {
    let lead = PlayerId(1);
    let cfg = RunConfig::solo(0xCAFE_BABE_1234, DeckId::XianzhouLuofu);
    let mut run_a = DivergentRunSession::new(cfg.clone()).expect("run A");
    let mut run_b = DivergentRunSession::new(cfg).expect("run B");

    let step_once = |session: &mut DivergentRunSession| match session.phase().clone() {
        RunPhase::MapSelection => {
            let next = session.reachable_next_nodes()[0];
            session.move_to_node(next).expect("move");
        }
        RunPhase::InCombat { .. } => {
            let _ = session
                .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
                .expect("duel");
        }
        RunPhase::BlessingDraft { player } => {
            let _ = session.pick_blessing(player, 0).expect("pick");
        }
        RunPhase::OccurrenceChoice { .. } => {
            let _ = session.choose_occurrence_option(lead, 0).expect("occ");
        }
        RunPhase::Shop { .. } => {
            session.leave_shop().expect("leave shop");
        }
        RunPhase::Respite { .. } => {
            session.leave_respite().expect("leave respite");
        }
        RunPhase::RewardVault { .. } => {
            let _ = session.claim_reward_vault(lead).expect("vault");
        }
        RunPhase::Victory | RunPhase::Defeat => {}
    };

    // Advance run A through 4 steps, serialize JSON checkpoint, resume into run_c.
    for _ in 0..4 {
        step_once(&mut run_a);
    }

    let checkpoint_json = serde_json::to_string(&run_a).expect("serialize mid-run session");
    let mut run_c: DivergentRunSession =
        serde_json::from_str(&checkpoint_json).expect("deserialize mid-run session");
    assert_eq!(run_a.replay_digest(), run_c.replay_digest());

    // Advance all three sessions to completion with the exact same policy.
    for _ in 0..4 {
        step_once(&mut run_b);
    }
    assert_eq!(run_a.replay_digest(), run_b.replay_digest());

    let mut guard = 0usize;
    while !matches!(run_a.phase(), RunPhase::Victory | RunPhase::Defeat) {
        guard += 1;
        assert!(guard < 250);
        step_once(&mut run_a);
        step_once(&mut run_b);
        step_once(&mut run_c);
    }

    assert_eq!(run_a.replay_digest(), run_b.replay_digest());
    assert_eq!(run_a.replay_digest(), run_c.replay_digest());
    assert_eq!(run_a.action_log(), run_b.action_log());
    assert_eq!(run_a.action_log(), run_c.action_log());
}

#[test]
fn coop_four_player_individual_wallet_and_respite_trading() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let cfg = RunConfig::coop(
        0x7777_8888,
        vec![
            (p1, "Stelle".to_owned(), DeckId::BelobogCitadel),
            (p2, "March 7th".to_owned(), DeckId::XianzhouLuofu),
            (p3, "Dan Heng".to_owned(), DeckId::PenaconyReverie),
            (p4, "Himeko".to_owned(), DeckId::BelobogCitadel),
        ],
        WalletMode::Individual,
    );
    let mut session = DivergentRunSession::new(cfg).expect("create 4p coop run");

    // Grant blessings to p1 so Respite trading can be exercised if encountered.
    let _ = session
        .grant_path_blessing(p1, HsrPath::Destruction)
        .expect("grant blessing to p1");

    // Walk until Victory or Defeat, verifying invariants and trading on first Respite.
    let mut traded = false;
    let mut guard = 0usize;
    while !matches!(session.phase(), RunPhase::Victory | RunPhase::Defeat) {
        guard += 1;
        assert!(guard < 250, "4p run must finish without softlocking");
        session.verify_invariants().expect("4p invariants");

        match session.phase().clone() {
            RunPhase::MapSelection => {
                let reachable = session.reachable_next_nodes();
                let act_map = session.star_map().act(session.current_act()).expect("act");
                let target = reachable
                    .iter()
                    .copied()
                    .find(|&id| act_map.get(id).map(|n| n.kind) == Some(NodeKind::Respite))
                    .unwrap_or(reachable[0]);
                session.move_to_node(target).expect("move");
            }
            RunPhase::InCombat { .. } => {
                let _ = session
                    .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
                    .expect("coop duel");
            }
            RunPhase::BlessingDraft { player } => {
                let _ = session.pick_blessing(player, 0).expect("pick");
            }
            RunPhase::OccurrenceChoice { .. } => {
                let _ = session.choose_occurrence_option(p1, 0).expect("occ");
            }
            RunPhase::Shop { .. } => {
                session.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                if !traded && !session.player(p1).expect("p1").blessings.is_empty() {
                    let _ = session
                        .respite_trade_blessing(p1, p2, 0)
                        .expect("trade blessing");
                    if session.ledger().balance_for(p1) >= 20 {
                        session
                            .respite_transfer_fragments(p1, p3, 20)
                            .expect("transfer fragments");
                    }
                    // Self-transfer must be rejected cleanly.
                    let self_err = session
                        .respite_trade_blessing(p2, p2, 0)
                        .expect_err("self-transfer must fail");
                    assert!(matches!(self_err, RunError::SelfTransfer { .. }));
                    traded = true;
                }
                session.leave_respite().expect("leave respite");
            }
            RunPhase::RewardVault { .. } => {
                let _ = session.claim_reward_vault(p1).expect("vault");
            }
            RunPhase::Victory | RunPhase::Defeat => unreachable!(),
        }
    }

    assert!(matches!(
        session.phase(),
        RunPhase::Victory | RunPhase::Defeat
    ));
    session.verify_invariants().expect("final 4p invariants");
}

#[test]
fn phase_guards_unreachable_nodes_and_defeat_path_no_softlock() {
    let lead = PlayerId(1);
    let mut cfg = RunConfig::solo(0xDEAD_BEEF, DeckId::BelobogCitadel);
    cfg.starting_hp = 1;
    let mut session = DivergentRunSession::new(cfg).expect("low-hp solo run");

    // Wrong-phase calls must fail cleanly without mutating state.
    let err = session
        .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
        .expect_err("cannot duel in MapSelection");
    assert!(matches!(err, RunError::InvalidPhase { .. }));
    let err = session
        .pick_blessing(lead, 0)
        .expect_err("cannot pick blessing in MapSelection");
    assert!(matches!(err, RunError::InvalidPhase { .. }));
    let err = session
        .leave_shop()
        .expect_err("cannot leave shop in MapSelection");
    assert!(matches!(err, RunError::InvalidPhase { .. }));

    // Unreachable Act 3 boss node must be rejected.
    let act3_boss = session.star_map().acts[2].boss;
    let err = session
        .move_to_node(act3_boss)
        .expect_err("cannot jump to Act 3 boss");
    assert!(matches!(err, RunError::NodeNotReachable { .. }));

    // With 1 HP and zero shields, the first combat duel defeats the party cleanly.
    let first_node = session.reachable_next_nodes()[0];
    session
        .move_to_node(first_node)
        .expect("move to first node");
    if let RunPhase::InCombat { .. } = session.phase() {
        let _ = session
            .resolve_node_duel(DEFAULT_MAX_DUEL_BOT_STEPS)
            .expect("resolve low-hp combat");
        if session.player(lead).expect("lead").hp == 0 {
            assert_eq!(session.phase(), &RunPhase::Defeat);
            assert!(session.reachable_next_nodes().is_empty());
        }
    }
    session
        .verify_invariants()
        .expect("invariants must hold after defeat or recovery");
}
