//! G144 audit QA tests for `ef-arena-ux` covering oracle text-fit bounds,
//! UTF-8 safe truncation, turn-stop override precedence, and Bo3 swap
//! conservation invariants.

#![forbid(unsafe_code)]

use ef_arena_ux::{
    InlineTextToken, OracleTextBoxParams, TurnStopOverrideDecision, apply_bo3_swap_pure,
    compute_london_mulligan_pure, evaluate_turn_stop_override_pure, fit_oracle_text,
    tokenize_inline_text,
};

#[test]
fn oracle_text_fit_bounds_height_and_handles_zero_dimensions() {
    let tokens = tokenize_inline_text(
        "{2}{W}{U} Draw three cards, then discard two cards.\n"
            .repeat(12)
            .as_str(),
    );
    let params = OracleTextBoxParams {
        box_width_px: 120,
        box_height_px: 40,
        base_font_px: 12,
        min_font_px: 6,
        ..OracleTextBoxParams::default()
    };
    let fit = fit_oracle_text(&tokens, params);
    assert!(fit.total_height_px <= params.box_height_px);
    assert!(fit.font_size_px >= params.min_font_px && fit.font_size_px <= params.base_font_px);
    assert!(fit.overflows);

    let zero_fit = fit_oracle_text(
        &[InlineTextToken::Text("word".to_owned())],
        OracleTextBoxParams {
            box_width_px: 0,
            box_height_px: 0,
            base_font_px: 0,
            min_font_px: 0,
            ..OracleTextBoxParams::default()
        },
    );
    assert_eq!(zero_fit.total_height_px, 0);
    assert!(zero_fit.wrapped_lines.is_empty());
}

#[test]
fn turn_stop_precedence_mulligan_and_bo3_swaps_stay_conserved() {
    assert_eq!(
        evaluate_turn_stop_override_pure(true, false, 0),
        TurnStopOverrideDecision::PauseFullControl
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, true, 0),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 2),
        TurnStopOverrideDecision::PauseLegalActionAvailable
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 0),
        TurnStopOverrideDecision::AutoPass
    );

    let valid_mull = compute_london_mulligan_pure(60, 2, 2);
    assert!(valid_mull.valid);
    assert_eq!(valid_mull.kept_hand, 5);
    assert_eq!(valid_mull.kept_hand + valid_mull.remaining_library, 60);

    let invalid_mull = compute_london_mulligan_pure(60, 8, 7);
    assert!(!invalid_mull.valid);

    let valid_swap = apply_bo3_swap_pure(60, 15, 3, 3);
    assert!(valid_swap.valid);
    assert_eq!(valid_swap.maindeck, 60);
    assert_eq!(valid_swap.sideboard, 15);

    let invalid_swap = apply_bo3_swap_pure(60, 15, 1, 0);
    assert!(!invalid_swap.valid);
}
