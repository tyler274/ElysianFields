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
        typeline: "Creature \u{2014} Construct".to_string(),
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
    let scope = scene.digest_fnv1a ^ model.art_seed.rotate_left(33);
    assert!(svg.contains(&format!("url(#c{scope:016x}-mist-grad)")));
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
    let scope = foil_scene.digest_fnv1a ^ foil.art_seed.rotate_left(33);
    assert!(foil_svg.contains(&format!("url(#c{scope:016x}-foil-grad)")));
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

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_clip_rect(svg: &str, clip_id: &str) -> Option<(f32, f32, f32, f32)> {
    let marker = format!("<clipPath id=\"{clip_id}\"><rect ");
    let start = svg.find(&marker)? + marker.len();
    let rest = &svg[start..];
    let end = rest.find("/>")?;
    let attrs = &rest[..end];
    let x: f32 = extract_attr(attrs, "x")?.parse().ok()?;
    let y: f32 = extract_attr(attrs, "y")?.parse().ok()?;
    let w: f32 = extract_attr(attrs, "width")?.parse().ok()?;
    let h: f32 = extract_attr(attrs, "height")?.parse().ok()?;
    Some((x, y, w, h))
}

fn card_scope(scene: &CardLayoutScene, model: &CardRenderModel) -> u64 {
    scene.digest_fnv1a ^ model.art_seed.rotate_left(33)
}

fn extract_text_body(svg: &str, scope: u64, id: &str) -> Option<String> {
    let marker = format!("<text id=\"c{scope:016x}-{id}\"");
    let start = svg.find(&marker)?;
    let rest = &svg[start..];
    let gt = rest.find('>')? + 1;
    let end = rest[gt..].find("</text>")?;
    Some(rest[gt..gt + end].to_string())
}

#[test]
fn long_title_clips_and_truncates_clear_of_mana_pips_on_full_and_hand() {
    for mana_cost in ["{2}", "{2}{R}{W}"] {
        let mut model = base_creature();
        model.title = "Himeko, Trailblaze Navigator".to_string();
        model.mana_cost = mana_cost.to_string();

        for lod in [CardRenderLod::FullInspect, CardRenderLod::HandCard] {
            let scene = compose_card_layout(&model, lod);
            let scope = card_scope(&scene, &model);
            let svg = render_card_svg(&model, lod);
            let clip_id = format!("clip-{scope:016x}-title_text");
            assert!(
                svg.contains(&format!("clip-path=\"url(#{clip_id})\"")),
                "missing clip-path ref for {lod:?} {mana_cost}"
            );

            let (cx, _cy, cw, _ch) =
                extract_clip_rect(&svg, &clip_id).expect("clipPath rect present");
            let clip_right = cx + cw;
            let w = scene.aspect_width as f32;

            let min_pip_x = scene
                .icons
                .iter()
                .filter(|i| i.kind == IconKind::ManaPip)
                .map(|i| (f32::from(i.rect.x) / f32::from(BPS_SCALE)) * w)
                .fold(f32::INFINITY, f32::min);
            assert!(
                clip_right < min_pip_x,
                "title clip_right ({clip_right:.1}) collides with mana pip ({min_pip_x:.1}) on {lod:?} {mana_cost}"
            );

            let body = extract_text_body(&svg, scope, "title_text").expect("title_text element");
            if mana_cost == "{2}{R}{W}" || lod == CardRenderLod::HandCard {
                assert!(
                    body.ends_with("..."),
                    "expected ellipsis truncation for {lod:?} {mana_cost}, got {body:?}"
                );
            }
        }
    }
}

