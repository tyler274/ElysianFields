#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{ColorblindPalette, ManaColor, WCAG_AAA_MIN_CONTRAST_X100};
use ef_rich_card_text::{
    DEFAULT_MAX_FONT_MILLI_PT, DEFAULT_MIN_FONT_MILLI_PT, InlineSymbol, LOYALTY_MINUS_X,
    LOYALTY_PLUS_X, LaidOutTextBox, RichCardTypesetter, RichTextSpan, SymbolKind,
    TextBoxConstraints, escape_xml, extract_hover_mechanics, fit_oracle_text_to_box,
    format_inline_symbol, format_loyalty_badge, format_saga_chapters, lookup_mechanic_id,
    parse_inline_symbol, parse_inline_symbol_kind, render_laid_out_box_html_svg,
    render_rich_text_html_svg, render_symbol_svg, showcase_rich_card_text,
    tokenize_oracle_and_flavor, tokenize_oracle_text,
};

#[test]
fn parses_all_colored_and_colorless_mana_symbols() {
    let cases = [
        ("{W}", ManaColor::White),
        ("{U}", ManaColor::Blue),
        ("{B}", ManaColor::Black),
        ("{R}", ManaColor::Red),
        ("{G}", ManaColor::Green),
        ("{C}", ManaColor::Colorless),
        ("{w}", ManaColor::White),
    ];
    for (token, expected) in cases {
        let sym = parse_inline_symbol(token, ColorblindPalette::Normal);
        assert_eq!(sym.kind, SymbolKind::Mana(expected));
        assert_eq!(sym.badge_text, expected.letter());
        assert_eq!(sym.shape_name, expected.shape_name());
        assert!(sym.meets_wcag_aaa());
    }
}

#[test]
fn parses_generic_mana_zero_through_twenty() {
    for n in 0_u8..=20 {
        let token = format!("{{{n}}}");
        let sym = parse_inline_symbol(&token, ColorblindPalette::Normal);
        assert_eq!(sym.kind, SymbolKind::Generic(n));
        assert_eq!(sym.badge_text, n.to_string());
        assert_eq!(sym.braced(), token);
    }
}

#[test]
fn parses_variable_mana_x_y_z() {
    for ch in ['X', 'Y', 'Z'] {
        let token = format!("{{{ch}}}");
        assert_eq!(parse_inline_symbol_kind(&token), SymbolKind::Variable(ch));
        let lower = format!("{{{}}}", ch.to_ascii_lowercase());
        assert_eq!(parse_inline_symbol_kind(&lower), SymbolKind::Variable(ch));
    }
}

#[test]
fn parses_all_ten_hybrid_mana_pairs() {
    let pairs = [
        ("{W/U}", ManaColor::White, ManaColor::Blue),
        ("{W/B}", ManaColor::White, ManaColor::Black),
        ("{U/B}", ManaColor::Blue, ManaColor::Black),
        ("{U/R}", ManaColor::Blue, ManaColor::Red),
        ("{B/R}", ManaColor::Black, ManaColor::Red),
        ("{B/G}", ManaColor::Black, ManaColor::Green),
        ("{R/G}", ManaColor::Red, ManaColor::Green),
        ("{R/W}", ManaColor::Red, ManaColor::White),
        ("{G/W}", ManaColor::Green, ManaColor::White),
        ("{G/U}", ManaColor::Green, ManaColor::Blue),
    ];
    for (token, a, b) in pairs {
        let sym = parse_inline_symbol(token, ColorblindPalette::Deuteranopia);
        assert_eq!(sym.kind, SymbolKind::Hybrid(a, b));
        assert!(sym.secondary_glyph.is_some());
        assert!(sym.secondary_foreground_hex.is_some());
        assert_eq!(sym.shape_name, "split-circle");
        assert!(sym.meets_wcag_aaa());
    }
}

