use ef_card_renderer_core::{
    BPS_SCALE, CardFrameStyle, CardLayoutScene, CardRarity, CardRenderLod, CardRenderModel,
    CardRendererShowcase, CounterBadge, CounterKind, DecklistLegality, HsrPathAccent, IconKind,
    LayerRole, LoyaltyAbilityRow, ManaColor, ManaPip, PlaneswalkerState, PlayableAura,
    PowerToughnessState, RectBps, Rgba8, SagaChapterRow, StatTint, TextRole, compose_card_layout,
    escape_xml, parse_mana_cost, render_card_svg, resolve_palette, showcase_card_renderer_core,
};

fn base_creature() -> CardRenderModel {
    CardRenderModel {
        title: "Starchaser Sentinel".to_string(),
        mana_cost: "{2}{W}{U}".to_string(),
        color_identity: vec![ManaColor::White, ManaColor::Blue],
        frame_style: CardFrameStyle::MulticolorGold,
        hsr_path_accent: Some(HsrPathAccent::Hunt),
        typeline: "Creature — Construct".to_string(),
        rarity: CardRarity::Rare,
        set_code: "EFX".to_string(),
        collector_number: "042/250".to_string(),
        oracle_text: "Flying, Vigilance. Whenever Starchaser Sentinel attacks, scry 1.".to_string(),
        flavor_text: Some("It charts paths between fallen stars.".to_string()),
        power_toughness: Some(PowerToughnessState::base(3, 4)),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec!["Flying".to_string(), "Vigilance".to_string()],
        counters: Vec::new(),
        tapped: false,
        summoning_sick: false,
        playable_aura: PlayableAura::None,
        foil_sheen: false,
        token_cluster_count: 1,
        attachment_stack_count: 0,
        art_seed: 7,
        target_tag: Some("Spell".to_string()),
        seat_color: Some(Rgba8::rgb(82, 178, 248)),
        copy_count: 4,
        legality: DecklistLegality::Legal,
    }
}

fn assert_basic_svg_structure(svg: &str) {
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(svg.contains("<title>"));
    assert!(svg.contains("</title>"));
    assert!(svg.contains("<defs>"));
    assert!(svg.contains("</defs>"));
}

#[test]
fn all_five_lods_have_zero_primary_overlaps_and_stay_in_bounds() {
    let model = base_creature();
    for lod in CardRenderLod::ALL {
        let scene = compose_card_layout(&model, lod);
        assert_eq!(scene.lod, lod);
        assert!(
            scene.all_rects_in_bounds(),
            "rect out of 0..={BPS_SCALE} for LOD {lod:?}"
        );
        let overlaps = scene.primary_slot_overlaps();
        assert!(
            overlaps.is_empty(),
            "primary slot overlap detected for LOD {lod:?}: {overlaps:?}"
        );
    }
}

#[test]
fn all_five_lods_render_valid_svg() {
    let model = base_creature();
    for lod in CardRenderLod::ALL {
        let svg = render_card_svg(&model, lod);
        assert_basic_svg_structure(&svg);
        assert!(svg.contains(&format!("data-lod=\"{}\"", lod.key())));
    }
}

#[test]
fn full_inspect_includes_all_required_sections() {
    let model = base_creature();
    let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
    for role in [
        LayerRole::TitleBar,
        LayerRole::ArtWindow,
        LayerRole::TypelineBar,
        LayerRole::OracleBox,
        LayerRole::FlavorDivider,
        LayerRole::FooterBar,
        LayerRole::PtShield,
    ] {
        assert!(
            scene.layers.iter().any(|l| l.role == role),
            "missing FullInspect layer {role:?}"
        );
    }
    assert!(
        scene
            .icons
            .iter()
            .any(|i| i.kind == IconKind::RaritySet && i.label == "R")
    );
    assert!(
        scene
            .icons
            .iter()
            .any(|i| i.kind == IconKind::PathCrest && i.label == "H")
    );
}

#[test]
fn hand_card_shows_keyword_badges_and_playable_aura() {
    let mut model = base_creature();
    model.playable_aura = PlayableAura::CastInstant;
    let scene = compose_card_layout(&model, CardRenderLod::HandCard);
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::PlayableAura)
    );
    assert_eq!(
        scene
            .layers
            .iter()
            .filter(|l| l.role == LayerRole::KeywordBadge)
            .count(),
        2
    );
    let svg = render_card_svg(&model, CardRenderLod::HandCard);
    assert!(svg.contains("data-aura=\"cast_instant\""));
}