#[test]
fn battlefield_permanent_tiles_clip_titles_inside_bar_and_clear_pt_shield() {
    let non_creatures = [
        "Astral Rail Sanctuary",
        "Geomarrow Lantern",
        "Silvermane Signet",
        "Clockie Pocketwatch",
    ];
    for name in non_creatures {
        let mut model = base_creature();
        model.title = name.to_string();
        model.power_toughness = None;
        model.mana_cost.clear();
        let scene = compose_card_layout(&model, CardRenderLod::BattlefieldPermanent);
        let scope = card_scope(&scene, &model);
        let svg = render_card_svg(&model, CardRenderLod::BattlefieldPermanent);
        let clip_id = format!("clip-{scope:016x}-title_text");
        let (cx, _cy, cw, _ch) = extract_clip_rect(&svg, &clip_id).expect("clipPath rect present");
        let w = scene.aspect_width as f32;
        let title_bar = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::TitleBar)
            .expect("title_bar");
        let bar_right =
            (f32::from(title_bar.rect.x) + f32::from(title_bar.rect.w)) / f32::from(BPS_SCALE) * w;
        assert!(
            cx + cw < bar_right,
            "tile clip right ({:.1}) exceeds title_bar right ({bar_right:.1}) for {name}",
            cx + cw
        );
        let body = extract_text_body(&svg, scope, "title_text").expect("title_text element");
        assert!(
            !body.is_empty(),
            "battlefield title should not be empty for {name}"
        );
    }

    // Creature with P/T shield and very long name must truncate and stay strictly left of shield.
    let mut creature = base_creature();
    creature.title = "Himeko, Trailblaze Navigator".to_string();
    let scene = compose_card_layout(&creature, CardRenderLod::BattlefieldPermanent);
    let scope = card_scope(&scene, &creature);
    let svg = render_card_svg(&creature, CardRenderLod::BattlefieldPermanent);
    let clip_id = format!("clip-{scope:016x}-title_text");
    let (cx, _cy, cw, _ch) = extract_clip_rect(&svg, &clip_id).expect("clipPath rect present");
    let w = scene.aspect_width as f32;
    let pt_shield = scene
        .layers
        .iter()
        .find(|l| l.role == LayerRole::PtShield)
        .expect("pt_shield");
    let shield_left = (f32::from(pt_shield.rect.x) / f32::from(BPS_SCALE)) * w;
    assert!(
        cx + cw < shield_left,
        "creature title clip right ({:.1}) overlaps pt_shield ({shield_left:.1})",
        cx + cw
    );
    let body = extract_text_body(&svg, scope, "title_text").expect("title_text element");
    assert!(
        body.ends_with("..."),
        "expected ellipsis on long creature battlefield title, got {body:?}"
    );
}

#[test]
fn inline_clip_path_ids_are_distinct_across_different_cards() {
    let mut a = base_creature();
    a.mana_cost = "{2}".to_string();
    let mut b = base_creature();
    b.mana_cost = "{2}{W}{U}{B}".to_string();

    let sa = compose_card_layout(&a, CardRenderLod::HandCard);
    let sb = compose_card_layout(&b, CardRenderLod::HandCard);
    let id_a = format!("clip-{:016x}-title_text", sa.digest_fnv1a);
    let id_b = format!("clip-{:016x}-title_text", sb.digest_fnv1a);
    assert_ne!(id_a, id_b);
}