#[test]
fn parses_all_five_twobrid_mana_symbols() {
    let cases = [
        ("{2/W}", ManaColor::White),
        ("{2/U}", ManaColor::Blue),
        ("{2/B}", ManaColor::Black),
        ("{2/R}", ManaColor::Red),
        ("{2/G}", ManaColor::Green),
    ];
    for (token, color) in cases {
        let sym = parse_inline_symbol(token, ColorblindPalette::Protanopia);
        assert_eq!(sym.kind, SymbolKind::Twobrid(color));
        assert_eq!(sym.badge_text, format!("2/{}", color.letter()));
        assert_eq!(sym.shape_name, "split-circle");
    }
}

#[test]
fn parses_all_five_phyrexian_mana_symbols() {
    let cases = [
        ("{W/P}", ManaColor::White),
        ("{U/P}", ManaColor::Blue),
        ("{B/P}", ManaColor::Black),
        ("{R/P}", ManaColor::Red),
        ("{G/P}", ManaColor::Green),
    ];
    for (token, color) in cases {
        let sym = parse_inline_symbol(token, ColorblindPalette::Tritanopia);
        assert_eq!(sym.kind, SymbolKind::Phyrexian(color));
        assert_eq!(sym.badge_text, format!("{}/P", color.letter()));
        assert_eq!(sym.shape_name, "phi-circle");
    }
}

#[test]
fn parses_hybrid_phyrexian_symbols() {
    let sym = parse_inline_symbol("{G/W/P}", ColorblindPalette::Normal);
    assert_eq!(
        sym.kind,
        SymbolKind::HybridPhyrexian(ManaColor::Green, ManaColor::White)
    );
    assert_eq!(sym.badge_text, "G/W/P");
    assert_eq!(sym.shape_name, "phi-circle");
    assert!(sym.secondary_glyph.is_some());
    assert!(sym.width_milli_em() > 1_200);
}

#[test]
fn parses_tap_untap_energy_snow_chaos_planeswalk_acorn() {
    let cases = [
        ("{T}", SymbolKind::Tap, "T", "arrow-cw"),
        ("{Q}", SymbolKind::Untap, "Q", "arrow-ccw"),
        ("{E}", SymbolKind::Energy, "E", "bolt"),
        ("{S}", SymbolKind::Snow, "S", "snowflake"),
        ("{CHAOS}", SymbolKind::Chaos, "CHAOS", "vortex"),
        ("{P}", SymbolKind::Planeswalk, "P", "planescape"),
        ("{A}", SymbolKind::Acorn, "A", "acorn"),
    ];
    for (token, expected_kind, expected_badge, expected_shape) in cases {
        let sym = parse_inline_symbol(token, ColorblindPalette::HighContrast);
        assert_eq!(sym.kind, expected_kind);
        assert_eq!(sym.badge_text, expected_badge);
        assert_eq!(sym.shape_name, expected_shape);
        assert_eq!(format_inline_symbol(&sym.kind), token);
    }
}

#[test]
fn unknown_symbols_gracefully_fallback_without_panicking() {
    for raw in ["{21}", "{W/W}", "{FOO}", "{01}", "{99/Z}", "{}"] {
        let sym = parse_inline_symbol(raw, ColorblindPalette::Normal);
        assert!(matches!(sym.kind, SymbolKind::Unknown(_)));
        assert!(sym.meets_wcag_aaa());
    }
    let unknown = parse_inline_symbol("{MYSTERY}", ColorblindPalette::Normal);
    assert_eq!(unknown.raw_token, "MYSTERY");
    assert_eq!(unknown.kind, SymbolKind::Unknown("MYSTERY".to_string()));
}

#[test]
fn all_colorblind_palettes_meet_wcag_aaa_for_every_symbol_class() {
    let tokens = [
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{0}", "{12}", "{X}", "{W/U}", "{R/G}", "{2/B}",
        "{U/P}", "{G/W/P}", "{T}", "{Q}", "{E}", "{S}", "{CHAOS}", "{P}", "{A}", "{CUSTOM}",
    ];
    for palette in ColorblindPalette::ALL {
        for token in tokens {
            let sym = parse_inline_symbol(token, palette);
            assert!(
                sym.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100,
                "palette={} token={} contrast={}",
                palette.as_str(),
                token,
                sym.contrast_ratio_x100
            );
        }
    }
}

