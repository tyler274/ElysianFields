#![forbid(unsafe_code)]

//! Targeted regression tests for the G140 ef-arena-ux audit.

use ef_arena_ux::{
    AutoTapError, CombatPreviewCreature, ManaSourceSpec, OracleTextBoxParams, SourcePriority,
    auto_tap_for_cost, build_action_tooltip, fit_oracle_text, preview_combat_outcome,
    tokenize_inline_text,
};
use ef_mtg_rules::{
    ActionLegality, Color, CommanderStatus, IllegalityReason, KeywordAbility, ManaCost, ManaSymbol,
    ObjectId, TapState,
};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn auto_tap_short_circuits_huge_mana_costs_without_hanging() {
    let sources = vec![ManaSourceSpec {
        object_id: ObjectId(1),
        produces: vec![Color::Blue],
        produces_colorless: true,
        priority: SourcePriority::Basic,
        tapped: TapState::Untapped,
    }];
    let huge_generic = ManaCost::new(vec![ManaSymbol::Generic(u32::MAX)]);
    let err = auto_tap_for_cost(&sources, &huge_generic, &[]).expect_err("insufficient mana");
    assert_eq!(
        err,
        AutoTapError::InsufficientMana {
            missing_generic: u32::MAX - 1,
            missing_colored: Default::default(),
        }
    );

    let huge_colorless = ManaCost::new(vec![ManaSymbol::Colorless; 4]);
    let err_c = auto_tap_for_cost(&sources, &huge_colorless, &[]).expect_err("insufficient");
    assert_eq!(
        err_c,
        AutoTapError::InsufficientMana {
            missing_generic: 3,
            missing_colored: Default::default(),
        }
    );
}

#[test]
fn fit_oracle_text_handles_extreme_font_and_multibyte_truncation() {
    let text = "ab\u{00e9}\u{00e9}\nab\u{00e9}\u{00e9}\nab\u{00e9}\u{00e9}";
    let tokens = tokenize_inline_text(text);
    let params = OracleTextBoxParams {
        box_width_px: 80,
        box_height_px: 12,
        base_font_px: u32::MAX,
        min_font_px: 6,
        line_height_bps: 12_500,
        char_advance_bps: 5_600,
        symbol_advance_bps: 10_500,
        paragraph_gap_px: 2,
    };
    let fit = fit_oracle_text(&tokens, params);
    assert!(fit.used_steps <= 1_024);
    assert!(fit.overflows);
    assert!(fit.total_height_px <= params.box_height_px);
    assert_eq!(fit.wrapped_lines.last().map(String::as_str), Some("ab..."));
}

#[test]
fn hand_held_illegal_tooltip_is_pure_ascii() {
    let card = build_action_tooltip(
        "Cast Spell",
        &ActionLegality::Illegal(IllegalityReason::NotYourPriority),
        GuidanceLevel::HandHeld,
    );
    assert!(card.headline.is_ascii());
    assert!(card.body.is_ascii());
    assert!(card.cr_citation.is_ascii());
}

#[test]
fn combat_preview_assigns_remaining_damage_to_last_surviving_blocker() {
    let attacker = CombatPreviewCreature {
        object_id: ObjectId(1),
        power: 5,
        toughness: 5,
        marked_damage: 0,
        keywords: vec![KeywordAbility::Lifelink],
        commander_status: CommanderStatus::Standard,
    };
    let surviving_blocker = CombatPreviewCreature {
        object_id: ObjectId(2),
        power: 1,
        toughness: 2,
        marked_damage: 0,
        keywords: Vec::new(),
        commander_status: CommanderStatus::Standard,
    };
    let already_dead_blocker = CombatPreviewCreature {
        object_id: ObjectId(3),
        power: 1,
        toughness: 1,
        marked_damage: 1,
        keywords: Vec::new(),
        commander_status: CommanderStatus::Standard,
    };
    let summary = preview_combat_outcome(&attacker, &[surviving_blocker, already_dead_blocker]);
    assert_eq!(summary.lifelink_gain, 5);
    assert!(summary.creatures_dying.contains(&ObjectId(2)));
    assert!(summary.creatures_dying.contains(&ObjectId(3)));
}