#[test]
fn battlefield_permanent_tapped_rotates_90_deg_only_on_battlefield() {
    let mut model = base_creature();
    model.tapped = true;

    let bf_scene = compose_card_layout(&model, CardRenderLod::BattlefieldPermanent);
    assert_eq!(bf_scene.rotation_deg, 90);
    assert!(
        bf_scene
            .icons
            .iter()
            .any(|i| i.kind == IconKind::TappedIndicator)
    );
    let bf_svg = render_card_svg(&model, CardRenderLod::BattlefieldPermanent);
    assert!(bf_svg.contains("transform=\"rotate(90"));
    assert!(bf_svg.contains("data-tapped=\"true\""));

    for lod in [
        CardRenderLod::FullInspect,
        CardRenderLod::HandCard,
        CardRenderLod::StackItem,
        CardRenderLod::DecklistStrip,
    ] {
        let scene = compose_card_layout(&model, lod);
        assert_eq!(scene.rotation_deg, 0);
    }
}

#[test]
fn battlefield_summoning_sickness_mist_renders() {
    let mut model = base_creature();
    model.summoning_sick = true;
    let scene = compose_card_layout(&model, CardRenderLod::BattlefieldPermanent);
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::SummoningSickMist)
    );
    let svg = render_card_svg(&model, CardRenderLod::BattlefieldPermanent);
    assert!(svg.contains("url(#mist-grad)"));
}

#[test]
fn battlefield_counters_token_monolith_and_attachments_render() {
    let mut model = base_creature();
    model.token_cluster_count = 4;
    model.attachment_stack_count = 2;
    model.counters = vec![
        CounterBadge {
            kind: CounterKind::PlusOnePlusOne,
            count: 3,
        },
        CounterBadge {
            kind: CounterKind::Loyalty,
            count: 5,
        },
        CounterBadge {
            kind: CounterKind::Shield,
            count: 1,
        },
        CounterBadge {
            kind: CounterKind::Stun,
            count: 2,
        },
        CounterBadge {
            kind: CounterKind::Poison,
            count: 1,
        },
    ];

    let scene = compose_card_layout(&model, CardRenderLod::BattlefieldPermanent);
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::TokenShadow)
    );
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::TokenMonolithBadge)
    );
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::TokenCount && t.text == "x4")
    );
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::AttachmentBadge)
    );
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::AttachmentCount && t.text == "+2")
    );
    assert_eq!(
        scene
            .layers
            .iter()
            .filter(|l| l.role == LayerRole::CounterPill)
            .count(),
        4
    );
    assert!(scene.all_rects_in_bounds());
}

#[test]
fn stack_item_renders_seat_border_thumbnail_and_target_tag() {
    let mut model = base_creature();
    model.seat_color = Some(Rgba8::rgb(255, 110, 64));
    model.target_tag = Some("Commander".to_string());
    let scene = compose_card_layout(&model, CardRenderLod::StackItem);
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::SeatStripe && l.fill == Rgba8::rgb(255, 110, 64))
    );
    assert!(scene.layers.iter().any(|l| l.role == LayerRole::ArtWindow));
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::TargetTag && t.text == "Commander")
    );
}

#[test]
fn decklist_strip_renders_copy_count_art_pips_and_legality_dot() {
    let mut model = base_creature();
    model.copy_count = 3;
    model.legality = DecklistLegality::Restricted;
    let scene = compose_card_layout(&model, CardRenderLod::DecklistStrip);
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::CopyCount && t.text == "3")
    );
    assert!(scene.layers.iter().any(|l| l.role == LayerRole::ArtWindow));
    assert!(scene.icons.iter().any(|i| i.kind == IconKind::ManaPip));
    assert!(
        scene
            .icons
            .iter()
            .any(|i| i.kind == IconKind::LegalityDot && i.label == "restricted")
    );
}