#[test]
fn embedded_procedural_art_renders_distinct_scenes_with_zero_defs_collisions() {
    use std::collections::HashSet;

    fn collect_defs_ids(svg: &str) -> Vec<String> {
        let mut ids = Vec::new();
        let mut rest = svg;
        while let Some(d_start) = rest.find("<defs>") {
            let after_open = &rest[d_start + 6..];
            let Some(d_end) = after_open.find("</defs>") else {
                break;
            };
            let defs_block = &after_open[..d_end];
            let mut cursor = defs_block;
            while let Some(pos) = cursor.find("id=\"") {
                let after = &cursor[pos + 4..];
                let end = after.find('"').expect("closing quote");
                ids.push(after[..end].to_string());
                cursor = &after[end + 1..];
            }
            rest = &after_open[d_end + 7..];
        }
        ids
    }

    fn collect_url_refs(svg: &str) -> HashSet<String> {
        let mut refs = HashSet::new();
        let mut rest = svg;
        while let Some(pos) = rest.find("url(#") {
            let after = &rest[pos + 5..];
            let end = after.find(')').expect("closing paren");
            refs.insert(after[..end].to_string());
            rest = &after[end + 1..];
        }
        refs
    }

    let make_card = |title: &str,
                     typeline: &str,
                     colors: Vec<ManaColor>,
                     frame: CardFrameStyle,
                     path: Option<HsrPathAccent>| {
        let mut c = base_creature();
        c.title = title.to_string();
        c.typeline = typeline.to_string();
        c.color_identity = colors;
        c.frame_style = frame;
        c.hsr_path_accent = path;
        c.power_toughness = if typeline.contains("Creature") {
            Some(PowerToughnessState::base(3, 4))
        } else {
            None
        };
        c
    };

    let samples = [
        make_card(
            "Plains",
            "Basic Land \u{2014} Plains",
            vec![ManaColor::White],
            CardFrameStyle::LandPinline,
            None,
        ),
        make_card(
            "Island",
            "Basic Land \u{2014} Island",
            vec![ManaColor::Blue],
            CardFrameStyle::LandPinline,
            None,
        ),
        make_card(
            "Swamp",
            "Basic Land \u{2014} Swamp",
            vec![ManaColor::Black],
            CardFrameStyle::LandPinline,
            None,
        ),
        make_card(
            "Sol Ring",
            "Artifact",
            vec![],
            CardFrameStyle::ArtifactSilver,
            None,
        ),
        make_card(
            "Himeko, Trailblaze Navigator",
            "Legendary Creature \u{2014} Artificer",
            vec![ManaColor::Red, ManaColor::White],
            CardFrameStyle::MulticolorGold,
            Some(HsrPathAccent::Erudition),
        ),
    ];

    let mut global_scoped_ids = HashSet::new();
    let mut art_digests = HashSet::new();

    for card in &samples {
        let svg = render_card_svg(card, CardRenderLod::FullInspect);
        assert!(
            svg.contains("viewBox=\"0 0 320 200\" preserveAspectRatio=\"xMidYMid slice\""),
            "missing embedded procedural art viewport for {}",
            card.title
        );
        assert!(
            svg.contains("data-subject=\"") && svg.contains("data-backdrop=\""),
            "missing procedural art metadata for {}",
            card.title
        );
        assert!(
            svg.contains("clip-path=\"url(#art-clip-"),
            "missing rounded art-window clipPath for {}",
            card.title
        );
        assert_eq!(
            svg.matches("<title>").count(),
            1,
            "nested procedural art <title> should be stripped for {}",
            card.title
        );

        let art_digest = extract_attr(&svg, "data-subject").unwrap_or_default();
        assert!(!art_digest.is_empty());
        let nested_pos = svg.find("viewBox=\"0 0 320 200\"").expect("nested art svg");
        let nested_tag = &svg[nested_pos..nested_pos + svg[nested_pos..].find('>').expect("close")];
        let digest_val = extract_attr(nested_tag, "data-digest").expect("art digest");
        art_digests.insert(digest_val.to_string());

        let defs_ids = collect_defs_ids(&svg);
        let defs_set: HashSet<String> = defs_ids.iter().cloned().collect();
        assert_eq!(
            defs_ids.len(),
            defs_set.len(),
            "duplicate <defs> ID inside single SVG for {}",
            card.title
        );
        for url_ref in collect_url_refs(&svg) {
            assert!(
                defs_set.contains(&url_ref),
                "unresolved url(#{url_ref}) in SVG for {}",
                card.title
            );
        }

        // Verify procedural art defs IDs (`pa...`) and clip IDs (`art-clip-...`) never collide across cards.
        for id in defs_ids {
            if id.starts_with("pa") || id.starts_with("art-clip-") {
                assert!(
                    global_scoped_ids.insert(id.clone()),
                    "cross-card <defs> ID collision detected: {id} on {}",
                    card.title
                );
            }
        }
    }

    assert_eq!(
        art_digests.len(),
        samples.len(),
        "expected every sample card to render distinct procedural artwork"
    );

    // Same card at different art_seed must also produce distinct procedural art <defs> IDs.
    let mut seed_a = samples[0].clone();
    seed_a.art_seed = 1;
    let mut seed_b = samples[0].clone();
    seed_b.art_seed = 99;
    let ids_a: HashSet<String> =
        collect_defs_ids(&render_card_svg(&seed_a, CardRenderLod::HandCard))
            .into_iter()
            .filter(|id| id.starts_with("pa"))
            .collect();
    let ids_b: HashSet<String> =
        collect_defs_ids(&render_card_svg(&seed_b, CardRenderLod::HandCard))
            .into_iter()
            .filter(|id| id.starts_with("pa"))
            .collect();
    assert!(
        ids_a.is_disjoint(&ids_b),
        "art_seed should scope procedural art IDs"
    );
}

