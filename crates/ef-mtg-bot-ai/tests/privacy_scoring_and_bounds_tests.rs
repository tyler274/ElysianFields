//! Integration tests for privacy-safe bot scoring, exact integer draw odds, and lookahead bounds.

use ef_mtg_bot_ai::{
    BOT_BPS_SCALE, BOT_PRIVACY_KANI_HARNESS_COUNT, BotPrivacyScoreInput, DrawOddsBoundError,
    LookaheadBudget, evaluate_privacy_safe_score, hypergeom_at_least_exact_bps,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn hidden_hands_and_closed_decklists_never_influence_bot_score() {
    let closed_a = evaluate_privacy_safe_score(
        "attack_seat_1",
        DecklistVisibility::Closed,
        BotPrivacyScoreInput {
            public_board_score: 42,
            hidden_hand_score: 999,
            closed_decklist_score: 500,
            decklists_visible: false,
        },
    );
    let closed_b = evaluate_privacy_safe_score(
        "attack_seat_1",
        DecklistVisibility::Closed,
        BotPrivacyScoreInput {
            public_board_score: 42,
            hidden_hand_score: 0,
            closed_decklist_score: 0,
            decklists_visible: false,
        },
    );
    assert_eq!(closed_a.effective_score, 42);
    assert_eq!(closed_b.effective_score, 42);
    assert_eq!(closed_a.decision_digest, closed_b.decision_digest);
    assert!(closed_a.hidden_hand_zeroed);
    assert!(closed_a.closed_decklist_zeroed);

    let open = evaluate_privacy_safe_score(
        "attack_seat_1",
        DecklistVisibility::Open,
        BotPrivacyScoreInput {
            public_board_score: 42,
            hidden_hand_score: 999,
            closed_decklist_score: 18,
            decklists_visible: true,
        },
    );
    assert_eq!(open.effective_score, 60);
    assert!(open.hidden_hand_zeroed);
    assert!(!open.closed_decklist_zeroed);
    assert_eq!(BOT_PRIVACY_KANI_HARNESS_COUNT, 2);
}

#[test]
fn integer_draw_odds_endpoints_and_lookahead_budget_hold() {
    assert_eq!(
        hypergeom_at_least_exact_bps(99, 10, 7, 0),
        Ok(BOT_BPS_SCALE)
    );
    assert_eq!(hypergeom_at_least_exact_bps(99, 0, 7, 1), Ok(0));
    assert_eq!(
        hypergeom_at_least_exact_bps(99, 99, 7, 1),
        Ok(BOT_BPS_SCALE)
    );
    assert_eq!(
        hypergeom_at_least_exact_bps(99, 10, 99, 1),
        Ok(BOT_BPS_SCALE)
    );
    assert_eq!(hypergeom_at_least_exact_bps(99, 3, 2, 3), Ok(0));

    // Exact 10-card deck, 4 successes, draw 1 -> 4000 BPS (40.00%).
    assert_eq!(hypergeom_at_least_exact_bps(10, 4, 1, 1), Ok(4_000));
    assert_eq!(
        hypergeom_at_least_exact_bps(120, 40, 7, 2),
        Err(DrawOddsBoundError::PopulationTooLarge {
            population: 120,
            max_pop: 100,
        })
    );

    let mut budget = LookaheadBudget::new(3);
    assert!(budget.try_visit_node());
    assert!(budget.try_visit_node());
    assert!(budget.try_visit_node());
    assert!(!budget.try_visit_node());
    assert!(budget.is_exhausted());
    assert_eq!(budget.visited_nodes, 3);
}
