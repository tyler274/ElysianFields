#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BPS_SCALE, BotActionChoice, CommanderMctsConfig, CommanderMctsPlanner, DeckArchetype,
    DrawOddsCategory, DrawOddsContext, DrawPlanCandidate, DrawPlanKind, LibraryCardEntry,
    LibraryOddsSnapshot, MctsActionCandidate, SeatBoardSummary, combine_independent_any_bps,
    compute_uct_score, hypergeom_cdf, hypergeom_expected_value, hypergeom_pmf, hypergeom_survival,
    ln_binom, run_commander_soak, score_draw_plan_with_odds,
};
use ef_mtg_rules::PlayerId;

fn make_seat(id: u32, life: i32, power: i32, combo_pieces: usize) -> SeatBoardSummary {
    SeatBoardSummary {
        player: PlayerId(id),
        life,
        commander_damage_dealt_max: 0,
        total_power: power,
        creature_count: usize::from(power > 0),
        cards_in_hand: 5,
        open_mana: 4,
        combo_pieces_in_play: combo_pieces,
        is_monarch: false,
        has_initiative: false,
        is_goaded_by: None,
    }
}

#[test]
fn g144_hypergeom_unit_bounds_conservation_and_non_finite_plan_guards() {
    // PMF sums to 1.0 and CDF/survival complement each other exactly for a Commander library.
    let (n, k, d) = (99u32, 36u32, 7u32);
    let mut pmf_sum = 0.0f64;
    let mut prev_cdf = 0.0f64;
    for x in 0..=d {
        let p = hypergeom_pmf(n, k, d, x);
        let cdf = hypergeom_cdf(n, k, d, x);
        let surv_next = hypergeom_survival(n, k, d, x + 1);
        assert!(p.is_finite() && (0.0..=1.0).contains(&p));
        assert!(cdf.is_finite() && (0.0..=1.0).contains(&cdf));
        assert!(surv_next.is_finite() && (0.0..=1.0).contains(&surv_next));
        assert!(cdf >= prev_cdf - 1e-12);
        assert!((cdf + surv_next - 1.0).abs() < 1e-9);
        pmf_sum += p;
        prev_cdf = cdf;
    }
    assert!((pmf_sum - 1.0).abs() < 1e-9);

    // Invalid domains return 0.0 without NaN/Inf.
    assert_eq!(hypergeom_pmf(10, 11, 2, 1), 0.0);
    assert_eq!(hypergeom_pmf(10, 5, 11, 1), 0.0);
    assert_eq!(hypergeom_cdf(10, 11, 2, 1), 0.0);
    assert_eq!(hypergeom_survival(10, 5, 11, 1), 0.0);
    assert_eq!(hypergeom_expected_value(0, 0, 0), 0.0);
    assert_eq!(hypergeom_expected_value(10, 11, 2), 0.0);
    assert_eq!(ln_binom(u32::MAX, 0), 0.0);
    assert!(ln_binom(100, 101).is_infinite() && ln_binom(100, 101).is_sign_negative());

    // Independent combination clamps inputs > BPS_SCALE cleanly.
    assert_eq!(
        combine_independent_any_bps(&[u32::MAX, BPS_SCALE]),
        BPS_SCALE
    );
    assert_eq!(combine_independent_any_bps(&[]), 0);

    // score_draw_plan_with_odds sanitizes NaN and Inf inputs.
    let snapshot = LibraryOddsSnapshot {
        remaining_library: 40,
        cards: vec![LibraryCardEntry {
            card_id: "land-1".to_owned(),
            card_name: "Island".to_owned(),
            copies_remaining: 15,
            categories: vec![DrawOddsCategory::Land],
        }],
        on_play: true,
        opening_hand_size: 7,
    };
    for (base, penalty) in [
        (f64::NAN, 0.0),
        (f64::INFINITY, f64::NEG_INFINITY),
        (f64::NEG_INFINITY, f64::NAN),
    ] {
        let scored = score_draw_plan_with_odds(
            &snapshot,
            &DrawPlanCandidate {
                plan_id: "keep".to_owned(),
                kind: DrawPlanKind::MulliganKeep,
                base_heuristic_score: base,
                desired_category: DrawOddsCategory::Land,
                draws_granted: 7,
                min_hits_needed: 3,
                lands_already_secured: 0,
                target_land_turn: 3,
                mana_cost_penalty: penalty,
            },
            DeckArchetype::CedhMidrangeValue,
        );
        assert!(scored.base_score.is_finite());
        assert!(
            scored.hit_probability.is_finite() && (0.0..=1.0).contains(&scored.hit_probability)
        );
        assert!(
            scored.land_curve_probability.is_finite()
                && (0.0..=1.0).contains(&scored.land_curve_probability)
        );
        assert!(scored.odds_adjustment.is_finite());
        assert!(scored.total_score.is_finite());
    }
}

