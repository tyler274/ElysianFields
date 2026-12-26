#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{ColorblindPalette, ManaColor};
use ef_rich_card_text::{
    FontDistributionProfile, InlineSymbol, LOYALTY_MINUS_X, LOYALTY_PLUS_X, MANA_FONT_CSS_PATH,
    MANA_FONT_FAMILY, MANA_FONT_LICENSE, MANA_FONT_TTF_PATH, MANA_FONT_WEB_MIRROR_DIR,
    MANA_FONT_WOFF2_PATH, PUA_ACORN, PUA_BLACK, PUA_BLUE, PUA_CHAOS, PUA_COLORLESS, PUA_ENERGY,
    PUA_GREEN, PUA_LOYALTY_DOWN, PUA_LOYALTY_UP, PUA_LOYALTY_ZERO, PUA_PHYREXIAN, PUA_PLANESWALK,
    PUA_RED, PUA_SAGA_EMBLEM, PUA_SNOW, PUA_TAP, PUA_UNTAP, PUA_VARIABLE_X, PUA_VARIABLE_Y,
    PUA_VARIABLE_Z, PUA_WHITE, SymbolKind, SymbolRenderMode, generate_local_mana_font_css,
    is_mana_font_allowed, is_pua_char, mana_font_glyph, mana_font_glyph_for_loyalty,
    mana_font_glyph_for_saga_chapter, render_rich_text_with_mode,
    render_rich_text_with_mode_and_palette, render_symbol_with_mode, resolve_effective_symbol_mode,
    tokenize_oracle_text,
};

#[test]
fn every_symbol_kind_has_valid_pua_codepoint_and_ms_css_classes() {
    let wubrg = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let mut all_kinds: Vec<SymbolKind> = Vec::new();
    for c in wubrg {
        all_kinds.push(SymbolKind::Mana(c));
        all_kinds.push(SymbolKind::Twobrid(c));
        all_kinds.push(SymbolKind::Phyrexian(c));
    }
    all_kinds.push(SymbolKind::Mana(ManaColor::Colorless));
    for n in 0_u8..=20 {
        all_kinds.push(SymbolKind::Generic(n));
    }
    for ch in ['X', 'Y', 'Z'] {
        all_kinds.push(SymbolKind::Variable(ch));
    }
    for a in wubrg {
        for b in wubrg {
            if a != b {
                all_kinds.push(SymbolKind::Hybrid(a, b));
                all_kinds.push(SymbolKind::HybridPhyrexian(a, b));
            }
        }
    }
    all_kinds.extend([
        SymbolKind::Tap,
        SymbolKind::Untap,
        SymbolKind::Energy,
        SymbolKind::Snow,
        SymbolKind::Chaos,
        SymbolKind::Planeswalk,
        SymbolKind::Acorn,
        SymbolKind::Unknown("FOO".to_string()),
    ]);

    for kind in all_kinds {
        let glyph = mana_font_glyph(&kind);
        assert!(
            glyph.all_codepoints_in_pua(),
            "non-PUA codepoint for {kind:?}: {glyph:?}"
        );
        assert!(
            glyph.css_classes.starts_with("ms "),
            "missing ms prefix for {kind:?}: {}",
            glyph.css_classes
        );
        assert!(
            !glyph.pua_string().is_empty(),
            "empty pua_string for {kind:?}"
        );
    }
}

#[test]
fn wubrg_generic_and_special_symbols_map_to_exact_pua_codepoints() {
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::White)).pua_char,
        PUA_WHITE
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::Blue)).pua_char,
        PUA_BLUE
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::Black)).pua_char,
        PUA_BLACK
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::Red)).pua_char,
        PUA_RED
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::Green)).pua_char,
        PUA_GREEN
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Mana(ManaColor::Colorless)).pua_char,
        PUA_COLORLESS
    );
    assert_eq!(PUA_WHITE, '\u{e600}');
    assert_eq!(PUA_BLUE, '\u{e601}');
    assert_eq!(PUA_BLACK, '\u{e602}');
    assert_eq!(PUA_RED, '\u{e603}');
    assert_eq!(PUA_GREEN, '\u{e604}');
    assert_eq!(PUA_COLORLESS, '\u{e904}');
    assert_eq!(PUA_ENERGY, '\u{e907}');
    assert_eq!(PUA_ACORN, '\u{e991}');

    for n in 0_u8..=15 {
        let expected = char::from_u32(0xe605 + u32::from(n)).expect("valid PUA");
        assert_eq!(mana_font_glyph(&SymbolKind::Generic(n)).pua_char, expected);
    }
    for n in 16_u8..=20 {
        let expected = char::from_u32(0xe62a + u32::from(n - 16)).expect("valid PUA");
        assert_eq!(mana_font_glyph(&SymbolKind::Generic(n)).pua_char, expected);
    }

    assert_eq!(
        mana_font_glyph(&SymbolKind::Variable('X')).pua_char,
        PUA_VARIABLE_X
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Variable('Y')).pua_char,
        PUA_VARIABLE_Y
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Variable('Z')).pua_char,
        PUA_VARIABLE_Z
    );
    assert_eq!(
        mana_font_glyph(&SymbolKind::Phyrexian(ManaColor::White)).pua_char,
        PUA_PHYREXIAN
    );
    assert_eq!(mana_font_glyph(&SymbolKind::Snow).pua_char, PUA_SNOW);
    assert_eq!(mana_font_glyph(&SymbolKind::Tap).pua_char, PUA_TAP);
    assert_eq!(mana_font_glyph(&SymbolKind::Untap).pua_char, PUA_UNTAP);
    assert_eq!(
        mana_font_glyph(&SymbolKind::Planeswalk).pua_char,
        PUA_PLANESWALK
    );
    assert_eq!(mana_font_glyph(&SymbolKind::Chaos).pua_char, PUA_CHAOS);
    assert_eq!(mana_font_glyph(&SymbolKind::Energy).pua_char, PUA_ENERGY);
    assert_eq!(mana_font_glyph(&SymbolKind::Acorn).pua_char, PUA_ACORN);
}