#[test]
fn all_frame_styles_compose_and_render_cleanly() {
    let styles = [
        CardFrameStyle::MonoW,
        CardFrameStyle::MonoU,
        CardFrameStyle::MonoB,
        CardFrameStyle::MonoR,
        CardFrameStyle::MonoG,
        CardFrameStyle::MulticolorGold,
        CardFrameStyle::HybridSplit(ManaColor::Red, ManaColor::Green),
        CardFrameStyle::ArtifactSilver,
        CardFrameStyle::LandPinline,
        CardFrameStyle::ColorlessTranslucent,
        CardFrameStyle::PlaneswalkerTall,
        CardFrameStyle::SagaVertical,
        CardFrameStyle::DoubleFaced {
            front_face: "Dawn Warden".to_string(),
            is_back: false,
        },
        CardFrameStyle::DoubleFaced {
            front_face: "Dawn Warden".to_string(),
            is_back: true,
        },
    ];

    for style in styles {
        let mut model = base_creature();
        model.frame_style = style.clone();
        let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
        assert!(
            scene.all_rects_in_bounds(),
            "frame {:?} out of bounds",
            style
        );
        assert!(
            scene.primary_slot_overlaps().is_empty(),
            "frame {:?} had overlaps",
            style
        );
        let svg = render_card_svg(&model, CardRenderLod::FullInspect);
        assert_basic_svg_structure(&svg);
        assert!(svg.contains(&format!("data-frame=\"{}\"", style.key())));
    }
}

#[test]
fn hybrid_split_svg_uses_sharp_horizontal_gradient_stops() {
    let mut model = base_creature();
    model.frame_style = CardFrameStyle::HybridSplit(ManaColor::Blue, ManaColor::Red);
    let svg = render_card_svg(&model, CardRenderLod::FullInspect);
    assert!(svg.contains("stop offset=\"49%\""));
    assert!(svg.contains("stop offset=\"51%\""));
}

#[test]
fn planeswalker_tall_frame_renders_loyalty_rows_and_shield() {
    let mut model = base_creature();
    model.frame_style = CardFrameStyle::PlaneswalkerTall;
    model.power_toughness = None;
    model.flavor_text = None;
    model.planeswalker = Some(PlaneswalkerState {
        loyalty: 4,
        abilities: vec![
            LoyaltyAbilityRow {
                cost: 1,
                text: "Draw a card.".to_string(),
            },
            LoyaltyAbilityRow {
                cost: 0,
                text: "Create a 1/1 Spirit token.".to_string(),
            },
            LoyaltyAbilityRow {
                cost: -6,
                text: "Gain an emblem with indestructible.".to_string(),
            },
        ],
    });
    let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
    assert_eq!(
        scene
            .layers
            .iter()
            .filter(|l| l.role == LayerRole::LoyaltyRow)
            .count(),
        3
    );
    assert!(
        scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::LoyaltyShield)
    );
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::LoyaltyValue && t.text == "4")
    );
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::LoyaltyCost && t.text == "+1")
    );
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::LoyaltyCost && t.text == "-6")
    );
}

#[test]
fn saga_vertical_frame_renders_track_and_active_chapter() {
    let mut model = base_creature();
    model.frame_style = CardFrameStyle::SagaVertical;
    model.power_toughness = None;
    model.saga_chapters = vec![
        SagaChapterRow {
            numeral: "I".to_string(),
            text: "Create a Treasure token.".to_string(),
            active: false,
        },
        SagaChapterRow {
            numeral: "II".to_string(),
            text: "Draw two cards.".to_string(),
            active: true,
        },
        SagaChapterRow {
            numeral: "III".to_string(),
            text: "Deal 3 damage to any target.".to_string(),
            active: false,
        },
    ];
    let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
    assert!(scene.layers.iter().any(|l| l.role == LayerRole::SagaTrack));
    assert_eq!(
        scene
            .layers
            .iter()
            .filter(|l| l.role == LayerRole::SagaRow)
            .count(),
        3
    );
    assert!(scene.primary_slot_overlaps().is_empty());
    assert!(scene.all_rects_in_bounds());
}

#[test]
fn double_faced_back_renders_dfc_indicator_and_darker_palette() {
    let mut front = base_creature();
    front.frame_style = CardFrameStyle::DoubleFaced {
        front_face: "Starlight Herald".to_string(),
        is_back: false,
    };
    let mut back = front.clone();
    back.frame_style = CardFrameStyle::DoubleFaced {
        front_face: "Starlight Herald".to_string(),
        is_back: true,
    };
    let p_front = resolve_palette(&front);
    let p_back = resolve_palette(&back);
    assert_ne!(p_front.outer_border, p_back.outer_border);
    assert_ne!(p_front.frame_start, p_back.frame_start);

    let scene = compose_card_layout(&back, CardRenderLod::FullInspect);
    assert!(
        scene
            .texts
            .iter()
            .any(|t| t.role == TextRole::DfcIndicator && t.text.contains("Starlight Herald"))
    );
}