#[test]
fn g144_mcts_uct_sanitization_bounded_sims_and_soak_reproducibility() {
    // UCT handles non-finite inputs and zero visit counts safely.
    assert!(compute_uct_score(f64::NAN, 10, 5, f64::NAN).is_finite());
    assert!(compute_uct_score(f64::INFINITY, 0, 0, f64::INFINITY).is_finite());
    assert!(compute_uct_score(f64::NEG_INFINITY, 10, 1, -5.0).is_finite());

    let bad_cfg = CommanderMctsConfig {
        simulations: u32::MAX,
        exploration_c: f64::NAN,
        rollout_depth: 0,
        draw_odds_weight: f64::INFINITY,
        politics_weight: f64::NEG_INFINITY,
        max_players: 0,
    };
    let sanitized = bad_cfg.sanitized();
    assert_eq!(sanitized.simulations, 4_096);
    assert!(sanitized.exploration_c.is_finite());
    assert_eq!(sanitized.rollout_depth, 1);
    assert!(sanitized.draw_odds_weight.is_finite());
    assert!(sanitized.politics_weight.is_finite());
    assert_eq!(sanitized.max_players, 2);

    let planner = CommanderMctsPlanner::new(CommanderMctsConfig {
        simulations: 32,
        exploration_c: f64::NAN,
        rollout_depth: 2,
        draw_odds_weight: f64::NAN,
        politics_weight: f64::NAN,
        max_players: 4,
    });
    let seats = vec![
        make_seat(1, 40, 4, 0),
        make_seat(2, 35, 6, 1),
        make_seat(3, 30, 2, 0),
        make_seat(4, 28, 3, 2),
    ];
    let candidates = vec![
        MctsActionCandidate::simple(BotActionChoice::CastSpell, Some(PlayerId(4))),
        MctsActionCandidate::simple(BotActionChoice::HoldInteraction, Some(PlayerId(4))),
        MctsActionCandidate::simple(BotActionChoice::PlayLand, None),
    ];
    let plan_a = planner.plan_turn(
        PlayerId(1),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        &[],
        DrawOddsContext::default(),
        &candidates,
        777,
    );
    let plan_b = planner.plan_turn(
        PlayerId(1),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        &[],
        DrawOddsContext::default(),
        &candidates,
        777,
    );
    assert_eq!(plan_a, plan_b);
    assert!(plan_a.chosen.mean_value.is_finite());
    assert!((0.0..=1.0).contains(&plan_a.chosen.mean_value));
    assert!(plan_a.chosen.uct_score.is_finite());

    // Zero-game soak returns clean finite zeros without division-by-zero.
    let zero_soak = run_commander_soak(0, CommanderMctsConfig::default(), 123);
    assert_eq!(zero_soak.games_played, 0);
    assert_eq!(zero_soak.mcts_win_rate, 0.0);
    assert_eq!(zero_soak.avg_turns, 0.0);

    let cfg = CommanderMctsConfig {
        simulations: 8,
        rollout_depth: 1,
        ..CommanderMctsConfig::default()
    };
    let s1 = run_commander_soak(2, cfg, 9001);
    let s2 = run_commander_soak(2, cfg, 9001);
    assert_eq!(s1, s2);
    assert!(s1.mcts_win_rate.is_finite() && (0.0..=1.0).contains(&s1.mcts_win_rate));
    assert!(s1.avg_turns.is_finite() && s1.avg_turns >= 0.0);
}
