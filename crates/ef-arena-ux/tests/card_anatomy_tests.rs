//! Integration tests for card anatomy, mana-font tokenizer, dynamic oracle text-fit solver,
//! and recursive nested keyword/mechanics explainer stack.

use std::collections::BTreeSet;

use ef_arena_ux::{
    ALL_MECHANICS, ArtFrameSlot, CardAnatomyInput, CardRarity, CardRenderSpec, CardSurfaceFlags,
    FoilFinish, InlineTextToken, IntaglioGemTier, MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH,
    ManaPipColor, ManaTokenKind, MechanicKind, OracleTextBoxParams, RarityBadgeSpec, StatBoxSpec,
    build_card_render_spec, build_explainer_stack, build_explainer_stack_bounded,
    card_render_spec_from_def, compute_layout_height_clamped, extract_mechanics_from_text,
    fit_oracle_text, mana_cost_strip_from_rule_cost, mana_glyph_for_symbol, tokenize_ascii_stats,
    tokenize_inline_text, tokenize_mana_cost,
};
use ef_mtg_rules::{
    CardDef, CardDefId, Color, ColorIdentity, CommanderLegality, KeywordAbility, ManaCost,
    ManaSymbol,
};

#[test]
fn mana_tokenizer_covers_colors_generic_tap_hybrid_twobrid_phyrexian_snow_energy() {
    let basic_tokens = [
        ("{W}", '\u{e600}', "ms-w", "ef_glyph_mana_w"),
        ("{U}", '\u{e601}', "ms-u", "ef_glyph_mana_u"),
        ("{B}", '\u{e602}', "ms-b", "ef_glyph_mana_b"),
        ("{R}", '\u{e603}', "ms-r", "ef_glyph_mana_r"),
        ("{G}", '\u{e604}', "ms-g", "ef_glyph_mana_g"),
        ("{C}", '\u{e904}', "ms-c", "ef_glyph_mana_c"),
        ("{X}", '\u{e615}', "ms-x", "ef_glyph_variable_x"),
        ("{T}", '\u{e61a}', "ms-tap", "ef_glyph_tap"),
        ("{Q}", '\u{e61b}', "ms-untap", "ef_glyph_untap"),
        ("{S}", '\u{e619}', "ms-s", "ef_glyph_snow"),
        ("{E}", '\u{e907}', "ms-e", "ef_glyph_energy"),
    ];

    for (raw, expected_pua, expected_css, expected_vec) in basic_tokens {
        let glyph = mana_glyph_for_symbol(raw).expect("symbol should resolve");
        assert_eq!(glyph.raw_token, raw);
        assert_eq!(glyph.pua_primary, expected_pua);
        assert!(glyph.css_class.contains(expected_css));
        assert_eq!(glyph.vector_glyph_id, expected_vec);
        assert_eq!(glyph.pua_secondary, None);
    }

    for n in 0u8..=20u8 {
        let token = format!("{{{n}}}");
        let glyph = mana_glyph_for_symbol(&token).expect("generic mana should resolve");
        assert_eq!(glyph.kind, ManaTokenKind::Generic(n));
        assert!(glyph.css_class.contains(&format!("ms-{n}")));
        assert_eq!(glyph.vector_glyph_id, format!("ef_glyph_generic_{n}"));
        let code = glyph.pua_primary as u32;
        assert!((0xe000..=0xf8ff).contains(&code));
    }
    assert!(mana_glyph_for_symbol("{21}").is_none());

    let hybrid = mana_glyph_for_symbol("{W/U}").expect("hybrid resolves");
    assert_eq!(
        hybrid.kind,
        ManaTokenKind::Hybrid(ManaPipColor::White, ManaPipColor::Blue)
    );
    assert_eq!(hybrid.pua_primary, '\u{e600}');
    assert_eq!(hybrid.pua_secondary, Some('\u{e601}'));
    assert!(hybrid.css_class.contains("ms-wu"));
    assert_eq!(hybrid.vector_glyph_id, "ef_glyph_hybrid_wu");

    let twobrid = mana_glyph_for_symbol("{2/R}").expect("twobrid resolves");
    assert_eq!(twobrid.kind, ManaTokenKind::Twobrid(ManaPipColor::Red));
    assert_eq!(twobrid.pua_primary, '\u{e607}');
    assert_eq!(twobrid.pua_secondary, Some('\u{e603}'));
    assert!(twobrid.css_class.contains("ms-2r"));
    assert_eq!(twobrid.vector_glyph_id, "ef_glyph_twobrid_2r");

    let phyrexian = mana_glyph_for_symbol("{G/P}").expect("phyrexian resolves");
    assert_eq!(
        phyrexian.kind,
        ManaTokenKind::Phyrexian(ManaPipColor::Green)
    );
    assert_eq!(phyrexian.pua_primary, '\u{e618}');
    assert_eq!(phyrexian.pua_secondary, Some('\u{e604}'));
    assert!(phyrexian.css_class.contains("ms-gp"));
    assert_eq!(phyrexian.vector_glyph_id, "ef_glyph_phyrexian_g");
    assert_eq!(phyrexian.pua_string().chars().count(), 2);
}