#[test]
fn hybrid_twobrid_and_hybrid_phyrexian_emit_split_pua_pairs_and_ms_split() {
    let wu = mana_font_glyph(&SymbolKind::Hybrid(ManaColor::White, ManaColor::Blue));
    assert!(wu.is_split);
    assert_eq!(wu.pua_char, '\u{e600}');
    assert_eq!(wu.secondary_pua_char, Some('\u{e601}'));
    assert_eq!(wu.tertiary_pua_char, None);
    assert_eq!(wu.css_classes, "ms ms-wu ms-cost ms-split ms-shadow");

    let two_r = mana_font_glyph(&SymbolKind::Twobrid(ManaColor::Red));
    assert!(two_r.is_split);
    assert_eq!(two_r.pua_char, '\u{e607}');
    assert_eq!(two_r.secondary_pua_char, Some('\u{e603}'));
    assert_eq!(two_r.css_classes, "ms ms-2r ms-cost ms-split ms-shadow");

    let gwp = mana_font_glyph(&SymbolKind::HybridPhyrexian(
        ManaColor::Green,
        ManaColor::White,
    ));
    assert!(gwp.is_split);
    assert_eq!(gwp.pua_char, '\u{e618}');
    assert_eq!(gwp.secondary_pua_char, Some('\u{e604}'));
    assert_eq!(gwp.tertiary_pua_char, Some('\u{e600}'));
    assert_eq!(gwp.css_classes, "ms ms-gwp ms-cost ms-split ms-shadow");
}

#[test]
fn bevy_pua_string_emits_exact_unicode_pua_chars() {
    let w = mana_font_glyph(&SymbolKind::Mana(ManaColor::White));
    assert_eq!(w.pua_string(), "\u{e600}");

    let tap = mana_font_glyph(&SymbolKind::Tap);
    assert_eq!(tap.pua_string(), "\u{e61a}");

    let br = mana_font_glyph(&SymbolKind::Hybrid(ManaColor::Black, ManaColor::Red));
    assert_eq!(br.pua_string(), "\u{e602}\u{e603}");

    let bgp = mana_font_glyph(&SymbolKind::HybridPhyrexian(
        ManaColor::Black,
        ManaColor::Green,
    ));
    assert_eq!(bgp.pua_string(), "\u{e618}\u{e602}\u{e604}");
    assert!(bgp.pua_string().chars().all(is_pua_char));
}

#[test]
fn loyalty_badges_map_to_up_zero_down_pua_and_css_classes() {
    let up = mana_font_glyph_for_loyalty(3);
    assert_eq!(up.pua_char, PUA_LOYALTY_UP);
    assert_eq!(up.pua_string(), "\u{e623}");
    assert_eq!(up.css_classes, "ms ms-loyalty-up ms-loyalty-3");

    let zero = mana_font_glyph_for_loyalty(0);
    assert_eq!(zero.pua_char, PUA_LOYALTY_ZERO);
    assert_eq!(zero.pua_string(), "\u{e624}");
    assert_eq!(zero.css_classes, "ms ms-loyalty-zero ms-loyalty-0");

    let down = mana_font_glyph_for_loyalty(-2);
    assert_eq!(down.pua_char, PUA_LOYALTY_DOWN);
    assert_eq!(down.pua_string(), "\u{e625}");
    assert_eq!(down.css_classes, "ms ms-loyalty-down ms-loyalty-2");

    let plus_x = mana_font_glyph_for_loyalty(LOYALTY_PLUS_X);
    assert_eq!(plus_x.css_classes, "ms ms-loyalty-up ms-loyalty-x");

    let minus_x = mana_font_glyph_for_loyalty(LOYALTY_MINUS_X);
    assert_eq!(minus_x.css_classes, "ms ms-loyalty-down ms-loyalty-x");
}