#[test]
fn all_eight_hsr_path_crests_render_distinct_geometric_svg_emblems() {
    use std::collections::HashSet;

    assert_eq!(HsrPathAccent::ALL.len(), 8);
    let mut crest_snippets = HashSet::new();
    for path in HsrPathAccent::ALL {
        let mut model = base_creature();
        model.hsr_path_accent = Some(path);
        let svg = render_card_svg(&model, CardRenderLod::FullInspect);
        let marker = format!("data-path=\"{}\"", path.sigil());
        let start = svg
            .find(&marker)
            .unwrap_or_else(|| panic!("missing PathCrest SVG group for {path:?}"));
        let end = start
            + svg[start..]
                .find("</g>")
                .unwrap_or_else(|| panic!("unclosed PathCrest SVG group for {path:?}"));
        let group = &svg[start..end];
        assert!(
            group.contains(&path.accent_color().to_hex_rgb()),
            "PathCrest for {path:?} missing signature palette color"
        );
        assert!(
            crest_snippets.insert(group.to_string()),
            "duplicate PathCrest SVG geometry for {path:?}"
        );
    }
    assert_eq!(crest_snippets.len(), 8);
}

#[test]
fn dfc_front_and_back_emit_pure_ascii_tag_pills_and_sun_moon_badges() {
    let mut front = base_creature();
    front.frame_style = CardFrameStyle::DoubleFaced {
        front_face: "Dawn Warden".to_string(),
        is_back: false,
    };
    let mut back = front.clone();
    back.frame_style = CardFrameStyle::DoubleFaced {
        front_face: "Dawn Warden".to_string(),
        is_back: true,
    };

    for (card, expected_tag) in [(&front, "[F]"), (&back, "[B]")] {
        assert_eq!(card.frame_style.badge_tag(), Some(expected_tag));
        let snap = card.tooltip_snapshot();
        assert!(snap.is_pure_ascii());
        assert!(
            snap.status_badges_ascii.contains(&expected_tag.to_string()),
            "tooltip missing DFC tag {expected_tag}"
        );

        for lod in [
            CardRenderLod::FullInspect,
            CardRenderLod::HandCard,
            CardRenderLod::BattlefieldPermanent,
        ] {
            let scene = compose_card_layout(card, lod);
            assert!(scene.all_rects_in_bounds(), "DFC out of bounds on {lod:?}");
            assert!(scene.primary_slot_overlaps().is_empty());
            assert!(scene.layers.iter().any(|l| l.role == LayerRole::DfcTag));
            assert!(
                scene
                    .icons
                    .iter()
                    .any(|i| i.kind == IconKind::DfcFaceBadge && i.label == expected_tag),
                "missing DfcFaceBadge {expected_tag} on {lod:?}"
            );
            let svg = render_card_svg(card, lod);
            assert!(
                svg.contains(&format!("data-dfc-badge=\"{expected_tag}\"")),
                "missing SVG DFC badge attribute on {lod:?}"
            );
        }
    }
}

#[test]
fn artifact_planeswalker_and_saga_layouts_are_clean_and_pure_ascii_safe() {
    let mut artifact = base_creature();
    artifact.title = "Brass Astrolabe".to_string();
    artifact.typeline = "Artifact".to_string();
    artifact.frame_style = CardFrameStyle::ArtifactSilver;
    artifact.power_toughness = None;

    let mut pw = base_creature();
    pw.title = "Welt, Astral Anchor".to_string();
    pw.typeline = "Legendary Planeswalker \u{2014} Welt".to_string();
    pw.frame_style = CardFrameStyle::PlaneswalkerTall;
    pw.power_toughness = None;
    pw.planeswalker = Some(PlaneswalkerState {
        loyalty: 5,
        abilities: vec![LoyaltyAbilityRow {
            cost: 1,
            text: "Scry 2.".to_string(),
        }],
    });

    let mut saga = base_creature();
    saga.title = "Astral Chronicle".to_string();
    saga.typeline = "Enchantment \u{2014} Saga".to_string();
    saga.frame_style = CardFrameStyle::SagaVertical;
    saga.power_toughness = None;
    saga.saga_chapters = vec![SagaChapterRow {
        numeral: "I".to_string(),
        text: "Draw a card.".to_string(),
        active: true,
    }];

    for card in [&artifact, &pw, &saga] {
        let scene = compose_card_layout(card, CardRenderLod::FullInspect);
        assert!(scene.all_rects_in_bounds());
        assert!(scene.primary_slot_overlaps().is_empty());
        assert!(card.tooltip_snapshot().is_pure_ascii());
        let svg = render_card_svg(card, CardRenderLod::FullInspect);
        assert_basic_svg_structure(&svg);
    }
}
