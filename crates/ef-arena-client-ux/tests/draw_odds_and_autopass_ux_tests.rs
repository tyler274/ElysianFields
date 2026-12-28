//! Integration tests for exact integer hypergeometric draw-odds and the
//! MTG Arena auto-pass UX banner state machine.

use ef_arena_client_ux::draw_odds_and_autopass_ux::{
    AutoPassUxInputs, AutoPassUxStatus, DRAW_ODDS_BPS_SCALE, DrawOddsError,
    MAX_HYPERGEOM_POPULATION, checked_comb_u128, evaluate_auto_pass_ux_banner,
    hypergeometric_at_least_bps, hypergeometric_exact_bps,
};

#[test]
fn hypergeometric_draw_odds_match_exact_endpoints_and_commander_queries() {
    assert_eq!(checked_comb_u128(99, 7), Some(14_887_031_544));

    // Exact endpoint invariants.
    assert_eq!(
        hypergeometric_at_least_bps(99, 36, 7, 0),
        Ok(DRAW_ODDS_BPS_SCALE)
    );
    assert_eq!(hypergeometric_at_least_bps(99, 0, 7, 1), Ok(0));
    assert_eq!(hypergeometric_at_least_bps(99, 36, 7, 8), Ok(0));
    assert_eq!(
        hypergeometric_at_least_bps(10, 8, 5, 3),
        Ok(DRAW_ODDS_BPS_SCALE)
    );

    // Classic 99-card Commander deck, 36 lands, opening hand of 7: ~95.92% >= 1 land.
    let one_plus = hypergeometric_at_least_bps(99, 36, 7, 1).expect("valid query");
    assert!((9_550..=9_650).contains(&one_plus), "got {one_plus} bps");

    // 4-of in 60-card deck, opening 7: exact 0 hits ~60.05%, >=1 hit ~39.95%.
    let zero_hits = hypergeometric_exact_bps(60, 4, 7, 0).expect("valid");
    let one_plus_60 = hypergeometric_at_least_bps(60, 4, 7, 1).expect("valid");
    assert!((5_990..=6_020).contains(&zero_hits), "got {zero_hits}");
    assert!((3_980..=4_010).contains(&one_plus_60), "got {one_plus_60}");
    assert!((9_998..=10_000).contains(&(zero_hits + one_plus_60)));

    // Invalid domains fail closed.
    assert_eq!(
        hypergeometric_at_least_bps(0, 0, 0, 1),
        Err(DrawOddsError::InvalidPopulation { population: 0 })
    );
    assert_eq!(
        hypergeometric_at_least_bps(MAX_HYPERGEOM_POPULATION + 1, 1, 1, 1),
        Err(DrawOddsError::InvalidPopulation {
            population: MAX_HYPERGEOM_POPULATION + 1
        })
    );
}

#[test]
fn auto_pass_ux_banner_surfaces_exact_reason_and_never_passes_with_legal_moves() {
    let engaged = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 2,
        priority_seq: 11,
    });
    assert_eq!(engaged.status, AutoPassUxStatus::EngagedNoMoves);
    assert!(engaged.should_auto_pass);
    assert_ne!(engaged.state_digest, 0);

    let stack_paused = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 2,
        opponent_or_stack_changed: true,
        turn_number: 2,
        priority_seq: 12,
    });
    assert_eq!(
        stack_paused.status,
        AutoPassUxStatus::PausedOpponentStackChange
    );
    assert!(!stack_paused.should_auto_pass);

    let legal_paused = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 1,
        opponent_or_stack_changed: false,
        turn_number: 2,
        priority_seq: 13,
    });
    assert_eq!(legal_paused.status, AutoPassUxStatus::PausedLegalAction);
    assert!(!legal_paused.should_auto_pass);

    let fc_paused = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: true,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 2,
        priority_seq: 14,
    });
    assert_eq!(fc_paused.status, AutoPassUxStatus::PausedFullControl);
    assert!(!fc_paused.should_auto_pass);

    let disabled = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: false,
        full_control_held: false,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 2,
        priority_seq: 15,
    });
    assert_eq!(disabled.status, AutoPassUxStatus::Disabled);
    assert!(!disabled.should_auto_pass);
}
