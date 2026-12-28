//! G146 E2E coverage for `ef-arena-ux`: card anatomy oracle fitting, bounded
//! mechanic explainer stack, and finite font scale conversion.

#![forbid(unsafe_code)]

use ef_arena_ux::{
    MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, OracleTextBoxParams, build_explainer_stack_bounded,
    extract_mechanics_from_text, fit_oracle_text, tokenize_inline_text,
};

#[test]
fn card_anatomy_text_fit_and_explainer_stack_stay_bounded() {
    let tokens = tokenize_inline_text("{W}{U}{T}: Flying, Vigilance, Ward {2}.");
    assert!(!tokens.is_empty());

    let oracle = "Flying, trample, deathtouch, lifelink, vigilance, hexproof, haste. ".repeat(12);
    let oracle_tokens = tokenize_inline_text(&oracle);
    let fit = fit_oracle_text(&oracle_tokens, OracleTextBoxParams::default());
    assert!(fit.font_scale_f32().is_finite() && fit.font_scale_f32() > 0.0);

    let roots = extract_mechanics_from_text(&[], &[], &oracle, "Creature");
    let stack = build_explainer_stack_bounded(&roots, MAX_EXPLAINER_DEPTH, MAX_EXPLAINER_CARDS);
    assert!(stack.len() <= MAX_EXPLAINER_CARDS);
}
