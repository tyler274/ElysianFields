#![forbid(unsafe_code)]
//! G146 draw-odds conservation, NaN/Inf safety, and zero hidden-zone cheating QA
//! suite for `ef-mtg-bot-ai`.

use ef_mtg_bot_ai::{
    BotPrivacyScoreInput, DrawOddsCategory, DrawOddsQuery, DrawOddsReport, LibraryCardEntry,
    LibraryOddsSnapshot, evaluate_privacy_safe_score, hypergeom_pmf, hypergeom_survival,
    score_bot_action_privacy_safe_pure,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn g146_draw_odds_pmf_and_survival_conserve_unit_bounds_and_stay_finite() {
    let sum: f64 = (0..=7).map(|x| hypergeom_pmf(99, 36, 7, x)).sum();
    assert!(sum.is_finite());
    assert!((sum - 1.0).abs() < 1e-9, "pmf sum drifted: {sum}");

    let p_ge_2 = hypergeom_survival(99, 36, 7, 2);
    assert!(p_ge_2.is_finite() && (0.0..=1.0).contains(&p_ge_2));

    for (n, k, d, x) in [(0, 0, 0, 0), (10, 50, 5, 1), (10, 5, 50, 1)] {
        let p = hypergeom_pmf(n, k, d, x);
        let s = hypergeom_survival(n, k, d, x);
        assert!(p.is_finite() && (0.0..=1.0).contains(&p));
        assert!(s.is_finite() && (0.0..=1.0).contains(&s));
    }

    let snapshot = LibraryOddsSnapshot::new(
        99,
        vec![LibraryCardEntry {
            card_id: "island".to_owned(),
            card_name: "Island".to_owned(),
            copies_remaining: 36,
            categories: vec![DrawOddsCategory::Land],
        }],
        true,
    );
    let report = DrawOddsReport::compute(&snapshot, &DrawOddsQuery::default());
    assert_eq!(report.land_curve_turns_1_to_7.len(), 7);
    for row in &report.land_curve_turns_1_to_7 {
        assert!(row.probability_hit_on_curve.is_finite());
        assert!((0.0..=1.0).contains(&row.probability_hit_on_curve));
    }
}

#[test]
fn g146_bot_scoring_strips_hidden_hand_and_closed_decklist_secrets() {
    let base = BotPrivacyScoreInput {
        public_board_score: 420,
        hidden_hand_score: 0,
        closed_decklist_score: 0,
        decklists_visible: false,
    };
    let leaked = BotPrivacyScoreInput {
        public_board_score: 420,
        hidden_hand_score: 9_999,
        closed_decklist_score: 9_999,
        decklists_visible: false,
    };
    assert_eq!(
        score_bot_action_privacy_safe_pure(base),
        score_bot_action_privacy_safe_pure(leaked)
    );

    let closed_receipt =
        evaluate_privacy_safe_score("attack_seat_1", DecklistVisibility::Closed, leaked);
    assert!(closed_receipt.hidden_hand_zeroed);
    assert!(closed_receipt.closed_decklist_zeroed);
    assert_eq!(closed_receipt.effective_score, 420);

    let open_receipt = evaluate_privacy_safe_score(
        "attack_seat_1",
        DecklistVisibility::Open,
        BotPrivacyScoreInput {
            decklists_visible: true,
            ..leaked
        },
    );
    assert!(open_receipt.hidden_hand_zeroed);
    assert!(!open_receipt.closed_decklist_zeroed);
    assert_eq!(open_receipt.effective_score, 420 + 9_999);
}