#[test]
fn power_toughness_tint_states_cover_base_buffed_debuffed_damaged_lethal() {
    let base = PowerToughnessState::base(2, 2);
    assert_eq!(base.power_tint(), StatTint::Base);
    assert_eq!(base.toughness_tint(), StatTint::Base);
    assert_eq!(base.label(), "2/2");

    let buffed = PowerToughnessState {
        base_power: 2,
        base_toughness: 2,
        current_power: 4,
        current_toughness: 5,
        damage_marked: 0,
    };
    assert_eq!(buffed.power_tint(), StatTint::Buffed);
    assert_eq!(buffed.toughness_tint(), StatTint::Buffed);

    let debuffed = PowerToughnessState {
        base_power: 4,
        base_toughness: 4,
        current_power: 2,
        current_toughness: 3,
        damage_marked: 0,
    };
    assert_eq!(debuffed.power_tint(), StatTint::Debuffed);
    assert_eq!(debuffed.toughness_tint(), StatTint::Debuffed);

    let damaged = PowerToughnessState {
        base_power: 3,
        base_toughness: 5,
        current_power: 3,
        current_toughness: 5,
        damage_marked: 2,
    };
    assert_eq!(damaged.toughness_tint(), StatTint::Damaged);
    assert_eq!(damaged.label(), "3/3");

    let lethal = PowerToughnessState {
        damage_marked: 5,
        ..damaged
    };
    assert_eq!(lethal.toughness_tint(), StatTint::Lethal);
    assert_eq!(lethal.label(), "3/0");
}

#[test]
fn svg_escapes_all_five_xml_special_characters() {
    let mut model = base_creature();
    model.title = "Blade <of> \"Dawn\" & 'Dusk'".to_string();
    model.typeline = "Artifact & Equipment <Rare>".to_string();
    model.oracle_text = "If power > 3 & toughness < 5, say \"hi\" & 'bye'.".to_string();
    model.flavor_text = Some("<\"A & B\"'s oath>".to_string());
    model.target_tag = Some("<Player & #1>".to_string());

    let svg = render_card_svg(&model, CardRenderLod::FullInspect);
    assert!(svg.contains("Blade &lt;of&gt; &quot;Dawn&quot; &amp; &apos;Dusk&apos;"));
    assert!(svg.contains("Artifact &amp; Equipment &lt;Rare&gt;"));
    assert!(svg.contains("&gt; 3 &amp; toughness &lt; 5"));
    assert!(!svg.contains("<of>"));
    assert!(!svg.contains("\"Dawn\""));

    let stack_svg = render_card_svg(&model, CardRenderLod::StackItem);
    assert!(stack_svg.contains("&lt;Player &amp; #1&gt;"));
}

#[test]
fn escape_xml_handles_empty_and_mixed_strings() {
    assert_eq!(escape_xml(""), "");
    assert_eq!(escape_xml("<&>\"'"), "&lt;&amp;&gt;&quot;&apos;");
}

#[test]
fn mana_cost_parser_handles_hybrid_phyrexian_variable_snow_and_unbraced() {
    assert!(parse_mana_cost("").is_empty());
    assert_eq!(
        parse_mana_cost("{2}{W}{U}"),
        vec![
            ManaPip::Generic(2),
            ManaPip::Colored(ManaColor::White),
            ManaPip::Colored(ManaColor::Blue),
        ]
    );
    assert_eq!(
        parse_mana_cost("{X}{R/G}{B/P}{S}{C}"),
        vec![
            ManaPip::Variable("X".to_string()),
            ManaPip::Hybrid(ManaColor::Red, ManaColor::Green),
            ManaPip::Phyrexian(ManaColor::Black),
            ManaPip::Snow,
            ManaPip::Colored(ManaColor::Colorless),
        ]
    );
    assert_eq!(
        parse_mana_cost("12WG"),
        vec![
            ManaPip::Generic(12),
            ManaPip::Colored(ManaColor::White),
            ManaPip::Colored(ManaColor::Green),
        ]
    );
}

