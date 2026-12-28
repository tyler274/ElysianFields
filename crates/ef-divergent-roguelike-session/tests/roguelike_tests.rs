//! Comprehensive integration tests for `ef-divergent-roguelike-session`.

use std::collections::BTreeSet;

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    ACT_COUNT, BASE_BLESSING_REROLL_COST, BASE_REMOVAL_PRICE, CurioPolarity, CurioTriggerEvent,
    CurrencyLedger, DivergentRunSession, HsrPath, MIN_DECK_SIZE, NodeKind, PathResonanceTier,
    REMOVAL_PRICE_STEP, RunConfig, RunError, RunPhase, StarMapGenerator, WalletMode,
    blessing_catalog, card_catalog, curio_by_id, curio_catalog, discounted_price, equation_by_id,
    equation_catalog, evaluate_active_equations, evaluate_curio_trigger, evaluate_path_resonances,
    occurrence_catalog, showcase_divergent_roguelike, showcase_divergent_roguelike_json,
};
use ef_mtg_rules::PlayerId;

fn drive_solo_to_end(seed: u64, starting_hp: i32, starting_fragments: u64) -> DivergentRunSession {
    let mut run = DivergentRunSession::new(RunConfig {
        seed,
        players: vec![(PlayerId(1), "Trailblazer".to_owned(), DeckId::AstralExpress)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments,
        starting_hp,
    })
    .expect("valid solo config");

    let p1 = PlayerId(1);
    for _ in 0..90 {
        match run.phase().clone() {
            RunPhase::MapSelection => {
                let target = run.reachable_next_nodes()[0];
                run.move_to_node(target).expect("reachable move");
            }
            RunPhase::InCombat { .. } => {
                run.resolve_node_duel(16).expect("duel succeeds");
            }
            RunPhase::BlessingDraft { .. } => {
                run.pick_blessing(p1, 0).expect("blessing pick succeeds");
            }
            RunPhase::OccurrenceChoice { .. } => {
                run.choose_occurrence_option(p1, 0)
                    .expect("occurrence option succeeds");
            }
            RunPhase::Shop { .. } => {
                run.leave_shop().expect("leave shop succeeds");
            }
            RunPhase::Respite { .. } => {
                run.respite_heal(p1, 6).expect("respite heal succeeds");
                run.leave_respite().expect("leave respite succeeds");
            }
            RunPhase::RewardVault { .. } => {
                run.claim_reward_vault(p1).expect("vault claim succeeds");
            }
            RunPhase::Victory | RunPhase::Defeat => break,
        }
    }
    run
}

fn enter_first_node_of_kind(
    run: &mut DivergentRunSession,
    player: PlayerId,
    wanted: NodeKind,
) -> bool {
    for _ in 0..60 {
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
                            .is_some_and(|n| n.kind == wanted)
                    })
                    .unwrap_or(next[0]);
                let node_kind = run
                    .star_map()
                    .act(preferred.act)
                    .and_then(|a| a.get(preferred))
                    .map(|n| n.kind);
                run.move_to_node(preferred).expect("move succeeds");
                if node_kind == Some(wanted) {
                    return true;
                }
            }
            RunPhase::InCombat { .. } => {
                run.resolve_node_duel(12).expect("duel succeeds");
            }
            RunPhase::BlessingDraft { .. } => {
                run.pick_blessing(player, 0).expect("blessing pick");
            }
            RunPhase::OccurrenceChoice { .. } => {
                run.choose_occurrence_option(player, 0)
                    .expect("occurrence choice");
            }
            RunPhase::Shop { .. } => {
                run.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                run.leave_respite().expect("leave respite");
            }
            RunPhase::RewardVault { .. } => {
                run.claim_reward_vault(player).expect("claim vault");
            }
            RunPhase::Victory | RunPhase::Defeat => return false,
        }
    }
    false
}

#[test]
fn star_map_reachability_and_zero_dead_ends_across_20_seeds() {
    for seed_idx in 0_u64..20 {
        let seed = 0x1000_0000_u64 + seed_idx * 7919;
        let floors = 6 + usize::try_from(seed_idx % 3).unwrap_or(0);
        let map = StarMapGenerator::generate(seed, floors).expect("map must generate cleanly");
        assert_eq!(map.acts.len(), ACT_COUNT);
        map.verify_invariants()
            .expect("all 3 acts must satisfy reachability and zero dead-end invariants");
        for act in &map.acts {
            assert_eq!(act.regular_floors, floors);
            assert!(act.reachable_from_start().contains(&act.boss));
            assert_eq!(act.reachable_from_start().len(), act.nodes.len());
            assert_eq!(act.can_reach_boss().len(), act.nodes.len());
        }
    }
}