#[test]
fn tokenizer_handles_inline_text_malformed_braces_and_rule_cost_bridge() {
    let tokens = tokenize_inline_text("{T}: Add {W/U} or {2/B}. Unclosed {W and unknown {FOO}.");
    let symbol_tokens: Vec<&str> = tokens
        .iter()
        .filter_map(|t| match t {
            InlineTextToken::Symbol(g) => Some(g.raw_token.as_str()),
            InlineTextToken::Text(_) => None,
        })
        .collect();
    assert_eq!(symbol_tokens, vec!["{T}", "{W/U}", "{2/B}"]);

    let cost_strip = tokenize_mana_cost("{3}{W}{U}{P/invalid}{S}");
    assert_eq!(cost_strip.len(), 4);

    let rule_cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Colorless,
        ManaSymbol::VariableX,
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Phyrexian(Color::Green),
    ]);
    let bridged = mana_cost_strip_from_rule_cost(&rule_cost);
    assert_eq!(bridged.len(), 6);
    assert_eq!(bridged[0].kind, ManaTokenKind::Generic(2));
    assert_eq!(bridged[1].kind, ManaTokenKind::Mana(ManaPipColor::Blue));
    assert_eq!(
        bridged[2].kind,
        ManaTokenKind::Mana(ManaPipColor::Colorless)
    );
    assert_eq!(bridged[3].kind, ManaTokenKind::VariableX);
    assert_eq!(
        bridged[4].kind,
        ManaTokenKind::Hybrid(ManaPipColor::White, ManaPipColor::Blue)
    );
    assert_eq!(
        bridged[5].kind,
        ManaTokenKind::Phyrexian(ManaPipColor::Green)
    );

    let sample = b"{W}{U/B}{unclosed{{T}";
    let (steps, count) = tokenize_ascii_stats(sample);
    assert!(steps <= sample.len());
    assert!(count <= sample.len());
}

