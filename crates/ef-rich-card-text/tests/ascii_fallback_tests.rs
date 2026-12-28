#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{ColorblindPalette, ManaColor};
use ef_rich_card_text::{
    ASCII_FLAVOR_DIVIDER, ASCII_MODAL_BULLET, FontDistributionProfile, LOYALTY_MINUS_X,
    LOYALTY_PLUS_X, PUA_WHITE, RichCardTypesetter, SymbolKind, SymbolRenderMode,
    format_loyalty_badge_ascii, format_modal_bullet_ascii, format_saga_chapters_ascii,
    format_symbol_ascii, is_pure_ascii, render_laid_out_box_ascii, render_rich_text_ascii,
    render_rich_text_with_mode, replace_inline_symbols_ascii, sanitize_to_ascii,
    tokenize_oracle_text,
};

#[test]
fn wubrg_and_all_symbol_kinds_format_to_bracketed_pure_ascii() {
    assert_eq!(
        replace_inline_symbols_ascii("{W}{U}{B}{R}{G}"),
        "[W][U][B][R][G]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::White)),
        "[W]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::Blue)),
        "[U]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::Black)),
        "[B]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::Red)),
        "[R]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::Green)),
        "[G]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Mana(ManaColor::Colorless)),
        "[C]"
    );
    assert_eq!(format_symbol_ascii(&SymbolKind::Tap), "[T]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Untap), "[Q]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Energy), "[E]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Snow), "[S]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Chaos), "[CHAOS]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Planeswalk), "[P]");
    assert_eq!(format_symbol_ascii(&SymbolKind::Acorn), "[A]");
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Hybrid(ManaColor::White, ManaColor::Blue)),
        "[W/U]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Twobrid(ManaColor::Green)),
        "[2/G]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Phyrexian(ManaColor::Black)),
        "[B/P]"
    );
    assert_eq!(
        format_symbol_ascii(&SymbolKind::HybridPhyrexian(
            ManaColor::Green,
            ManaColor::White
        )),
        "[G/W/P]"
    );

    for n in 0_u8..=20 {
        let out = format_symbol_ascii(&SymbolKind::Generic(n));
        assert_eq!(out, format!("[{n}]"));
        assert!(is_pure_ascii(&out));
    }

    let weird = format_symbol_ascii(&SymbolKind::Unknown("§—★".to_string()));
    assert!(is_pure_ascii(&weird), "non-ASCII leaked: {weird:?}");
    assert!(weird.starts_with('[') && weird.ends_with(']'));
}

#[test]
fn sanitize_to_ascii_eliminates_all_common_tofu_characters_and_pua() {
    let input = format!(
        "Creature — Explorer · 3 × 4 • EF-HSR §3.1 — § 2.1 −5 “smart” ‘quotes’… → ← ↔ ≤ ≥ ≠ ± 90° {PUA_WHITE}\u{200B}café"
    );
    let sanitized = sanitize_to_ascii(&input);
    assert!(sanitized.is_ascii(), "non-ASCII leaked: {sanitized:?}");
    assert!(sanitized.contains("Creature -- Explorer | 3 x 4 * EF-HSR Sec. 3.1 -- Sec. 2.1 -5"));
    assert!(sanitized.contains("\"smart\" 'quotes'... -> <- <-> <= >= != +/- 90 deg"));
    assert!(sanitized.contains("cafe"));
    assert!(!sanitized.contains(PUA_WHITE));
    assert!(!sanitized.contains('\u{200B}'));
}

#[test]
fn loyalty_saga_and_modal_badges_emit_pure_ascii() {
    assert_eq!(format_loyalty_badge_ascii(2), "[+2]");
    assert_eq!(format_loyalty_badge_ascii(0), "[0]");
    assert_eq!(format_loyalty_badge_ascii(-3), "[-3]");
    assert_eq!(format_loyalty_badge_ascii(LOYALTY_PLUS_X), "[+X]");
    assert_eq!(format_loyalty_badge_ascii(LOYALTY_MINUS_X), "[-X]");
    assert_eq!(format_saga_chapters_ascii(&[1, 2]), "I, II --");
    assert_eq!(format_saga_chapters_ascii(&[3]), "III --");
    assert_eq!(format_modal_bullet_ascii(), ASCII_MODAL_BULLET);
    assert!(format_saga_chapters_ascii(&[1, 2, 3]).is_ascii());
    assert!(format_modal_bullet_ascii().is_ascii());
}

#[test]
fn render_rich_text_and_laid_out_box_ascii_are_pure_and_deterministic() {
    let oracle = "Choose two —\n\
        • Pay {W}{U}{B}{R}{G} and {T}: Gain {E}{E}. (Reminders stay safe — no § tofu.)\n\
        I, II — Create a 2/2 token.\n\
        [−3]: Deal 3 damage.";
    let flavor = Some("“Rules are meant to be broken.” — Astral Trailblazer");

    let rendered_a = render_rich_text_ascii(oracle, flavor);
    let rendered_b = RichCardTypesetter::default().render_ascii(oracle, flavor);
    assert_eq!(rendered_a, rendered_b);
    assert!(rendered_a.is_ascii(), "non-ASCII leaked: {rendered_a:?}");
    assert!(rendered_a.contains("[W][U][B][R][G]"));
    assert!(rendered_a.contains("[T]"));
    assert!(rendered_a.contains("[E][E]"));
    assert!(rendered_a.contains("I, II --"));
    assert!(rendered_a.contains("[-3]"));
    assert!(rendered_a.contains("* "));
    assert!(rendered_a.contains(ASCII_FLAVOR_DIVIDER));

    let layout = RichCardTypesetter::default().fit(oracle, flavor);
    let box_ascii_a = render_laid_out_box_ascii(&layout);
    let box_ascii_b = render_laid_out_box_ascii(&layout);
    assert_eq!(box_ascii_a, box_ascii_b);
    assert!(box_ascii_a.is_ascii(), "non-ASCII leaked: {box_ascii_a:?}");
    assert!(box_ascii_a.contains("[W][U][B][R][G]"));
    assert!(box_ascii_a.contains(ASCII_FLAVOR_DIVIDER));
}

#[test]
fn existing_svg_and_pua_modes_remain_preserved() {
    let spans = tokenize_oracle_text("{R}{T}: Deal 3 damage.", ColorblindPalette::Normal);
    let svg_html = render_rich_text_with_mode(
        &spans,
        SymbolRenderMode::InlineSvg,
        FontDistributionProfile::NonCommercial,
    );
    assert!(svg_html.contains(r#"<svg class="ef-mana-pip""#));

    let pua_html = render_rich_text_with_mode(
        &spans,
        SymbolRenderMode::ManaFontPua {
            font_hydrated: true,
        },
        FontDistributionProfile::NonCommercial,
    );
    assert!(pua_html.contains("ef-mana-pua"));
    assert!(pua_html.contains('\u{e603}'));
    assert!(pua_html.contains('\u{e61a}'));
}