#[test]
fn foil_sheen_toggle_controls_foil_layer_and_gradient() {
    let mut plain = base_creature();
    plain.foil_sheen = false;
    let plain_scene = compose_card_layout(&plain, CardRenderLod::FullInspect);
    assert!(
        !plain_scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::FoilSheen)
    );

    let mut foil = plain;
    foil.foil_sheen = true;
    let foil_scene = compose_card_layout(&foil, CardRenderLod::FullInspect);
    assert!(
        foil_scene
            .layers
            .iter()
            .any(|l| l.role == LayerRole::FoilSheen)
    );
    let foil_svg = render_card_svg(&foil, CardRenderLod::FullInspect);
    assert!(foil_svg.contains("url(#foil-grad)"));
}

#[test]
fn all_playable_aura_variants_have_distinct_glow_except_none() {
    assert!(PlayableAura::None.glow_color().is_none());
    let auras = [
        PlayableAura::PlayLand,
        PlayableAura::CastSorcery,
        PlayableAura::CastInstant,
        PlayableAura::ActivateAbility,
        PlayableAura::CommandZone,
    ];
    let mut colors = Vec::new();
    for aura in auras {
        let color = aura.glow_color().expect("active aura should have color");
        assert!(!colors.contains(&color), "duplicate aura glow for {aura:?}");
        colors.push(color);
    }
}

#[test]
fn all_hsr_path_accents_modify_palette() {
    let mut model = base_creature();
    model.hsr_path_accent = None;
    let base_pal = resolve_palette(&model);
    assert!(base_pal.path_accent.is_none());

    for path in [
        HsrPathAccent::Destruction,
        HsrPathAccent::Hunt,
        HsrPathAccent::Erudition,
        HsrPathAccent::Harmony,
        HsrPathAccent::Nihility,
        HsrPathAccent::Preservation,
        HsrPathAccent::Abundance,
        HsrPathAccent::Remembrance,
    ] {
        model.hsr_path_accent = Some(path);
        let pal = resolve_palette(&model);
        assert_eq!(pal.path_accent, Some(path.accent_color()));
    }
}

#[test]
fn deterministic_fnv1a_digest_is_stable_and_sensitive() {
    let model = base_creature();
    let s1 = compose_card_layout(&model, CardRenderLod::FullInspect);
    let s2 = compose_card_layout(&model, CardRenderLod::FullInspect);
    assert_eq!(s1.digest_fnv1a, s2.digest_fnv1a);

    let mut modified = model;
    modified.title = "Starchaser Sentinel II".to_string();
    let s3 = compose_card_layout(&modified, CardRenderLod::FullInspect);
    assert_ne!(s1.digest_fnv1a, s3.digest_fnv1a);
}

#[test]
fn card_model_and_scene_json_round_trip() {
    let model = base_creature();
    let model_json = serde_json::to_string(&model).expect("serialize model");
    let model_back: CardRenderModel = serde_json::from_str(&model_json).expect("deserialize model");
    assert_eq!(model, model_back);

    let scene = compose_card_layout(&model, CardRenderLod::BattlefieldPermanent);
    let scene_json = serde_json::to_string(&scene).expect("serialize scene");
    let scene_back: CardLayoutScene = serde_json::from_str(&scene_json).expect("deserialize scene");
    assert_eq!(scene, scene_back);
}

#[test]
fn rect_bps_bounds_and_intersection_helpers() {
    let a = RectBps::new(0, 0, 5_000, 5_000);
    let b = RectBps::new(5_000, 0, 5_000, 5_000);
    let c = RectBps::new(4_999, 1_000, 1_000, 1_000);
    let bad = RectBps::new(9_000, 0, 2_000, 1_000);
    assert!(a.is_valid_within_bounds());
    assert!(!bad.is_valid_within_bounds());
    assert!(!a.intersects(b));
    assert!(a.intersects(c));
}

#[test]
fn showcase_helper_reports_all_five_lods_clean() {
    let showcase = showcase_card_renderer_core();
    assert_eq!(showcase.crate_name, "ef-card-renderer-core");
    assert_eq!(showcase.lod_count, 5);
    assert_eq!(showcase.entries.len(), 5);
    assert!(showcase.total_svg_bytes > 5_000);
    for entry in &showcase.entries {
        assert!(entry.zero_primary_overlaps);
        assert!(entry.all_in_bounds);
        assert!(entry.svg_bytes > 500);
        assert_ne!(entry.digest_fnv1a, 0);
    }

    let json = serde_json::to_string(&showcase).expect("serialize showcase");
    let back: CardRendererShowcase = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(showcase, back);
}