#[test]
fn oracle_text_fit_scales_down_and_clamps_long_commander_walls() {
    let params = OracleTextBoxParams::default();

    let short_tokens = tokenize_inline_text("Flying, vigilance");
    let short_fit = fit_oracle_text(&short_tokens, params);
    assert_eq!(short_fit.font_size_px, params.base_font_px);
    assert_eq!(short_fit.font_scale_bps, 10_000);
    assert!(!short_fit.overflows);
    assert_eq!(short_fit.truncated_lines, 0);
    assert!(short_fit.total_height_px <= params.box_height_px);

    let medium_text = concat!(
        "Whenever you cast a historic spell, draw a card and pay {1} to create a Clue token.\n",
        "{T}: Add {W}{U}. Spend this mana only to cast commander spells or activate abilities.\n",
        "Whenever a creature you control attacks alone, it gains double strike and lifelink until end of turn."
    );
    let medium_fit = fit_oracle_text(&tokenize_inline_text(medium_text), params);
    assert!(medium_fit.font_size_px < params.base_font_px);
    assert!(medium_fit.font_size_px >= params.min_font_px);
    assert!(medium_fit.total_height_px <= params.box_height_px);
    assert!(medium_fit.used_steps >= 2);

    let huge_text = [
        "Whenever a creature attacks a player other than you, gain 1 life and scry 1 and draw a card if you are the monarch or hold the initiative.";
        12
    ]
    .join("\n");
    let huge_fit = fit_oracle_text(&tokenize_inline_text(&huge_text), params);
    assert_eq!(huge_fit.font_size_px, params.min_font_px);
    assert!(huge_fit.overflows);
    assert!(huge_fit.truncated_lines > 0);
    assert!(huge_fit.total_height_px <= params.box_height_px);
    assert!(
        huge_fit
            .wrapped_lines
            .last()
            .is_some_and(|line| line.ends_with("..."))
    );

    let (clamped, overflow) = compute_layout_height_clamped(50, u32::MAX, u32::MAX, 10, 10);
    assert_eq!(clamped, 50);
    assert!(overflow);
}

#[test]
fn explainer_stack_covers_all_22_mechanics_and_nests_safely_with_cycles() {
    assert_eq!(ALL_MECHANICS.len(), 22);
    for mechanic in ALL_MECHANICS {
        assert!(!mechanic.display_name().is_empty());
        assert!(!mechanic.explanation().is_empty());
        assert!(!mechanic.cr_ref().is_empty());
    }

    let oracle = concat!(
        "Flash, flying, trample, deathtouch, lifelink, hexproof, ward {2}, vigilance, haste, ",
        "first strike, double strike, menace, reach, indestructible, partner.\n",
        "Goad target creature. You become the monarch and take the initiative. ",
        "Commander tax applies instead of an ordinary replacement effect. ",
        "Intaglio gem bonus active in ante games."
    );
    let extracted = extract_mechanics_from_text(&[], &[], oracle, "Legendary Creature - Angel");
    let extracted_set: BTreeSet<MechanicKind> = extracted.iter().copied().collect();
    assert_eq!(extracted_set.len(), 22);

    // Bounded stack caps card count and depth strictly even when all 22 mechanics are present.
    let capped_stack = build_explainer_stack(&extracted);
    assert!(capped_stack.len() <= MAX_EXPLAINER_CARDS);
    assert!(capped_stack.iter().all(|c| c.depth < MAX_EXPLAINER_DEPTH));
    let unique_count: BTreeSet<MechanicKind> = capped_stack.iter().map(|c| c.mechanic).collect();
    assert_eq!(unique_count.len(), capped_stack.len());

    // Recursive nesting expands DoubleStrike -> FirstStrike and Flying -> Reach without cycling forever.
    let nested = build_explainer_stack_bounded(&[MechanicKind::DoubleStrike], 3, 8);
    assert_eq!(nested.len(), 2);
    assert_eq!(nested[0].mechanic, MechanicKind::DoubleStrike);
    assert_eq!(nested[0].depth, 0);
    assert_eq!(nested[0].parent, None);
    assert_eq!(nested[1].mechanic, MechanicKind::FirstStrike);
    assert_eq!(nested[1].depth, 1);
    assert_eq!(nested[1].parent, Some(MechanicKind::DoubleStrike));

    let cyclic = build_explainer_stack_bounded(&[MechanicKind::Flying], 3, 8);
    assert_eq!(cyclic.len(), 2);
    assert_eq!(cyclic[0].mechanic, MechanicKind::Flying);
    assert_eq!(cyclic[1].mechanic, MechanicKind::Reach);
    assert_eq!(cyclic[1].depth, 1);
}