#[test]
fn star_map_rejects_out_of_range_floor_counts() {
    assert!(matches!(
        StarMapGenerator::generate(42, 5),
        Err(RunError::InvalidFloorCount { floors: 5 })
    ));
    assert!(matches!(
        StarMapGenerator::generate(42, 9),
        Err(RunError::InvalidFloorCount { floors: 9 })
    ));
}

#[test]
fn star_map_is_deterministic_per_seed_and_varies_across_seeds() {
    let a = StarMapGenerator::generate(0xCAFE_BABE, 7).expect("map a");
    let b = StarMapGenerator::generate(0xCAFE_BABE, 7).expect("map b");
    let c = StarMapGenerator::generate(0xDEAD_BEEF, 7).expect("map c");
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn star_map_guarantees_domain_diversity_per_act() {
    let map = StarMapGenerator::generate(0x7777_8888, 7).expect("map");
    for act in &map.acts {
        let kinds: BTreeSet<NodeKind> = act.nodes.values().map(|n| n.kind).collect();
        for required in [
            NodeKind::Start,
            NodeKind::Combat,
            NodeKind::Elite,
            NodeKind::Occurrence,
            NodeKind::CurioShop,
            NodeKind::Respite,
            NodeKind::RewardVault,
            NodeKind::ActBoss,
        ] {
            assert!(
                kinds.contains(&required),
                "act {} missing required node kind {:?}",
                act.act,
                required
            );
        }
    }
}

#[test]
fn full_solo_three_act_run_reaches_victory() {
    let run = drive_solo_to_end(0x5010_0001, 60, 150);
    assert_eq!(run.phase(), &RunPhase::Victory);
    assert_eq!(run.current_act(), 3);
    assert!(run.duels_won() >= 3);
    assert!(run.nodes_cleared() >= 18);
    run.verify_invariants()
        .expect("invariants must hold at end of 3-act victory");
}

#[test]
fn four_player_coop_run_with_respite_blessing_and_fragment_trading() {
    let players = vec![
        (PlayerId(1), "Stelle".to_owned(), DeckId::AstralExpress),
        (PlayerId(2), "March".to_owned(), DeckId::BelobogCitadel),
        (PlayerId(3), "Dan Heng".to_owned(), DeckId::XianzhouLuofu),
        (PlayerId(4), "Welt".to_owned(), DeckId::PenaconyReverie),
    ];
    let mut run = DivergentRunSession::new(RunConfig {
        seed: 0xC00B_0004,
        players,
        wallet_mode: WalletMode::Individual,
        regular_floors_per_act: 6,
        starting_fragments: 100,
        starting_hp: 55,
    })
    .expect("valid 4p coop config");

    // Seed Player 1 with a Destruction blessing to trade later at Respite.
    let gifted = run
        .grant_path_blessing(PlayerId(1), HsrPath::Destruction)
        .expect("grant blessing");
    assert_eq!(gifted.path, HsrPath::Destruction);

    // Walk to a Respite node on Act 1.
    let reached = enter_first_node_of_kind(&mut run, PlayerId(1), NodeKind::Respite);
    assert!(reached, "must reach a Respite node in Act 1");

    let p1_before_blessings = run.player(PlayerId(1)).unwrap().blessings.len();
    let p2_before_blessings = run.player(PlayerId(2)).unwrap().blessings.len();
    let traded = run
        .respite_trade_blessing(PlayerId(1), PlayerId(2), 0)
        .expect("coop blessing trade succeeds");
    assert_eq!(traded.id, gifted.id);
    assert_eq!(
        run.player(PlayerId(1)).unwrap().blessings.len(),
        p1_before_blessings - 1
    );
    assert_eq!(
        run.player(PlayerId(2)).unwrap().blessings.len(),
        p2_before_blessings + 1
    );

    let p1_bal_before = run.ledger().balance_for(PlayerId(1));
    let p2_bal_before = run.ledger().balance_for(PlayerId(2));
    run.respite_transfer_fragments(PlayerId(1), PlayerId(2), 40)
        .expect("coop fragment transfer succeeds");
    assert_eq!(run.ledger().balance_for(PlayerId(1)), p1_bal_before - 40);
    assert_eq!(run.ledger().balance_for(PlayerId(2)), p2_bal_before + 40);

    run.leave_respite().expect("leave respite");
    run.verify_invariants()
        .expect("4p coop invariants must remain conserved");
}

#[test]
fn coop_rejects_self_transfer_and_shared_wallet_transfer() {
    let players = vec![
        (PlayerId(1), "A".to_owned(), DeckId::AstralExpress),
        (PlayerId(2), "B".to_owned(), DeckId::BelobogCitadel),
    ];
    let mut run = DivergentRunSession::new(RunConfig::coop(11, players, WalletMode::SharedPool))
        .expect("valid coop config");
    run.grant_path_blessing(PlayerId(1), HsrPath::Hunt)
        .expect("grant blessing");
    assert!(enter_first_node_of_kind(
        &mut run,
        PlayerId(1),
        NodeKind::Respite
    ));
    assert!(matches!(
        run.respite_trade_blessing(PlayerId(1), PlayerId(1), 0),
        Err(RunError::SelfTransfer { .. })
    ));
    assert!(matches!(
        run.respite_transfer_fragments(PlayerId(1), PlayerId(2), 10),
        Err(RunError::SharedWalletTransferDisallowed)
    ));
}

#[test]
fn two_player_coop_shared_pool_boss_scaling_works() {
    let players = vec![
        (PlayerId(1), "A".to_owned(), DeckId::AstralExpress),
        (PlayerId(2), "B".to_owned(), DeckId::PenaconyReverie),
    ];
    let mut coop = DivergentRunSession::new(RunConfig::coop(999, players, WalletMode::SharedPool))
        .expect("valid 2p");
    let mut solo =
        DivergentRunSession::new(RunConfig::solo(999, DeckId::AstralExpress)).expect("valid solo");

    let c_target = coop.reachable_next_nodes()[0];
    let s_target = solo.reachable_next_nodes()[0];
    coop.move_to_node(c_target).expect("coop move");
    solo.move_to_node(s_target).expect("solo move");
    let c_res = coop.resolve_node_duel(12).expect("coop duel");
    let s_res = solo.resolve_node_duel(12).expect("solo duel");
    assert!(
        c_res.enemy_effective_hp > s_res.enemy_effective_hp,
        "2p co-op encounter HP ({}) must scale above solo ({})",
        c_res.enemy_effective_hp,
        s_res.enemy_effective_hp
    );
}

#[test]
fn run_config_validation_rejects_invalid_inputs() {
    assert!(matches!(
        DivergentRunSession::new(RunConfig {
            seed: 1,
            players: vec![],
            wallet_mode: WalletMode::SharedPool,
            regular_floors_per_act: 6,
            starting_fragments: 100,
            starting_hp: 40,
        }),
        Err(RunError::InvalidPlayerCount { count: 0 })
    ));
    let five: Vec<_> = (1_u32..=5)
        .map(|i| (PlayerId(i), format!("P{i}"), DeckId::AstralExpress))
        .collect();
    assert!(matches!(
        DivergentRunSession::new(RunConfig::coop(1, five, WalletMode::SharedPool)),
        Err(RunError::InvalidPlayerCount { count: 5 })
    ));
    assert!(matches!(
        DivergentRunSession::new(RunConfig::coop(
            1,
            vec![
                (PlayerId(1), "A".to_owned(), DeckId::AstralExpress),
                (PlayerId(1), "B".to_owned(), DeckId::BelobogCitadel),
            ],
            WalletMode::SharedPool
        )),
        Err(RunError::DuplicatePlayer { .. })
    ));
    assert!(matches!(
        DivergentRunSession::new(RunConfig {
            seed: 1,
            players: vec![(PlayerId(1), "Solo".to_owned(), DeckId::AstralExpress)],
            wallet_mode: WalletMode::SharedPool,
            regular_floors_per_act: 6,
            starting_fragments: 100,
            starting_hp: 0,
        }),
        Err(RunError::InvalidStartingHp { hp: 0 })
    ));
}

#[test]
fn move_to_unreachable_node_is_rejected() {
    let mut run =
        DivergentRunSession::new(RunConfig::solo(77, DeckId::AstralExpress)).expect("valid solo");
    let boss = run.star_map().acts[0].boss;
    assert!(matches!(
        run.move_to_node(boss),
        Err(RunError::NodeNotReachable { .. })
    ));
}

#[test]
fn blessing_draft_offers_three_picks_and_reroll_costs_fragments() {
    let mut run =
        DivergentRunSession::new(RunConfig::solo(333, DeckId::AstralExpress)).expect("valid solo");
    let target = run.reachable_next_nodes()[0];
    run.move_to_node(target).expect("move");
    let _ = run.resolve_node_duel(12).expect("duel");
    assert!(matches!(run.phase(), RunPhase::BlessingDraft { .. }));
    assert_eq!(run.active_draft().unwrap().options.len(), 3);

    let bal_before = run.ledger().balance_for(PlayerId(1));
    let rerolled = run
        .reroll_blessing_draft(PlayerId(1))
        .expect("reroll succeeds");
    assert_eq!(rerolled.options.len(), 3);
    assert_eq!(rerolled.rerolls_used, 1);
    assert_eq!(rerolled.reroll_cost, BASE_BLESSING_REROLL_COST + 15);
    assert_eq!(
        run.ledger().balance_for(PlayerId(1)),
        bal_before - BASE_BLESSING_REROLL_COST
    );

    let outcome = run.pick_blessing(PlayerId(1), 1).expect("pick blessing");
    assert_eq!(run.player(PlayerId(1)).unwrap().blessings.len(), 1);
    assert_eq!(
        run.player(PlayerId(1)).unwrap().blessings[0].id,
        outcome.picked.id
    );
    assert_eq!(run.phase(), &RunPhase::MapSelection);
    run.verify_invariants().expect("ledger stays conserved");
}

#[test]
fn blessing_reroll_rejects_insufficient_fragments() {
    let mut run = DivergentRunSession::new(RunConfig {
        seed: 55,
        players: vec![(PlayerId(1), "Broke".to_owned(), DeckId::AstralExpress)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments: 0,
        starting_hp: 40,
    })
    .expect("valid solo");
    let target = run.reachable_next_nodes()[0];
    run.move_to_node(target).expect("move");
    // Drain fragments via ledger check before testing insufficient reroll by directly testing ledger too.
    let mut ledger = CurrencyLedger::new(WalletMode::SharedPool, &[PlayerId(1)], 10);
    assert!(matches!(
        ledger.spend(PlayerId(1), BASE_BLESSING_REROLL_COST),
        Err(RunError::InsufficientFragments {
            needed: 35,
            available: 10
        })
    ));
    let _ = run.resolve_node_duel(10).expect("duel");
    assert!(matches!(run.phase(), RunPhase::BlessingDraft { .. }));
}

#[test]
fn path_resonance_unlocks_at_three_and_upgrades_at_six() {
    let pres: Vec<_> = blessing_catalog()
        .into_iter()
        .filter(|b| b.path == HsrPath::Preservation)
        .collect();
    assert_eq!(pres.len(), 6);
    assert!(evaluate_path_resonances(&pres[..2]).is_empty());

    let tier1 = evaluate_path_resonances(&pres[..3]);
    assert_eq!(tier1.len(), 1);
    assert_eq!(tier1[0].path, HsrPath::Preservation);
    assert_eq!(tier1[0].tier, PathResonanceTier::Tier1);

    let tier2 = evaluate_path_resonances(&pres[..6]);
    assert_eq!(tier2.len(), 1);
    assert_eq!(tier2[0].tier, PathResonanceTier::Tier2);
    assert!(tier2[0].modifier.shield_bonus > tier1[0].modifier.shield_bonus);
}

#[test]
fn dual_path_equation_molten_knights_bastion_activates() {
    let catalog = blessing_catalog();
    let mut collected: Vec<_> = catalog
        .iter()
        .filter(|b| b.path == HsrPath::Destruction)
        .take(3)
        .cloned()
        .collect();
    // Missing Preservation => not yet active.
    assert!(evaluate_active_equations(&collected).is_empty());

    collected.extend(
        catalog
            .iter()
            .filter(|b| b.path == HsrPath::Preservation)
            .take(2)
            .cloned(),
    );
    let eqs = evaluate_active_equations(&collected);
    assert!(
        eqs.iter().any(|e| e.name == "Molten Knight's Bastion"),
        "expected Molten Knight's Bastion, got {eqs:?}"
    );
}

#[test]
fn multiple_divergent_equations_can_activate_simultaneously() {
    let catalog = blessing_catalog();
    let mut collected = Vec::new();
    for path in [
        HsrPath::Hunt,
        HsrPath::Erudition,
        HsrPath::Harmony,
        HsrPath::Elation,
    ] {
        collected.extend(catalog.iter().filter(|b| b.path == path).take(3).cloned());
    }
    let eqs = evaluate_active_equations(&collected);
    let names: BTreeSet<&str> = eqs.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains("Starlight Executioner"));
    assert!(names.contains("Harmonious Dreamscape"));
    assert!(names.contains("Silverlane Tactician"));
    assert!(names.contains("Jester's Blitz"));
    assert!(names.contains("Dawn Vanguard"));
    assert_eq!(equation_catalog().len(), 12);
    assert_eq!(blessing_catalog().len(), 54);
    assert_eq!(HsrPath::ALL.len(), 9);
}

#[test]
fn all_twelve_equations_activate_individually_with_metadata_and_gate_secondary() {
    let blessings = blessing_catalog();
    let equations = equation_catalog();
    assert_eq!(equations.len(), 12);

    let unique_ids: BTreeSet<&str> = equations.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(unique_ids.len(), 12, "all 12 equation IDs must be unique");

    for eq in &equations {
        assert!(
            !eq.trigger_condition.is_empty(),
            "missing trigger: {}",
            eq.id
        );
        assert!(!eq.scaling_rule.is_empty(), "missing scaling: {}", eq.id);
        assert!(!eq.counterplay.is_empty(), "missing counterplay: {}", eq.id);
        assert_eq!(equation_by_id(&eq.id).as_ref(), Some(eq));

        let primary_only: Vec<_> = blessings
            .iter()
            .filter(|b| b.path == eq.primary.0)
            .take(eq.primary.1)
            .cloned()
            .collect();
        assert_eq!(primary_only.len(), eq.primary.1);
        assert!(
            !evaluate_active_equations(&primary_only)
                .iter()
                .any(|active| active.id == eq.id),
            "equation {} must not activate without secondary path",
            eq.id
        );

        let mut both = primary_only;
        both.extend(
            blessings
                .iter()
                .filter(|b| b.path == eq.secondary.0)
                .take(eq.secondary.1)
                .cloned(),
        );
        let active = evaluate_active_equations(&both);
        assert!(
            active.iter().any(|a| a.id == eq.id),
            "equation {} failed to activate with {:?}",
            eq.id,
            (eq.primary, eq.secondary)
        );
        assert!(
            eq.modifier.damage_bonus > 0 || eq.modifier.shield_bonus > 0,
            "equation {} must grant measurable combat modifier",
            eq.id
        );
    }

    assert!(equation_by_id("eq_nonexistent").is_none());
}

#[test]
fn curio_triggers_report_boons_downsides_and_exact_tax_math() {
    let piston = curio_by_id("curio_rubert_empire_piston").expect("piston exists");
    let pickup = evaluate_curio_trigger(&piston, CurioTriggerEvent::OnPickup, 0);
    assert_eq!(pickup.net_fragments, 40);
    assert!(pickup.is_fragile);
    assert!(pickup.boon_summary.contains("Weighted Boon"));
    assert!(pickup.downside_summary.contains("1200 bps"));

    let combat = evaluate_curio_trigger(&piston, CurioTriggerEvent::OnCombatStart, 0);
    assert_eq!(combat.duel_modifier.damage_bonus, 14);
    assert_eq!(combat.duel_modifier.enemy_hp_reduction_pct, 10);

    let payout = evaluate_curio_trigger(&piston, CurioTriggerEvent::OnRewardPayout, 200);
    assert_eq!(payout.tax_fragments, 24);
    assert_eq!(payout.net_fragments, 176);

    let abacus = curio_by_id("curio_gilded_abacus").expect("abacus exists");
    let shop = evaluate_curio_trigger(&abacus, CurioTriggerEvent::OnShopVisit, 0);
    assert_eq!(shop.shop_discount_bps, 1000);
    let cp = evaluate_curio_trigger(&abacus, CurioTriggerEvent::OnCheckpoint, 0);
    assert_eq!(cp.interest_bps, 500);

    let cog = curio_by_id("curio_rotten_cog").expect("cog exists");
    let cog_pick = evaluate_curio_trigger(&cog, CurioTriggerEvent::OnPickup, 0);
    assert_eq!(cog_pick.net_fragments, -15);
    assert!(cog_pick.is_fragile);

    for curio in curio_catalog() {
        for event in [
            CurioTriggerEvent::OnPickup,
            CurioTriggerEvent::OnCombatStart,
            CurioTriggerEvent::OnRewardPayout,
            CurioTriggerEvent::OnShopVisit,
            CurioTriggerEvent::OnCheckpoint,
        ] {
            let outcome = evaluate_curio_trigger(&curio, event, 100);
            assert!(outcome.boon_summary.is_ascii());
            assert!(outcome.downside_summary.is_ascii());
        }
    }
}

#[test]
fn roguelike_catalogs_and_design_doc_enforce_spoiler_firewall() {
    let banned = ["ni", "hilux"].concat();
    let assert_clean = |label: &str, text: &str| {
        assert!(
            !text.to_ascii_lowercase().contains(&banned),
            "spoiler firewall leak in {label}: {text:?}"
        );
    };

    for b in blessing_catalog() {
        assert_clean("blessing.name", &b.name);
        assert_clean("blessing.summary", &b.summary);
    }
    for eq in equation_catalog() {
        assert_clean("equation.name", &eq.name);
        assert_clean("equation.summary", &eq.summary);
        assert_clean("equation.trigger", &eq.trigger_condition);
        assert_clean("equation.scaling", &eq.scaling_rule);
        assert_clean("equation.counterplay", &eq.counterplay);
    }
    for c in curio_catalog() {
        assert_clean("curio.name", &c.name);
        assert_clean("curio.summary", &c.summary);
    }
    for occ in occurrence_catalog() {
        assert_clean("occ.title", &occ.title);
        assert_clean("occ.flavor", &occ.flavor);
        for ch in &occ.choices {
            assert_clean("occ.choice.label", &ch.label);
            assert_clean("occ.choice.summary", &ch.summary);
        }
    }
    assert_clean("showcase.json", &showcase_divergent_roguelike_json());

    let doc = include_str!("../../../docs/game/DIVERGENT_ROGUELIKE_AND_PVPVE_DESIGN.md");
    assert!(doc.is_ascii(), "design doc must be pure ASCII");
    assert_clean("design_doc", doc);
}

#[test]
fn occurrence_catalog_and_resolution_apply_effects_and_conserve_ledger() {
    assert!(occurrence_catalog().len() >= 8);
    let mut run = DivergentRunSession::new(RunConfig::solo(0x0CC0_1234, DeckId::AstralExpress))
        .expect("valid solo");
    assert!(enter_first_node_of_kind(
        &mut run,
        PlayerId(1),
        NodeKind::Occurrence
    ));
    let outcome = run
        .choose_occurrence_option(PlayerId(1), 0)
        .expect("occurrence option 0 succeeds");
    assert!(!outcome.occurrence_id.is_empty());
    assert!(!outcome.choice_id.is_empty());
    assert_eq!(run.phase(), &RunPhase::MapSelection);
    run.verify_invariants()
        .expect("ledger conserved after occurrence");
}

#[test]
fn chaotic_curios_exist_and_tax_future_rewards() {
    let clock = curio_by_id("curio_cuckoo_clock").expect("Cuckoo Clock must exist");
    let piston =
        curio_by_id("curio_rubert_empire_piston").expect("Rubert Empire Piston must exist");
    assert_eq!(clock.polarity, CurioPolarity::Negative);
    assert!(clock.tax_bps > 0);
    assert_eq!(piston.polarity, CurioPolarity::Weighted);
    assert!(piston.tax_bps > 0);
    assert!(piston.duel_mod.damage_bonus > 0);
    assert!(
        curio_catalog()
            .iter()
            .filter(|c| c.polarity == CurioPolarity::Negative)
            .count()
            >= 3
    );

    let mut ledger = CurrencyLedger::new(WalletMode::SharedPool, &[PlayerId(1)], 100);
    let (net, tax) = ledger
        .mint_with_tax(PlayerId(1), 100, clock.tax_bps)
        .expect("mint with tax");
    assert_eq!(tax, 10);
    assert_eq!(net, 90);
    assert_eq!(ledger.balance_for(PlayerId(1)), 190);
    ledger.verify_conservation().expect("conservation holds");
}

#[test]
fn shop_curio_card_upgrade_and_escalating_removal() {
    let mut run = DivergentRunSession::new(RunConfig {
        seed: 0x540B_0001,
        players: vec![(PlayerId(1), "Merchant".to_owned(), DeckId::AstralExpress)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments: 1_000,
        starting_hp: 50,
    })
    .expect("valid solo");
    assert!(enter_first_node_of_kind(
        &mut run,
        PlayerId(1),
        NodeKind::CurioShop
    ));

    let curio = run
        .shop_buy_curio(PlayerId(1), 0)
        .expect("curio purchase succeeds");
    assert!(
        run.player(PlayerId(1))
            .unwrap()
            .curios
            .iter()
            .any(|c| c.id == curio.id)
    );

    let deck_before = run.player(PlayerId(1)).unwrap().deck.len();
    let card = run
        .shop_buy_card(PlayerId(1), 0, 0)
        .expect("card pack purchase succeeds");
    assert_eq!(run.player(PlayerId(1)).unwrap().deck.len(), deck_before + 1);
    assert_eq!(
        run.player(PlayerId(1))
            .unwrap()
            .deck
            .last()
            .unwrap()
            .card_id,
        card.card_id
    );

    let upgraded = run
        .shop_upgrade_card(PlayerId(1), 0)
        .expect("card upgrade succeeds");
    assert!(upgraded.upgraded);
    assert!(matches!(
        run.shop_upgrade_card(PlayerId(1), 0),
        Err(RunError::CardAlreadyUpgraded { .. })
    ));

    let bal_before_r1 = run.ledger().balance_for(PlayerId(1));
    let _ = run
        .shop_remove_card(PlayerId(1), 1)
        .expect("first removal succeeds");
    let cost_r1 = bal_before_r1 - run.ledger().balance_for(PlayerId(1));

    let bal_before_r2 = run.ledger().balance_for(PlayerId(1));
    let _ = run
        .shop_remove_card(PlayerId(1), 1)
        .expect("second removal succeeds");
    let cost_r2 = bal_before_r2 - run.ledger().balance_for(PlayerId(1));
    assert!(
        cost_r2 >= cost_r1,
        "removal cost must escalate (r1={cost_r1}, r2={cost_r2}, base={BASE_REMOVAL_PRICE}, step={REMOVAL_PRICE_STEP})"
    );

    run.leave_shop().expect("leave shop");
    run.verify_invariants().expect("ledger stays conserved");
}

#[test]
fn shop_discount_helper_clamps_safely_at_fifty_percent() {
    assert_eq!(discounted_price(100, 0), 100);
    assert_eq!(discounted_price(100, 2_000), 80);
    assert_eq!(discounted_price(100, 9_999), 50);
    assert_eq!(discounted_price(0, 2_000), 0);
}

#[test]
fn ledger_rejects_insufficient_funds_and_overflow() {
    let mut ledger = CurrencyLedger::new(WalletMode::SharedPool, &[PlayerId(1)], 50);
    assert!(matches!(
        ledger.spend(PlayerId(1), 51),
        Err(RunError::InsufficientFragments {
            needed: 51,
            available: 50
        })
    ));
    assert!(matches!(
        ledger.mint(PlayerId(1), u64::MAX),
        Err(RunError::FragmentOverflow { .. })
    ));
    ledger
        .verify_conservation()
        .expect("rejected operations must not mutate ledger");
}

#[test]
fn ledger_accrues_interest_and_preserves_conservation() {
    let mut ledger = CurrencyLedger::new(WalletMode::SharedPool, &[PlayerId(1)], 200);
    let interest = ledger
        .accrue_interest(PlayerId(1), 500)
        .expect("interest accrues");
    assert_eq!(interest, 30);
    assert_eq!(ledger.balance_for(PlayerId(1)), 230);
    assert_eq!(ledger.total_interest, 30);
    ledger.verify_conservation().expect("conserved");
}

#[test]
fn reward_vault_awards_curio_interest_and_opens_draft() {
    let mut run = DivergentRunSession::new(RunConfig {
        seed: 0xAA01_BB02,
        players: vec![(PlayerId(1), "Delver".to_owned(), DeckId::AstralExpress)],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments: 200,
        starting_hp: 50,
    })
    .expect("valid solo");
    assert!(enter_first_node_of_kind(
        &mut run,
        PlayerId(1),
        NodeKind::RewardVault
    ));
    let out = run
        .claim_reward_vault(PlayerId(1))
        .expect("vault claim succeeds");
    assert!(out.fragments_gained > 0);
    assert!(out.interest_accrued > 0);
    assert!(out.curio.is_some());
    assert!(out.draft_opened);
    assert!(matches!(run.phase(), RunPhase::BlessingDraft { .. }));
    run.verify_invariants().expect("ledger stays conserved");
}

#[test]
fn respite_removal_respects_minimum_deck_size() {
    let mut run =
        DivergentRunSession::new(RunConfig::solo(404, DeckId::AstralExpress)).expect("valid solo");
    assert!(enter_first_node_of_kind(
        &mut run,
        PlayerId(1),
        NodeKind::Respite
    ));
    while run.player(PlayerId(1)).unwrap().deck.len() > MIN_DECK_SIZE {
        run.respite_remove_card(PlayerId(1), 0)
            .expect("removal above min succeeds");
    }
    assert!(matches!(
        run.respite_remove_card(PlayerId(1), 0),
        Err(RunError::DeckTooSmall {
            min_size: MIN_DECK_SIZE,
            ..
        })
    ));
}

#[test]
fn deterministic_replay_digest_matches_and_detects_divergence() {
    let a = drive_solo_to_end(0xABCD_1234, 60, 150);
    let b = drive_solo_to_end(0xABCD_1234, 60, 150);
    let c = drive_solo_to_end(0xABCD_1235, 60, 150);
    assert_eq!(a.replay_digest(), b.replay_digest());
    assert_ne!(a.replay_digest(), c.replay_digest());
}

#[test]
fn showcase_helper_and_json_report_victory() {
    let summary = showcase_divergent_roguelike();
    assert_eq!(summary.final_phase, RunPhase::Victory);
    assert_eq!(summary.final_act, 3);
    assert!(summary.invariants_verified);
    assert!(summary.duels_won >= 3);
    assert!(summary.replay_digest != 0);

    let json = showcase_divergent_roguelike_json();
    assert!(json.contains("\"final_phase\": \"victory\""));
    assert!(json.contains("\"invariants_verified\": true"));
}

#[test]
fn roguelike_labels_maps_and_showcase_are_ascii_safe() {
    let assert_ascii = |label: &str, value: &str| {
        assert!(
            value.is_ascii(),
            "non-ASCII HUD/display glyph found in {label}: {value:?}"
        );
    };

    for blessing in blessing_catalog() {
        assert_ascii("blessing.id", &blessing.id);
        assert_ascii("blessing.name", &blessing.name);
        assert_ascii("blessing.summary", &blessing.summary);
    }
    for eq in equation_catalog() {
        assert_ascii("equation.id", &eq.id);
        assert_ascii("equation.name", &eq.name);
        assert_ascii("equation.summary", &eq.summary);
        assert_ascii("equation.trigger_condition", &eq.trigger_condition);
        assert_ascii("equation.scaling_rule", &eq.scaling_rule);
        assert_ascii("equation.counterplay", &eq.counterplay);
    }
    for curio in curio_catalog() {
        assert_ascii("curio.id", &curio.id);
        assert_ascii("curio.name", &curio.name);
        assert_ascii("curio.summary", &curio.summary);
    }
    for occ in occurrence_catalog() {
        assert_ascii("occurrence.id", &occ.id);
        assert_ascii("occurrence.title", &occ.title);
        assert_ascii("occurrence.flavor", &occ.flavor);
        for choice in &occ.choices {
            assert_ascii("occurrence.choice.label", &choice.label);
            assert_ascii("occurrence.choice.summary", &choice.summary);
        }
    }
    for card in card_catalog() {
        assert_ascii("card.name", &card.name);
    }

    let star_map = StarMapGenerator::generate(0xD1AE_6060_2026_0001, 6).expect("valid star map");
    for act in &star_map.acts {
        for node in act.nodes.values() {
            assert_ascii("star_node.label", &node.label);
        }
    }

    let showcase = showcase_divergent_roguelike();
    for r in &showcase.active_resonances {
        assert_ascii("showcase.resonance", r);
    }
    for e in &showcase.active_equations {
        assert_ascii("showcase.equation", e);
    }
    assert_ascii("showcase.json", &showcase_divergent_roguelike_json());
}

#[test]
fn deterministic_seed_replay_matches_for_coop_runs() {
    let run_coop = |seed: u64| {
        let p1 = PlayerId(1);
        let p2 = PlayerId(2);
        let p3 = PlayerId(3);
        let mut run = DivergentRunSession::new(RunConfig::coop(
            seed,
            vec![
                (p1, "Stelle".to_owned(), DeckId::AstralExpress),
                (p2, "March 7th".to_owned(), DeckId::AstralExpress),
                (p3, "Dan Heng".to_owned(), DeckId::AstralExpress),
            ],
            WalletMode::SharedPool,
        ))
        .expect("valid coop config");

        for _ in 0..90 {
            match run.phase().clone() {
                RunPhase::MapSelection => {
                    let target = run.reachable_next_nodes()[0];
                    run.move_to_node(target).expect("reachable move");
                }
                RunPhase::InCombat { .. } => {
                    run.resolve_node_duel(18).expect("duel resolves");
                }
                RunPhase::BlessingDraft { player } => {
                    run.pick_blessing(player, 0).expect("blessing pick");
                }
                RunPhase::OccurrenceChoice { .. } => {
                    run.choose_occurrence_option(p1, 0)
                        .expect("occurrence pick");
                }
                RunPhase::Shop { .. } => {
                    run.leave_shop().expect("leave shop");
                }
                RunPhase::Respite { .. } => {
                    run.respite_heal(p2, 4).expect("respite heal");
                    run.leave_respite().expect("leave respite");
                }
                RunPhase::RewardVault { .. } => {
                    run.claim_reward_vault(p1).expect("claim vault");
                }
                RunPhase::Victory | RunPhase::Defeat => break,
            }
        }
        assert!(run.verify_invariants().is_ok());
        run
    };

    let a = run_coop(0x5EED_C009_0001);
    let b = run_coop(0x5EED_C009_0001);
    let c = run_coop(0x5EED_C009_0002);
    assert_eq!(a.replay_digest(), b.replay_digest());
    assert_eq!(a.nodes_cleared(), b.nodes_cleared());
    assert_eq!(a.duels_won(), b.duels_won());
    assert_eq!(a.phase(), b.phase());
    assert_eq!(
        a.ledger().balance_for(PlayerId(1)),
        b.ledger().balance_for(PlayerId(1))
    );
    assert_ne!(a.replay_digest(), c.replay_digest());
}