#[test]
fn deuteranopia_and_protanopia_palettes_differ_from_normal_for_red_and_green() {
    let normal_r = parse_inline_symbol("{R}", ColorblindPalette::Normal);
    let protan_r = parse_inline_symbol("{R}", ColorblindPalette::Protanopia);
    let deuteran_g = parse_inline_symbol("{G}", ColorblindPalette::Deuteranopia);
    let normal_g = parse_inline_symbol("{G}", ColorblindPalette::Normal);
    assert_ne!(normal_r.foreground_hex, protan_r.foreground_hex);
    assert_ne!(normal_g.foreground_hex, deuteran_g.foreground_hex);
    assert_ne!(protan_r.shape_name, deuteran_g.shape_name);
}

#[test]
fn tokenizes_planeswalker_loyalty_badges_including_minus_x() {
    let oracle = "[+1]: Draw a card.\n[0]: Create a 1/1 token.\n[-3]: Destroy target permanent.\n[-X]: Deal X damage.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let badges: Vec<i16> = spans
        .iter()
        .filter_map(|span| match span {
            RichTextSpan::LoyaltyBadge(v) => Some(*v),
            _ => None,
        })
        .collect();
    assert_eq!(badges, vec![1, 0, -3, LOYALTY_MINUS_X]);
    assert_eq!(format_loyalty_badge(1), "[+1]");
    assert_eq!(format_loyalty_badge(0), "[0]");
    assert_eq!(format_loyalty_badge(-3), "[-3]");
    assert_eq!(format_loyalty_badge(LOYALTY_MINUS_X), "[-X]");
    assert_eq!(format_loyalty_badge(LOYALTY_PLUS_X), "[+X]");
}