#[test]
fn card_render_spec_builds_complete_anatomy_and_roundtrips_serde() {
    let input = CardAnatomyInput {
        name: "Astral Lapidary".to_owned(),
        subtitle: Some("Master of Reverse Cut".to_owned()),
        mana_cost_text: "{1}{W/U}{U/P}".to_owned(),
        art_slot: ArtFrameSlot {
            asset_key: "art/cards/astral_lapidary".to_owned(),
            ..ArtFrameSlot::default()
        },
        supertypes: vec!["Legendary".to_owned()],
        card_types: vec!["Creature".to_owned()],
        subtypes: vec!["Human".to_owned(), "Artificer".to_owned()],
        color_indicator: vec![ManaPipColor::White, ManaPipColor::Blue],
        rarity_badge: RarityBadgeSpec {
            rarity: CardRarity::Mythic,
            set_code: "EFX".to_owned(),
            collector_number: "042".to_owned(),
            intaglio_tier: IntaglioGemTier::EssexCrystal,
            intaglio_bonus_summary: Some("+1 ward shield when dry".to_owned()),
        },
        oracle_text: "Double strike, ward {2}\n{T}: Goad target creature.".to_owned(),
        flavor_text: Some("Every facet remembers the storm.".to_owned()),
        stat_box: Some(StatBoxSpec::PowerToughness {
            power: 3,
            toughness: 4,
        }),
        surface_flags: CardSurfaceFlags {
            foil_finish: FoilFinish::EtchedFoil,
            wetness_bps: 3_500,
            rain_droplets: true,
            showcase_border: true,
            tapped: false,
        },
        explicit_mechanics: Vec::new(),
        rule_keywords: vec![KeywordAbility::Vigilance],
        oracle_params: OracleTextBoxParams::default(),
    };

    let spec = build_card_render_spec(&input);
    assert_eq!(spec.title_bar.mana_cost_strip.len(), 3);
    assert_eq!(
        spec.type_bar.formatted_line,
        "Legendary Creature - Human Artificer"
    );
    assert!(spec.flavor_divider.is_some());
    assert!(
        spec.explainer_stack
            .iter()
            .any(|c| c.mechanic == MechanicKind::IntaglioGemBonus)
    );
    assert!(
        spec.explainer_stack
            .iter()
            .any(|c| c.mechanic == MechanicKind::FirstStrike && c.depth == 1)
    );
    assert!(
        spec.explainer_stack
            .iter()
            .any(|c| c.mechanic == MechanicKind::Hexproof && c.depth == 1)
    );

    let json_1 = serde_json::to_string(&spec).expect("serialize CardRenderSpec");
    let decoded: CardRenderSpec =
        serde_json::from_str(&json_1).expect("deserialize CardRenderSpec");
    let json_2 = serde_json::to_string(&decoded).expect("reserialize CardRenderSpec");
    assert_eq!(json_1, json_2);
    assert_eq!(spec, decoded);

    // Bridge from ef_mtg_rules::CardDef.
    let def = CardDef {
        id: CardDefId::new("EFX-099"),
        name: "Starborn Warden".to_owned(),
        color_identity: ColorIdentity::from_color(Color::White),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((2, 3)),
    };
    let from_def = card_render_spec_from_def(&def, "{2}{W}", "Flying, partner", CardRarity::Rare);
    assert_eq!(from_def.title_bar.name, "Starborn Warden");
    assert_eq!(from_def.type_bar.formatted_line, "Legendary Creature");
    assert_eq!(
        from_def.stat_box,
        Some(StatBoxSpec::PowerToughness {
            power: 2,
            toughness: 3
        })
    );
    assert!(
        from_def
            .explainer_stack
            .iter()
            .any(|c| c.mechanic == MechanicKind::CommanderTax)
    );
}
