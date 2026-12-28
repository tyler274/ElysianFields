use std::time::Instant;

use ef_mtg_bot_ai::mcts_commander::{
    MAX_UCT_MODEL_BPS, UNVISITED_UCT_BASE, compute_archenemy_exposure, compute_public_threat_proxy,
    model_privacy_exposes_commanders, model_privacy_exposes_hidden_decklist,
    model_privacy_from_tag, model_uct_score_bps,
};
use ef_mtg_bot_ai::{
    BotActionChoice, CommanderDeckPrivacy, CommanderMctsConfig, CommanderMctsPlanner,
    DeckArchetype, DrawOddsContext, MctsActionCandidate, OpponentDeckInput, SeatBoardSummary,
    build_threat_table, compute_uct_score, redact_opponent_deck_view, run_commander_soak,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::PlayerId;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const P4: PlayerId = PlayerId(4);

fn sample_pod() -> Vec<SeatBoardSummary> {
    vec![
        SeatBoardSummary {
            player: P1,
            life: 36,
            commander_damage_dealt_max: 6,
            total_power: 7,
            creature_count: 2,
            cards_in_hand: 5,
            open_mana: 4,
            combo_pieces_in_play: 1,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: P2,
            life: 32,
            commander_damage_dealt_max: 16,
            total_power: 12,
            creature_count: 3,
            cards_in_hand: 4,
            open_mana: 3,
            combo_pieces_in_play: 2,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: P3,
            life: 38,
            commander_damage_dealt_max: 4,
            total_power: 5,
            creature_count: 2,
            cards_in_hand: 6,
            open_mana: 5,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: true,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: P4,
            life: 40,
            commander_damage_dealt_max: 0,
            total_power: 3,
            creature_count: 1,
            cards_in_hand: 7,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
    ]
}

#[test]
fn privacy_redaction_never_leaks_hidden_decklists_or_commanders() {
    let input = OpponentDeckInput {
        seat: P2,
        commander_names: vec!["Kess, Dissident Mage".to_owned()],
        hidden_decklist_cards: vec![
            "SECRET_WINCON_ALPHA".to_owned(),
            "SECRET_TUTOR_BETA".to_owned(),
        ],
        public_seen_cards: vec!["Sol Ring".to_owned()],
        remaining_library_count: 84,
        estimated_interaction_copies: 12,
    };

    let closed_view = redact_opponent_deck_view(&input, CommanderDeckPrivacy::HostValidationOnly);
    assert!(closed_view.visible_commanders.is_empty());
    assert!(closed_view.visible_decklist_cards.is_empty());
    assert_eq!(closed_view.public_seen_cards, vec!["Sol Ring"]);
    let closed_json = serde_json::to_string(&closed_view).expect("serialize closed");
    assert!(!closed_json.contains("Kess"));
    assert!(!closed_json.contains("SECRET_WINCON_ALPHA"));
    assert!(!closed_json.contains("SECRET_TUTOR_BETA"));

    let cmd_view = redact_opponent_deck_view(&input, CommanderDeckPrivacy::RevealCommandersOnly);
    assert_eq!(cmd_view.visible_commanders, vec!["Kess, Dissident Mage"]);
    assert!(cmd_view.visible_decklist_cards.is_empty());
    let cmd_json = serde_json::to_string(&cmd_view).expect("serialize cmd");
    assert!(cmd_json.contains("Kess"));
    assert!(!cmd_json.contains("SECRET_WINCON_ALPHA"));

    let open_view = redact_opponent_deck_view(&input, CommanderDeckPrivacy::FullOpenDecklists);
    assert_eq!(open_view.visible_decklist_cards.len(), 2);

    assert_eq!(
        CommanderDeckPrivacy::from(DecklistVisibility::Closed),
        CommanderDeckPrivacy::HostValidationOnly
    );
    assert_eq!(
        CommanderDeckPrivacy::from(DecklistVisibility::Open),
        CommanderDeckPrivacy::FullOpenDecklists
    );
    assert_eq!(
        DecklistVisibility::from(CommanderDeckPrivacy::RevealCommandersOnly),
        DecklistVisibility::Closed
    );
}

#[test]
fn uct_score_is_always_finite_even_on_adversarial_inputs() {
    for mean in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -5.0,
        0.0,
        0.5,
        1.0,
        99.0,
    ] {
        for parent in [0u32, 1, 10, 10_000] {
            for child in [0u32, 1, 5, 10_000] {
                for c in [
                    f64::NAN,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    -1.0,
                    0.0,
                    1.414,
                    50.0,
                ] {
                    let score = compute_uct_score(mean, parent, child, c);
                    assert!(score.is_finite(), "uct must be finite: {score}");
                    if child == 0 {
                        assert!(score >= UNVISITED_UCT_BASE);
                    }
                }
            }
        }
    }
}

#[test]
fn threat_table_and_mcts_planner_respect_goad_and_combo_threats() {
    let mut pod = sample_pod();
    let opp_views: Vec<_> = [P2, P3, P4]
        .into_iter()
        .map(|seat| {
            let input = OpponentDeckInput {
                seat,
                commander_names: vec![format!("cmd_{}", seat.0)],
                hidden_decklist_cards: vec!["HIDDEN_CARD".to_owned()],
                public_seen_cards: Vec::new(),
                remaining_library_count: 82,
                estimated_interaction_copies: 10,
            };
            redact_opponent_deck_view(&input, CommanderDeckPrivacy::HostValidationOnly)
        })
        .collect();

    let table = build_threat_table(P1, DeckArchetype::CedhMidrangeValue, &pod, &opp_views);
    // P2 has 2 combo pieces, open mana, Monarch, and 16 commander damage -> top threat.
    assert_eq!(table.highest_threat, Some(P2));
    assert!(table.entries[0].interaction_odds_bps > 0);
    assert!(table.entries[0].crown_pressure >= 6.0);

    // Goad P1 by P2 -> MCTS must filter out AttackTarget(P2) in favor of non-goaders.
    pod[0].is_goaded_by = Some(P2);
    let candidates = vec![
        MctsActionCandidate {
            action: BotActionChoice::AttackTarget,
            target: Some(P2),
            mana_cost: 0,
            power_delta: 0,
            life_delta: -7,
            draws_cards: 0,
            claims_crown: true,
            combo_progress: 0,
            removes_threat_piece: false,
        },
        MctsActionCandidate {
            action: BotActionChoice::AttackTarget,
            target: Some(P3),
            mana_cost: 0,
            power_delta: 0,
            life_delta: -7,
            draws_cards: 0,
            claims_crown: false,
            combo_progress: 0,
            removes_threat_piece: false,
        },
        MctsActionCandidate::simple(BotActionChoice::HoldInteraction, Some(P2)),
    ];

    let planner = CommanderMctsPlanner::new(CommanderMctsConfig {
        simulations: 64,
        ..CommanderMctsConfig::default()
    });
    let plan = planner.plan_turn(
        P1,
        DeckArchetype::CedhMidrangeValue,
        &pod,
        &opp_views,
        DrawOddsContext::default(),
        &candidates,
        42,
    );
    assert_eq!(plan.privacy_mode, CommanderDeckPrivacy::HostValidationOnly);
    assert!(plan.chosen.mean_value.is_finite());
    assert!(plan.chosen.uct_score.is_finite());
    assert!(plan.total_simulations >= 64);

    // Verify P2 was never kept as an AttackTarget while goaded by P2.
    let attacked_goader = std::iter::once(&plan.chosen)
        .chain(plan.alternatives.iter())
        .any(|s| {
            s.candidate.action == BotActionChoice::AttackTarget && s.candidate.target == Some(P2)
        });
    assert!(
        !attacked_goader,
        "goaded seat must not attack goader when non-goaders remain"
    );

    // Determinism check.
    let plan2 = planner.plan_turn(
        P1,
        DeckArchetype::CedhMidrangeValue,
        &pod,
        &opp_views,
        DrawOddsContext::default(),
        &candidates,
        42,
    );
    assert_eq!(plan, plan2);
}

#[test]
fn deterministic_100_game_soak_and_cpu_decision_latency() {
    let config = CommanderMctsConfig {
        simulations: 48,
        exploration_c: core::f64::consts::SQRT_2,
        rollout_depth: 3,
        draw_odds_weight: 0.35,
        politics_weight: 0.25,
        max_players: 4,
    };

    let report = run_commander_soak(100, config, 0xCAFE_BABE_1234_5678);
    assert_eq!(report.games_played, 100);
    assert_eq!(
        report.privacy_mode,
        CommanderDeckPrivacy::HostValidationOnly
    );
    assert_eq!(
        report.mcts_wins + report.baseline_wins.iter().sum::<u32>(),
        100
    );
    assert!(report.mcts_win_rate.is_finite());
    assert!(
        report.mcts_win_rate >= 0.25,
        "expected threat-sandbagging MCTS to meet >= 25% 4p win rate, got {:.3}",
        report.mcts_win_rate
    );
    assert!(report.avg_turns.is_finite());
    assert!(report.avg_turns > 1.0);
    assert!(report.max_turns <= 30);
    assert!(report.total_decisions > 0);

    // Determinism check on first 10 games.
    let repeat = run_commander_soak(10, config, 0xCAFE_BABE_1234_5678);
    assert_eq!(&report.matches[..10], &repeat.matches[..]);

    // Measure single-decision CPU latency (n=200 decisions, dev profile).
    let planner = CommanderMctsPlanner::new(config);
    let pod = sample_pod();
    let opp_views: Vec<_> = [P2, P3, P4]
        .into_iter()
        .map(|seat| {
            redact_opponent_deck_view(
                &OpponentDeckInput {
                    seat,
                    commander_names: vec![format!("cmd_{}", seat.0)],
                    hidden_decklist_cards: vec!["HIDDEN".to_owned()],
                    public_seen_cards: Vec::new(),
                    remaining_library_count: 80,
                    estimated_interaction_copies: 10,
                },
                CommanderDeckPrivacy::HostValidationOnly,
            )
        })
        .collect();
    let candidates = vec![
        MctsActionCandidate {
            action: BotActionChoice::AttackTarget,
            target: Some(P2),
            mana_cost: 0,
            power_delta: 0,
            life_delta: -7,
            draws_cards: 0,
            claims_crown: true,
            combo_progress: 0,
            removes_threat_piece: false,
        },
        MctsActionCandidate {
            action: BotActionChoice::CastSpell,
            target: Some(P2),
            mana_cost: 2,
            power_delta: 2,
            life_delta: 0,
            draws_cards: 1,
            claims_crown: false,
            combo_progress: 0,
            removes_threat_piece: true,
        },
        MctsActionCandidate {
            action: BotActionChoice::CastSpell,
            target: None,
            mana_cost: 3,
            power_delta: 1,
            life_delta: 0,
            draws_cards: 1,
            claims_crown: false,
            combo_progress: 1,
            removes_threat_piece: false,
        },
        MctsActionCandidate::simple(BotActionChoice::HoldInteraction, Some(P2)),
        MctsActionCandidate::simple(BotActionChoice::PlayLand, None),
    ];

    let mut samples_us = Vec::with_capacity(200);
    for i in 0u64..200 {
        let start = Instant::now();
        let _ = planner.plan_turn(
            P1,
            DeckArchetype::CedhMidrangeValue,
            &pod,
            &opp_views,
            DrawOddsContext::default(),
            &candidates,
            1000 + i,
        );
        samples_us.push(start.elapsed().as_secs_f64() * 1_000_000.0);
    }
    samples_us.sort_by(f64::total_cmp);
    let p50 = samples_us[99];
    let p95 = samples_us[189];
    let p99 = samples_us[197];

    println!(
        "SOAK_100: mcts_wins={} baseline_wins={:?} mcts_win_rate={:.3} avg_turns={:.2} max_turns={} total_decisions={}",
        report.mcts_wins,
        report.baseline_wins,
        report.mcts_win_rate,
        report.avg_turns,
        report.max_turns,
        report.total_decisions
    );
    println!(
        "CPU_LATENCY_US (n=200, sims=48, dev profile): p50={p50:.1} p95={p95:.1} p99={p99:.1}"
    );
}

#[test]
fn threat_sandbagging_avoids_premature_archenemy_combo_spike() {
    let pod = sample_pod();
    let opp_views: Vec<_> = [P2, P3, P4]
        .into_iter()
        .map(|seat| {
            redact_opponent_deck_view(
                &OpponentDeckInput {
                    seat,
                    commander_names: vec![format!("cmd_{}", seat.0)],
                    hidden_decklist_cards: vec!["HIDDEN".to_owned()],
                    public_seen_cards: Vec::new(),
                    remaining_library_count: 80,
                    estimated_interaction_copies: 10,
                },
                CommanderDeckPrivacy::HostValidationOnly,
            )
        })
        .collect();

    // Verify P1 starts safely under the radar relative to table leader P2.
    assert!(compute_archenemy_exposure(P1, &pod) < 0.0);
    assert!(compute_public_threat_proxy(&pod[1]) > compute_public_threat_proxy(&pod[0]));

    let candidates = vec![
        MctsActionCandidate {
            action: BotActionChoice::CastSpell,
            target: Some(P2),
            mana_cost: 3,
            power_delta: 4,
            life_delta: 0,
            draws_cards: 1,
            claims_crown: false,
            combo_progress: 1,
            removes_threat_piece: false,
        },
        MctsActionCandidate::simple(BotActionChoice::HoldInteraction, Some(P2)),
        MctsActionCandidate::simple(BotActionChoice::PlayLand, None),
    ];

    let planner = CommanderMctsPlanner::default();
    let plan = planner.plan_turn(
        P1,
        DeckArchetype::CedhMidrangeValue,
        &pod,
        &opp_views,
        DrawOddsContext::default(),
        &candidates,
        77,
    );
    assert_ne!(
        plan.chosen.candidate.combo_progress, 1,
        "4-player sandbagging should avoid exposing a premature combo piece while 3 opponents remain"
    );
}

#[test]
fn pure_formal_models_hold_over_boundary_cases() {
    for mean in [0u16, 1, 5_000, 10_000, 25_000] {
        for parent in [0u16, 1, 64, 5_000] {
            for child in [0u16, 1, 10, 5_000] {
                for c in [0u16, 1_414, 10_000, 50_000] {
                    let s = model_uct_score_bps(mean, parent, child, c);
                    assert!(s <= MAX_UCT_MODEL_BPS);
                    if child == 0 {
                        assert!(s >= 10_000);
                    }
                }
            }
        }
    }

    for tag in 0u8..6 {
        let p = model_privacy_from_tag(tag);
        if matches!(
            p,
            CommanderDeckPrivacy::HostValidationOnly | CommanderDeckPrivacy::RevealCommandersOnly
        ) {
            assert!(!model_privacy_exposes_hidden_decklist(p));
        }
        if matches!(p, CommanderDeckPrivacy::HostValidationOnly) {
            assert!(!model_privacy_exposes_commanders(p));
        }
    }
}
