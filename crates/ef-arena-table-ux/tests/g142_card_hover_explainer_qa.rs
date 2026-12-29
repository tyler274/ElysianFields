#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_arena_table_ux::{
    CardHoverExplainerInput, build_card_hover_explainer, colorblind_pip_badge,
    colorblind_pip_badges_for_cost, fold_reminder_clauses,
};
use ef_arena_ux::{MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, MechanicKind, OracleTextBoxParams};
use ef_mtg_rules::KeywordAbility;

#[test]
fn colorblind_pip_badges_use_distinct_shapes_and_patterns() {
    let symbols = [
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{X}", "{2}", "{T}", "{Q}", "{W/U}", "{2/R}",
        "{B/P}", "{S}", "{E}",
    ];
    let mut seen_shapes = BTreeSet::new();
    for sym in symbols {
        let badge = colorblind_pip_badge(sym);
        assert!(badge.raw_token.starts_with('{') && badge.raw_token.ends_with('}'));
        assert!(badge.ascii_code.starts_with('[') && badge.ascii_code.ends_with(']'));
        assert!(!badge.accessible_label.is_empty());
        assert!(!badge.vector_glyph_id.is_empty());
        assert!(
            seen_shapes.insert(badge.shape_code.clone()),
            "duplicate shape_code {} for {sym}",
            badge.shape_code
        );
    }

    let bare_white = colorblind_pip_badge("W");
    let braced_white = colorblind_pip_badge("{W}");
    assert_eq!(bare_white, braced_white);

    let unknown = colorblind_pip_badge("{Z}");
    assert_eq!(unknown.shape_code, "UNKNOWN");
    assert_eq!(unknown.ascii_code, "[Z]");

    let cost_badges = colorblind_pip_badges_for_cost("{1}{W}{U}");
    assert_eq!(cost_badges.len(), 3);
    assert_eq!(cost_badges[0].shape_code, "CIRCLE");
    assert_eq!(cost_badges[1].shape_code, "SUN");
    assert_eq!(cost_badges[2].shape_code, "DROP");
}

#[test]
fn reminder_folding_handles_nested_and_unbalanced_parens() {
    let text = "Flying (This creature can't be blocked (except by flyers).) Ward {2} (Pay {2}.)";
    let folded = fold_reminder_clauses(text, false);
    assert_eq!(folded.display_text, "Flying Ward {2}");
    assert_eq!(folded.folded_count, 2);
    assert_eq!(folded.unbalanced_paren_count, 0);
    assert_eq!(
        folded.folded_clauses[0],
        "This creature can't be blocked (except by flyers)."
    );
    assert_eq!(folded.folded_clauses[1], "Pay {2}.");

    let inline = fold_reminder_clauses(text, true);
    assert_eq!(inline.display_text, text);
    assert_eq!(inline.folded_count, 2);
    assert_eq!(inline.unbalanced_paren_count, 0);

    let unclosed = fold_reminder_clauses("Hexproof (Never drop rules text", false);
    assert_eq!(unclosed.unbalanced_paren_count, 1);
    assert!(unclosed.display_text.contains("Hexproof"));
    assert!(unclosed.display_text.contains("Never drop rules text"));

    let stray_close = fold_reminder_clauses("Vigilance) Draw a card.", false);
    assert_eq!(stray_close.unbalanced_paren_count, 1);
    assert!(stray_close.display_text.contains("Vigilance)"));
}

#[test]
fn hover_explainer_keeps_keywords_when_reminders_are_folded_and_caps_stack() {
    let input = CardHoverExplainerInput {
        title: "Astral Arbiter".to_string(),
        mana_cost: "{2}{W}{U}".to_string(),
        type_line: "Legendary Creature -- Angel".to_string(),
        oracle_text: "Flying (Only creatures with flying or reach can block it.) \
                      Vigilance, Lifelink, Deathtouch, Trample, Haste, First Strike, \
                      Double Strike, Menace, Reach, Flash, Indestructible, Ward {2}."
            .to_string(),
        explicit_mechanics: vec![MechanicKind::CommanderTax, MechanicKind::Goad],
        rule_keywords: vec![KeywordAbility::Flying, KeywordAbility::Vigilance],
        fold_reminders: true,
        max_explainer_depth: MAX_EXPLAINER_DEPTH + 4,
        max_explainer_cards: MAX_EXPLAINER_CARDS + 10,
        text_box: OracleTextBoxParams::default(),
    };

    let tooltip = build_card_hover_explainer(&input);
    assert_eq!(tooltip.pip_badges.len(), 3);
    assert_eq!(tooltip.folded_reminders.len(), 1);
    assert!(!tooltip.oracle_display_text.contains("Only creatures"));
    assert!(tooltip.keyword_chain.len() <= MAX_EXPLAINER_CARDS);
    assert!(
        tooltip
            .keyword_chain
            .iter()
            .all(|card| card.depth < MAX_EXPLAINER_DEPTH)
    );
    assert!(tooltip.chain_truncated_to_caps);
    assert!(tooltip.text_fit.total_height_px <= input.text_box.box_height_px);
    assert!(
        tooltip
            .keyword_chain
            .iter()
            .any(|card| card.mechanic == MechanicKind::Flying)
    );
}

#[test]
fn hover_explainer_digest_is_deterministic_and_sensitive() {
    let base = CardHoverExplainerInput {
        title: "Solar Vanguard".to_string(),
        mana_cost: "{1}{W}".to_string(),
        type_line: "Creature -- Soldier".to_string(),
        oracle_text: "First strike (Deals damage first.)".to_string(),
        fold_reminders: true,
        ..CardHoverExplainerInput::default()
    };
    let a = build_card_hover_explainer(&base);
    let b = build_card_hover_explainer(&base);
    assert_eq!(a, b);
    assert_eq!(a.digest_u64, b.digest_u64);

    let mut unfolded = base.clone();
    unfolded.fold_reminders = false;
    let c = build_card_hover_explainer(&unfolded);
    assert_ne!(a.oracle_display_text, c.oracle_display_text);
    assert_ne!(a.digest_u64, c.digest_u64);

    let mut zero_cap = base;
    zero_cap.max_explainer_cards = 0;
    let d = build_card_hover_explainer(&zero_cap);
    assert!(d.keyword_chain.is_empty());
    assert_ne!(a.digest_u64, d.digest_u64);
}
