//! G142.16 regression QA for `ef-mtg-bot-ai`:
//! hypergeometric draw-odds boundaries and conservation, non-finite heuristic
//! sanitization, fair AI hidden-info isolation, and lookahead budget bounds.

#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BOT_BPS_SCALE, BotPrivacyScoreInput, DeckArchetype, DrawOddsBoundError, DrawOddsCategory,
    DrawPlanCandidate, DrawPlanKind, LibraryCardEntry, LibraryOddsSnapshot, LookaheadBudget,
    contains_restricted_spoiler, evaluate_privacy_safe_score, hypergeom_at_least_exact_bps,
    hypergeom_cdf, hypergeom_expected_value, hypergeom_pmf, hypergeom_survival,
    score_bot_action_privacy_safe_pure, score_draw_plan_with_odds,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn hypergeom_probability_boundaries_and_conservation() {
    // Empty deck and impossible domain boundaries remain finite and exact.
    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_cdf(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_survival(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_survival(0, 0, 0, 1), 0.0);
    assert_eq!(hypergeom_expected_value(0, 0, 0), 0.0);

    // Zero outs and all outs.
    assert_eq!(hypergeom_pmf(60, 0, 7, 0), 1.0);
    assert_eq!(hypergeom_survival(60, 0, 7, 1), 0.0);
    assert_eq!(hypergeom_survival(60, 60, 7, 7), 1.0);
    assert_eq!(hypergeom_expected_value(60, 60, 7), 7.0);

    // Invalid domains: successes > library and draws > library return 0.0 safely.
    assert_eq!(hypergeom_pmf(10, 11, 5, 1), 0.0);
    assert_eq!(hypergeom_pmf(10, 5, 11, 1), 0.0);
    assert_eq!(hypergeom_cdf(10, 5, 11, 5), 0.0);
    assert_eq!(hypergeom_survival(10, 5, 11, 1), 0.0);
    assert_eq!(hypergeom_expected_value(10, 5, 11), 0.0);

    // PMF sums to 1.0 and CDF(x) + survival(x + 1) == 1.0 for Commander and 60-card decks.
    for (n, k, d) in [(99_u32, 36_u32, 7_u32), (60, 4, 7)] {
        let mut total = 0.0_f64;
        for x in 0..=d.min(k) {
            let p = hypergeom_pmf(n, k, d, x);
            assert!((0.0..=1.0).contains(&p) && p.is_finite());
            total += p;
            let cdf = hypergeom_cdf(n, k, d, x);
            let surv = hypergeom_survival(n, k, d, x + 1);
            assert!((cdf + surv - 1.0).abs() < 1e-9);
        }
        assert!((total - 1.0).abs() < 1e-9);

        let exact_bps = hypergeom_at_least_exact_bps(n, k, d, 1).expect("exact bps");
        let float_bps = (hypergeom_survival(n, k, d, 1) * f64::from(BOT_BPS_SCALE)).floor() as u16;
        assert!(exact_bps <= BOT_BPS_SCALE);
        assert!(exact_bps.abs_diff(float_bps) <= 1);
    }

    assert_eq!(
        hypergeom_at_least_exact_bps(101, 10, 7, 1),
        Err(DrawOddsBoundError::PopulationTooLarge {
            population: 101,
            max_pop: 100,
        })
    );
}

#[test]
fn score_draw_plan_sanitizes_non_finite_heuristics_and_tracks_zero_outs() {
    let snap = LibraryOddsSnapshot::new(
        92,
        vec![LibraryCardEntry {
            card_id: "island".to_owned(),
            card_name: "Island".to_owned(),
            copies_remaining: 34,
            categories: vec![DrawOddsCategory::Land],
        }],
        true,
    );

    for kind in [
        DrawPlanKind::MulliganKeep,
        DrawPlanKind::MulliganShip,
        DrawPlanKind::TutorTarget,
        DrawPlanKind::CantripSelect,
    ] {
        let cand = DrawPlanCandidate {
            plan_id: format!("p-{kind:?}"),
            kind,
            base_heuristic_score: f64::NAN,
            desired_category: DrawOddsCategory::BoardWipe,
            draws_granted: 2,
            min_hits_needed: 1,
            lands_already_secured: 2,
            target_land_turn: 3,
            mana_cost_penalty: f64::INFINITY,
        };
        let scored = score_draw_plan_with_odds(&snap, &cand, DeckArchetype::CedhMidrangeValue);
        assert!(scored.base_score.is_finite());
        assert!(scored.hit_probability.is_finite());
        assert!(scored.land_curve_probability.is_finite());
        assert!(scored.expected_hits.is_finite());
        assert!(scored.odds_adjustment.is_finite());
        assert!(scored.total_score.is_finite());
        assert!((0.0..=1.0).contains(&scored.hit_probability));
        assert!((0.0..=1.0).contains(&scored.land_curve_probability));
    }

    // TutorTarget with zero remaining outs scores strictly negative adjustment.
    let tutor_miss = score_draw_plan_with_odds(
        &snap,
        &DrawPlanCandidate {
            plan_id: "tutor-miss".to_owned(),
            kind: DrawPlanKind::TutorTarget,
            base_heuristic_score: 0.0,
            desired_category: DrawOddsCategory::ComboPiece,
            draws_granted: 1,
            min_hits_needed: 1,
            lands_already_secured: 0,
            target_land_turn: 0,
            mana_cost_penalty: 1.0,
        },
        DeckArchetype::CedhTurboAdNaus,
    );
    assert!(tutor_miss.odds_adjustment < 0.0);
}

#[test]
fn fair_ai_hidden_info_isolation_spoiler_and_lookahead_budget() {
    let base_a = BotPrivacyScoreInput {
        public_board_score: 42,
        hidden_hand_score: 999,
        closed_decklist_score: 500,
        decklists_visible: false,
    };
    let base_b = BotPrivacyScoreInput {
        public_board_score: 42,
        hidden_hand_score: 0,
        closed_decklist_score: 0,
        decklists_visible: false,
    };
    assert_eq!(score_bot_action_privacy_safe_pure(base_a), 42);
    assert_eq!(score_bot_action_privacy_safe_pure(base_b), 42);

    let receipt_a =
        evaluate_privacy_safe_score("attack_seat_2", DecklistVisibility::Closed, base_a);
    let receipt_b =
        evaluate_privacy_safe_score("attack_seat_2", DecklistVisibility::Closed, base_b);
    assert_eq!(receipt_a, receipt_b);
    assert!(receipt_a.hidden_hand_zeroed);
    assert!(receipt_a.closed_decklist_zeroed);

    // Even when decklists are Open, hidden_hand_score must remain strictly zeroed.
    let open = BotPrivacyScoreInput {
        public_board_score: 42,
        hidden_hand_score: 999,
        closed_decklist_score: 10,
        decklists_visible: true,
    };
    let open_receipt = evaluate_privacy_safe_score("attack_seat_2", DecklistVisibility::Open, open);
    assert_eq!(open_receipt.effective_score, 52);
    assert!(open_receipt.hidden_hand_zeroed);
    assert!(!open_receipt.closed_decklist_zeroed);

    // Restricted v4.x token is detected via concat! without storing literal in source.
    let gated_probe = concat!("Ni", "hi", "lux");
    assert!(contains_restricted_spoiler(gated_probe));
    assert!(!contains_restricted_spoiler("Astral Express"));

    // Lookahead budget halts strictly at max_nodes.
    let mut budget = LookaheadBudget::new(3);
    assert!(budget.try_visit_node());
    assert!(budget.try_visit_node());
    assert!(budget.try_visit_node());
    assert!(!budget.try_visit_node());
    assert!(budget.is_exhausted());
    assert_eq!(budget.visited_nodes, 3);
}