#[test]
fn tokenizes_saga_chapter_badges() {
    let oracle = "I — Urza's Saga gains \"{T}: Add {C}.\"\nI, II — Scry 1.\nIII — Search your library for an artifact card.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let chapters: Vec<Vec<u8>> = spans
        .iter()
        .filter_map(|span| match span {
            RichTextSpan::SagaChapterBadge(c) => Some(c.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(chapters, vec![vec![1], vec![1, 2], vec![3]]);
    assert_eq!(format_saga_chapters(&[1, 2]), "I, II —");
}

#[test]
fn tokenizes_modal_bullets_and_paragraph_breaks() {
    let oracle = "Choose two —\n\n• Counter target spell.\n• Return target permanent to its owner's hand.\n• Tap all creatures your opponents control.\n• Draw a card.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let bullets = spans
        .iter()
        .filter(|s| matches!(s, RichTextSpan::ModalBullet))
        .count();
    let para_breaks = spans
        .iter()
        .filter(|s| matches!(s, RichTextSpan::ParagraphBreak))
        .count();
    let line_breaks = spans
        .iter()
        .filter(|s| matches!(s, RichTextSpan::LineBreak))
        .count();
    assert_eq!(bullets, 4);
    assert_eq!(para_breaks, 1);
    assert_eq!(line_breaks, 3);
}

#[test]
fn tokenizes_bold_keywords_and_ability_words() {
    let oracle = "Flying, first strike, vigilance\n\nLandfall — Whenever a land enters, gain 1 life.\n\nMetalcraft — If you control three or more artifacts, draw a card.\n\nPath Resonance — Deal 2 damage.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let keywords: Vec<(&str, &str)> = spans
        .iter()
        .filter_map(|s| match s {
            RichTextSpan::BoldKeyword {
                keyword,
                mechanic_id,
            } => Some((keyword.as_str(), mechanic_id.as_str())),
            _ => None,
        })
        .collect();
    assert!(keywords.contains(&("Flying", "flying")));
    assert!(keywords.contains(&("first strike", "first_strike")));
    assert!(keywords.contains(&("vigilance", "vigilance")));
    assert!(keywords.contains(&("Landfall", "landfall")));
    assert!(keywords.contains(&("Metalcraft", "metalcraft")));
    assert!(keywords.contains(&("Path Resonance", "path_resonance")));
}

#[test]
fn ability_words_without_dash_are_not_falsely_bolded() {
    let oracle = "This spell mentions landfall and metalcraft in ordinary prose.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let bold_count = spans
        .iter()
        .filter(|s| matches!(s, RichTextSpan::BoldKeyword { .. }))
        .count();
    assert_eq!(bold_count, 0);
}

#[test]
fn tokenizes_parenthesized_reminder_text_and_preserves_nested_parens() {
    let oracle = "Menace (This creature can't be blocked except by two or more creatures.) {T}: Add {G} (or {W} (if you control a Plains)).";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let reminders: Vec<&str> = spans
        .iter()
        .filter_map(|s| match s {
            RichTextSpan::ItalicReminder(r) => Some(r.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        reminders,
        vec![
            "(This creature can't be blocked except by two or more creatures.)",
            "(or {W} (if you control a Plains))",
        ]
    );
}

#[test]
fn tokenizes_flavor_text_separately_when_provided() {
    let spans = tokenize_oracle_and_flavor(
        "Destroy target creature.",
        Some("Silence falls across the shattered spire."),
        ColorblindPalette::Normal,
    );
    assert!(spans.contains(&RichTextSpan::ParagraphBreak));
    assert!(spans.contains(&RichTextSpan::ItalicFlavor(
        "Silence falls across the shattered spire.".to_string()
    )));
}

#[test]
fn does_not_split_keywords_inside_larger_words() {
    let oracle = "Trampling through the battlefield, flyers scramble past wardsmiths.";
    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let keywords: Vec<&str> = spans
        .iter()
        .filter_map(|s| match s {
            RichTextSpan::BoldKeyword { mechanic_id, .. } => Some(mechanic_id.as_str()),
            _ => None,
        })
        .collect();
    assert!(keywords.is_empty(), "unexpected matches: {keywords:?}");
}

#[test]
fn extracts_deduplicated_ordered_hover_mechanics() {
    let oracle = "Flying, Deathtouch\n\nFlying creatures you control gain Vigilance.\n\nPath Resonance — Scry 2, then draw a card.";
    let explicit = vec!["Trample".to_string(), "flying".to_string()];
    let ids = extract_hover_mechanics(oracle, &explicit);
    assert_eq!(
        ids,
        vec![
            "trample",
            "flying",
            "deathtouch",
            "vigilance",
            "path_resonance",
            "scry",
        ]
    );
    assert_eq!(
        lookup_mechanic_id("Divergent Equation"),
        Some("divergent_equation")
    );
}

#[test]
fn short_card_lightning_bolt_stays_crisp_at_14pt() {
    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(
        "Lightning Bolt deals 3 damage to any target.",
        Some("The sparkmage shrieked, calling on the rage of the storms."),
        &constraints,
        ColorblindPalette::Normal,
    );
    assert!(layout.fits);
    assert_eq!(layout.overflow_milli_px, 0);
    assert_eq!(layout.font_milli_pt, DEFAULT_MAX_FONT_MILLI_PT);
    assert!(layout.flavor_divider_y_milli_px.is_some());
}

#[test]
fn short_card_sol_ring_stays_crisp_at_14pt() {
    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(
        "{T}: Add {C}{C}.",
        Some(
            "Lost to time is the artificer's art of trapping light from a distant star in a ring of purest gold.",
        ),
        &constraints,
        ColorblindPalette::Normal,
    );
    assert!(layout.fits);
    assert_eq!(layout.font_milli_pt, DEFAULT_MAX_FONT_MILLI_PT);
    assert!(layout.lines.iter().any(|l| l.is_flavor));
    assert!(layout.lines.iter().any(|l| !l.is_flavor));
}

#[test]
fn verbose_600_char_commander_oracle_wall_shrinks_and_fits_without_clipping() {
    let verbose = "Vigilance, deathtouch, haste\n\n\
        This legendary Beast can't be blocked by creatures with power 2 or less, and combat damage that would be dealt by creatures you control can't be prevented.\n\n\
        Whenever it deals combat damage to an opponent, it deals that much damage to target planeswalker that player controls. Then investigate and surveil 1.\n\n\
        Landfall — Whenever a land enters the battlefield under your control, you may pay {G/W/P} or {2/G} and {T}. If you do, put a +1/+1 counter on target creature you control, gain {E}, and draw a card. (Activate this ability only once per turn.)";
    assert!(verbose.len() >= 550);

    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(verbose, None, &constraints, ColorblindPalette::Normal);
    assert!(
        layout.fits,
        "layout overflowed: {}",
        layout.overflow_milli_px
    );
    assert_eq!(layout.overflow_milli_px, 0);
    assert!(layout.font_milli_pt < DEFAULT_MAX_FONT_MILLI_PT);
    assert!(layout.font_milli_pt >= DEFAULT_MIN_FONT_MILLI_PT);
    assert_eq!(layout.font_milli_pt % 500, 0);
    assert!(layout.content_height_milli_px <= constraints.height_milli_px);
    assert!(layout.content_width_milli_px <= constraints.inner_width_milli_px());
}

#[test]
fn cryptic_command_modal_card_fits_with_bullets() {
    let oracle = "Choose two —\n\
        • Counter target spell.\n\
        • Return target permanent to its owner's hand.\n\
        • Tap all creatures your opponents control.\n\
        • Draw a card.";
    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(oracle, None, &constraints, ColorblindPalette::Normal);
    assert!(layout.fits);
    let bullet_count: usize = layout
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| matches!(t.span, RichTextSpan::ModalBullet))
        .count();
    assert_eq!(bullet_count, 4);
}

#[test]
fn urzas_saga_style_card_fits_with_chapter_badges() {
    let oracle = "I — This Saga gains \"{T}: Add {C}.\"\n\n\
        II — This Saga gains \"{2}, {T}: Create a 0/0 colorless Construct artifact creature token with 'This creature gets +1/+1 for each artifact you control.'\"\n\n\
        III — Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, then shuffle.";
    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(oracle, None, &constraints, ColorblindPalette::Normal);
    assert!(layout.fits);
    let badge_count: usize = layout
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| matches!(t.span, RichTextSpan::SagaChapterBadge(_)))
        .count();
    assert_eq!(badge_count, 3);
}

#[test]
fn planeswalker_multi_ability_card_fits_cleanly() {
    let oracle = "[+2]: Look at the top card of your library. You may put that card on the bottom of your library.\n\n\
        [0]: Draw three cards, then put two cards from your hand on top of your library in any order.\n\n\
        [-1]: Return target creature to its owner's hand.\n\n\
        [-12]: Exile all cards from target player's library, then that player shuffles their hand into their library.";
    let constraints = TextBoxConstraints::standard_card_oracle_box();
    let layout = fit_oracle_text_to_box(oracle, None, &constraints, ColorblindPalette::Normal);
    assert!(layout.fits);
    let badge_count: usize = layout
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| matches!(t.span, RichTextSpan::LoyaltyBadge(_)))
        .count();
    assert_eq!(badge_count, 4);
}

#[test]
fn extremely_tiny_box_reports_overflow_without_panicking() {
    let tiny = TextBoxConstraints::new(60_000, 30_000);
    let layout = fit_oracle_text_to_box(
        "This text is far too long to fit inside a tiny 60 by 30 pixel box even at eight point font.",
        None,
        &tiny,
        ColorblindPalette::Normal,
    );
    assert!(!layout.fits);
    assert_eq!(layout.font_milli_pt, DEFAULT_MIN_FONT_MILLI_PT);
    assert!(layout.overflow_milli_px > 0);
}

#[test]
fn html_svg_renderer_escapes_all_xml_special_characters() {
    let raw = r#"<script>&"alert('xss')"</script>"#;
    assert_eq!(
        escape_xml(raw),
        "&lt;script&gt;&amp;&quot;alert(&#39;xss&#39;)&quot;&lt;/script&gt;"
    );

    let spans = tokenize_oracle_text(
        "If <target> & \"owner's\" {W/U} spell resolves (pay {T} & <1>)",
        ColorblindPalette::Normal,
    );
    let html = render_rich_text_html_svg(&spans, Some("Flavor <'&\">"), ColorblindPalette::Normal);
    assert!(!html.contains("<target>"));
    assert!(!html.contains("<1>"));
    assert!(html.contains("&lt;target&gt;"));
    assert!(html.contains("&amp;"));
    assert!(html.contains("&quot;owner&#39;s&quot;"));
    assert!(html.contains("ef-flavor-divider"));
    assert!(html.contains("<svg class=\"ef-mana-pip\""));
    assert!(html.contains("data-symbol=\"W/U\""));
    assert!(html.contains("data-symbol=\"T\""));
}

#[test]
fn render_symbol_svg_includes_accessibility_attributes_and_contrast() {
    let sym = InlineSymbol::parse("{G/W/P}", ColorblindPalette::Deuteranopia);
    let svg = render_symbol_svg(&sym, 16);
    assert!(svg.starts_with("<svg "));
    assert!(svg.ends_with("</svg>"));
    assert!(svg.contains("role=\"img\""));
    assert!(svg.contains("aria-label=\"Phyrexian Green or White hybrid mana\""));
    assert!(svg.contains("data-shape=\"phi-circle\""));
    assert!(svg.contains(&format!("data-contrast=\"{}\"", sym.contrast_ratio_x100)));
    assert!(svg.contains("<title>"));
}

#[test]
fn layout_digest_is_deterministic_and_sensitive_to_palette_and_text() {
    let ts_normal = RichCardTypesetter::with_palette(ColorblindPalette::Normal);
    let ts_hc = RichCardTypesetter::with_palette(ColorblindPalette::HighContrast);
    let oracle = "{T}: Add {G/U}. Landfall — Draw a card.";
    let l1 = ts_normal.fit(oracle, None);
    let l2 = ts_normal.fit(oracle, None);
    let l3 = ts_hc.fit(oracle, None);
    let l4 = ts_normal.fit("{T}: Add {R/W}.", None);

    assert_eq!(l1.digest_hex.len(), 16);
    assert_eq!(l1.digest_hex, l2.digest_hex);
    assert_ne!(l1.digest_hex, l3.digest_hex);
    assert_ne!(l1.digest_hex, l4.digest_hex);

    let html = render_laid_out_box_html_svg(&l1);
    assert!(html.contains(&l1.digest_hex));
}

#[test]
fn laid_out_text_box_round_trips_through_serde_json() {
    let ts = RichCardTypesetter::default();
    let layout = ts.fit(
        "Flying\n\n[+1]: Add {U/R}. (Use only once each turn.)",
        Some("Stars drift in silence."),
    );
    let json = ts.layout_json(&layout).expect("serialize layout JSON");
    let decoded: LaidOutTextBox = serde_json::from_str(&json).expect("deserialize layout JSON");
    assert_eq!(layout, decoded);
}

#[test]
fn showcase_helper_produces_verified_summary() {
    let summary = showcase_rich_card_text();
    assert_eq!(summary.short_card_font_milli_pt, DEFAULT_MAX_FONT_MILLI_PT);
    assert!(summary.verbose_card_font_milli_pt < DEFAULT_MAX_FONT_MILLI_PT);
    assert!(summary.verbose_card_fits);
    assert!(summary.saga_card_fits);
    assert!(
        summary
            .verbose_hover_mechanics
            .contains(&"landfall".to_string())
    );
    assert!(
        summary
            .verbose_hover_mechanics
            .contains(&"deathtouch".to_string())
    );
    assert!(summary.min_symbol_contrast_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
    assert!(summary.sample_html_svg_bytes > 200);
    assert_eq!(summary.verbose_digest_hex.len(), 16);
}
