#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_ux::{
    ALL_MECHANICS, MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, MechanicKind, OracleTextBoxParams,
    TooltipTone, build_action_tooltip, build_explainer_stack_bounded, fit_oracle_text,
    tokenize_ascii_stats, tokenize_inline_text, tokenize_mana_cost,
};
use ef_mtg_rules::{ActionLegality, IllegalityReason};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn card_anatomy_explainer_stack_and_oracle_fit_stay_strictly_bounded() {
    let glyphs = tokenize_mana_cost("{2}{W/U}{B/P}{X}{T}");
    assert_eq!(glyphs.len(), 5);
    for g in &glyphs {
        assert!(g.vector_glyph_id.is_ascii());
        assert!(g.accessible_label.is_ascii());
    }

    let stack =
        build_explainer_stack_bounded(&ALL_MECHANICS, MAX_EXPLAINER_DEPTH, MAX_EXPLAINER_CARDS);
    assert!(stack.len() <= MAX_EXPLAINER_CARDS);
    assert!(stack.iter().all(|card| card.depth < MAX_EXPLAINER_DEPTH));
    assert!(stack.iter().all(|card| card.title.is_ascii()));
    assert!(stack.iter().all(|card| card.summary.is_ascii()));

    let tight = build_explainer_stack_bounded(&ALL_MECHANICS, 1, 3);
    assert_eq!(tight.len(), 3);
    assert!(tight.iter().all(|card| card.depth == 0));

    let empty_stack = build_explainer_stack_bounded(&[MechanicKind::Flying], 0, 5);
    assert!(empty_stack.is_empty());

    let params = OracleTextBoxParams {
        box_height_px: 40,
        ..OracleTextBoxParams::default()
    };
    let huge =
        "Flying, vigilance, lifelink. Whenever this creature attacks, draw a card. ".repeat(12);
    let fit = fit_oracle_text(&tokenize_inline_text(&huge), params);
    assert!(fit.total_height_px <= params.box_height_px);
    assert!(fit.overflows);

    let sample = b"{W}{U} draw a card.";
    let (steps, token_count) = tokenize_ascii_stats(sample);
    assert!(steps <= sample.len());
    assert_eq!(token_count, 3);
}

#[test]
fn action_tooltips_are_pure_ascii_across_all_guidance_levels() {
    for level in GuidanceLevel::ALL {
        let legal = build_action_tooltip("Cast Sol Ring", &ActionLegality::Legal, level);
        assert!(legal.headline.is_ascii());
        assert!(legal.body.is_ascii());
        assert_ne!(legal.tone, TooltipTone::Warning);

        let illegal = build_action_tooltip(
            "Cast Bolt",
            &ActionLegality::Illegal(IllegalityReason::InsufficientMana {
                missing_generic: 1,
                missing_colored: BTreeMap::new(),
            }),
            level,
        );
        assert!(illegal.headline.is_ascii());
        assert!(illegal.body.is_ascii());
        assert!(!illegal.body.is_empty());
    }
}