#[test]
fn saga_chapters_map_to_saga_emblem_pua_and_css_classes() {
    for ch in 1_u8..=5 {
        let glyph = mana_font_glyph_for_saga_chapter(ch);
        assert_eq!(glyph.pua_char, PUA_SAGA_EMBLEM);
        assert_eq!(glyph.pua_string(), "\u{e927}");
        assert_eq!(glyph.css_classes, format!("ms ms-saga ms-saga-{ch}"));
    }
    assert_eq!(
        mana_font_glyph_for_saga_chapter(0).css_classes,
        "ms ms-saga ms-saga-1"
    );
    assert_eq!(
        mana_font_glyph_for_saga_chapter(9).css_classes,
        "ms ms-saga ms-saga-5"
    );
}

#[test]
fn commercial_profile_always_fails_closed_to_inline_svg_even_when_hydrated() {
    let modes = [
        SymbolRenderMode::InlineSvg,
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        SymbolRenderMode::ManaFontPua {
            font_hydrated: true,
        },
    ];
    let spans = tokenize_oracle_text("{W}{W/U}{T}: Add {G}.", ColorblindPalette::Normal);

    for mode in modes {
        assert_eq!(
            resolve_effective_symbol_mode(mode, FontDistributionProfile::Commercial),
            SymbolRenderMode::InlineSvg
        );
        assert!(!is_mana_font_allowed(
            mode,
            FontDistributionProfile::Commercial
        ));

        let html = render_rich_text_with_mode(&spans, mode, FontDistributionProfile::Commercial);
        assert!(html.contains(r#"data-symbol-mode="inline-svg""#));
        assert!(html.contains(r#"<svg class="ef-mana-pip""#));
        assert!(!html.contains(r#"<i class="ms "#));
        assert!(!html.contains("ef-mana-pua"));
    }
}

#[test]
fn non_commercial_unhydrated_falls_back_to_inline_svg() {
    let css_unhydrated = SymbolRenderMode::ManaFontCss {
        font_hydrated: false,
    };
    let pua_unhydrated = SymbolRenderMode::ManaFontPua {
        font_hydrated: false,
    };
    let spans = tokenize_oracle_text("{2}{U}{U}", ColorblindPalette::Normal);

    for mode in [css_unhydrated, pua_unhydrated] {
        assert!(!is_mana_font_allowed(
            mode,
            FontDistributionProfile::NonCommercial
        ));
        let html = render_rich_text_with_mode(&spans, mode, FontDistributionProfile::NonCommercial);
        assert!(html.contains(r#"data-symbol-mode="inline-svg""#));
        assert!(html.contains(r#"<svg class="ef-mana-pip""#));
        assert!(!html.contains(r#"<i class="ms "#));
        assert!(!html.contains("ef-mana-pua"));
    }
}

#[test]
fn non_commercial_hydrated_css_emits_ms_cost_shadow_html_with_aria_labels() {
    let mode = SymbolRenderMode::ManaFontCss {
        font_hydrated: true,
    };
    assert!(is_mana_font_allowed(
        mode,
        FontDistributionProfile::NonCommercial
    ));

    let spans = tokenize_oracle_text(
        "[+1]: Pay {W}, {W/U}, {W/P}, or {T}.\n\nI — Draw a card.",
        ColorblindPalette::Normal,
    );
    let html = render_rich_text_with_mode(&spans, mode, FontDistributionProfile::NonCommercial);
    assert!(html.contains(r#"data-symbol-mode="mana-font-css""#));
    assert!(html.contains(r#"class="ms ms-w ms-cost ms-shadow""#));
    assert!(html.contains(r#"class="ms ms-wu ms-cost ms-split ms-shadow""#));
    assert!(html.contains(r#"class="ms ms-wp ms-cost ms-shadow""#));
    assert!(html.contains(r#"class="ms ms-tap ms-cost""#));
    assert!(html.contains(r#"class="ms ms-loyalty-up ms-loyalty-1""#));
    assert!(html.contains(r#"class="ms ms-saga ms-saga-1""#));
    assert!(html.contains(r#"aria-label="White mana""#));
    assert!(!html.contains(r#"<svg class="ef-mana-pip""#));
}

#[test]
fn non_commercial_hydrated_pua_mode_emits_exact_pua_spans() {
    let mode = SymbolRenderMode::ManaFontPua {
        font_hydrated: true,
    };
    let spans = tokenize_oracle_text("{R}{T}", ColorblindPalette::Normal);
    let html = render_rich_text_with_mode(&spans, mode, FontDistributionProfile::NonCommercial);
    assert!(html.contains(r#"data-symbol-mode="mana-font-pua""#));
    assert!(html.contains("ef-mana-pua"));
    assert!(html.contains(&format!("font-family:'{MANA_FONT_FAMILY}',sans-serif")));
    assert!(html.contains('\u{e603}'));
    assert!(html.contains('\u{e61a}'));
    assert!(!html.contains(r#"<svg class="ef-mana-pip""#));
}

#[test]
fn unknown_symbol_always_falls_back_to_inline_svg_even_in_mana_font_mode() {
    let sym = InlineSymbol::parse("{MYSTERY}", ColorblindPalette::Normal);
    let rendered = render_symbol_with_mode(
        &sym,
        14,
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        FontDistributionProfile::NonCommercial,
    );
    assert!(rendered.starts_with(r#"<svg class="ef-mana-pip""#));
    assert!(rendered.contains(r#"data-symbol="MYSTERY""#));
}

#[test]
fn reminder_text_inline_symbols_respect_licensing_gate() {
    let spans = tokenize_oracle_text(
        "Vigilance (Tap {T} or pay {G} to activate.)",
        ColorblindPalette::Normal,
    );

    let css_html = render_rich_text_with_mode_and_palette(
        &spans,
        Some("Flavor text stays intact."),
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        FontDistributionProfile::NonCommercial,
        ColorblindPalette::HighContrast,
    );
    assert!(css_html.contains(r#"class="ms ms-tap ms-cost""#));
    assert!(css_html.contains(r#"class="ms ms-g ms-cost ms-shadow""#));
    assert!(css_html.contains("ef-flavor-divider"));

    let commercial_html = render_rich_text_with_mode_and_palette(
        &spans,
        None,
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        FontDistributionProfile::Commercial,
        ColorblindPalette::HighContrast,
    );
    assert!(commercial_html.contains(r#"<svg class="ef-mana-pip""#));
    assert!(!commercial_html.contains(r#"<i class="ms "#));
}

#[test]
fn local_mana_font_css_contains_zero_external_urls() {
    let css = generate_local_mana_font_css("/fonts");
    let lower = css.to_ascii_lowercase();
    assert!(!lower.contains("http://"));
    assert!(!lower.contains("https://"));
    assert!(!lower.contains("cdn."));
    assert!(!lower.contains("data:"));
    assert!(!lower.contains("url('//"));

    assert!(css.contains("@font-face"));
    assert!(css.contains("url('/fonts/mana.woff2') format('woff2')"));
    assert!(css.contains("url('/fonts/mana.ttf') format('truetype')"));
    assert!(css.contains(".ms-cost"));
    assert!(css.contains(".ms-shadow"));
    assert!(css.contains(".ms-split"));
    assert!(css.contains(".ms-w::before { content: '\\e600'; }"));
    assert!(css.contains(".ms-20::before { content: '\\e62e'; }"));
    assert!(css.contains(".ms-loyalty-up::before { content: '\\e623'; }"));
    assert!(css.contains(".ms-saga::before { content: '\\e927'; }"));
}

#[test]
fn local_mana_font_css_sanitizes_external_base_urls_to_local_fonts() {
    let hostile_inputs = [
        "https://cdn.example.com/mana",
        "http://evil.invalid/fonts",
        "//cdn.example.org/assets",
        "data:font/woff2;base64,AAAA",
        "",
    ];
    for input in hostile_inputs {
        let css = generate_local_mana_font_css(input);
        let lower = css.to_ascii_lowercase();
        assert!(!lower.contains("http://"), "leaked http:// for {input}");
        assert!(!lower.contains("https://"), "leaked https:// for {input}");
        assert!(!lower.contains("cdn."), "leaked cdn. for {input}");
        assert!(css.contains("url('/fonts/mana.woff2')"));
    }

    let custom = generate_local_mana_font_css("/assets/local-fonts/");
    assert!(custom.contains("url('/assets/local-fonts/mana.woff2')"));
}

#[test]
fn mana_font_constants_match_expected_offline_paths() {
    assert_eq!(MANA_FONT_TTF_PATH, "assets/fonts/mana/mana.ttf");
    assert_eq!(MANA_FONT_WOFF2_PATH, "assets/fonts/mana/mana.woff2");
    assert_eq!(MANA_FONT_CSS_PATH, "assets/fonts/mana/mana.min.css");
    assert_eq!(
        MANA_FONT_WEB_MIRROR_DIR,
        "crates/ef-wasm-web-client/web/fonts"
    );
    assert!(MANA_FONT_LICENSE.contains("SIL OFL 1.1"));
    assert!(MANA_FONT_LICENSE.contains("MIT"));
}
