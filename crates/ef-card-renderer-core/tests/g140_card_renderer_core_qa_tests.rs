//! Integration QA for `ef-card-renderer-core`: reusable card frame geometry bounds,
//! mana-pip layout and sizing, keyword badge extraction, foil/slot positioning,
//! and pure-ASCII rendering invariants across all five LODs.

#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    BPS_SCALE, CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, CounterBadge,
    CounterKind, DecklistLegality, HsrPathAccent, IconKind, LayerRole, ManaColor, ManaPip,
    PlayableAura, PowerToughnessState, Rgba8, canonical_card_frame_boxes, compose_card_layout,
    compute_frame_layout_report, is_pure_ascii, parse_mana_cost, render_card_svg_from_scene,
    resolve_palette, sanitize_scene_for_ascii, showcase_card_renderer_core,
    validate_frame_boxes_non_overlapping,
};

fn sample_foil_commander() -> CardRenderModel {
    CardRenderModel {
        title: "Astral Arbiter".to_owned(),
        mana_cost: "{2}{W}{U}{R}".to_owned(),
        color_identity: vec![ManaColor::White, ManaColor::Blue, ManaColor::Red],
        frame_style: CardFrameStyle::HybridSplit(ManaColor::White, ManaColor::Blue),
        hsr_path_accent: Some(HsrPathAccent::Preservation),
        typeline: "Legendary Creature - Construct".to_owned(),
        rarity: CardRarity::Mythic,
        set_code: "EFX".to_owned(),
        collector_number: "012/250".to_owned(),
        oracle_text: "Flying, vigilance, ward {2}. Whenever it enters, scry 2.".to_owned(),
        flavor_text: Some("Precision holds the line.".to_owned()),
        power_toughness: Some(PowerToughnessState {
            base_power: 4,
            base_toughness: 5,
            current_power: 4,
            current_toughness: 5,
            damage_marked: 0,
        }),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec![
            "Flying".to_owned(),
            "Vigilance".to_owned(),
            "Ward".to_owned(),
        ],
        counters: vec![CounterBadge {
            kind: CounterKind::Shield,
            count: 2,
        }],
        tapped: false,
        summoning_sick: false,
        playable_aura: PlayableAura::CastInstant,
        foil_sheen: true,
        token_cluster_count: 1,
        attachment_stack_count: 1,
        art_seed: 140,
        target_tag: Some("Commander".to_owned()),
        seat_color: Some(Rgba8::rgb(96, 186, 252)),
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

#[test]
fn card_frame_geometry_and_slots_stay_bounded_and_non_overlapping_across_all_lods() {
    let boxes = canonical_card_frame_boxes();
    validate_frame_boxes_non_overlapping(&boxes).expect("canonical boxes non-overlapping");

    let short_report = compute_frame_layout_report(boxes, "Flying.").expect("short oracle report");
    let long_oracle =
        "Whenever another creature enters under your control, scry 2 and draw a card. ".repeat(6);
    let long_report = compute_frame_layout_report(boxes, &long_oracle).expect("long oracle report");
    assert!(short_report.oracle_font_tenths_pt >= long_report.oracle_font_tenths_pt);

    let showcase = showcase_card_renderer_core();
    assert_eq!(showcase.lod_count, CardRenderLod::ALL.len());
    for entry in &showcase.entries {
        assert!(entry.all_in_bounds, "out-of-bounds rect on {:?}", entry.lod);
        assert!(
            entry.zero_primary_overlaps,
            "primary overlap on {:?}",
            entry.lod
        );
        assert!(entry.svg_bytes > 0);
        assert_ne!(entry.digest_fnv1a, 0);
    }

    let card = sample_foil_commander();
    let palette = resolve_palette(&card);
    assert_eq!(palette.outer_border.a, 255);

    for lod in CardRenderLod::ALL {
        let scene = compose_card_layout(&card, lod);
        assert!(scene.all_rects_in_bounds(), "bounds failed on {lod:?}");
        assert!(
            scene.primary_slot_overlaps().is_empty(),
            "primary overlaps on {lod:?}"
        );
        for layer in &scene.layers {
            assert!(layer.rect.is_valid_within_bounds());
            assert!(layer.rect.right() <= u32::from(BPS_SCALE));
            assert!(layer.rect.bottom() <= u32::from(BPS_SCALE));
        }
        // Determinism check: identical inputs produce identical digests.
        let repeat = compose_card_layout(&card, lod);
        assert_eq!(scene.digest_fnv1a, repeat.digest_fnv1a);
    }
}

#[test]
fn mana_pips_keyword_badges_and_foil_slot_lay_out_cleanly() {
    let parsed = parse_mana_cost("{2}{W}{U}{R}");
    assert_eq!(
        parsed,
        vec![
            ManaPip::Generic(2),
            ManaPip::Colored(ManaColor::White),
            ManaPip::Colored(ManaColor::Blue),
            ManaPip::Colored(ManaColor::Red),
        ]
    );
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ] {
        assert!(color.code().is_ascii());
        assert_eq!(color.pip_fill().a, 255);
        assert_eq!(color.pip_fg().a, 255);
    }

    let card = sample_foil_commander();
    let scene = compose_card_layout(&card, CardRenderLod::FullInspect);

    let mana_icons: Vec<_> = scene
        .icons
        .iter()
        .filter(|icon| icon.kind == IconKind::ManaPip)
        .collect();
    assert_eq!(mana_icons.len(), 4);
    for icon in &mana_icons {
        assert!(icon.rect.is_valid_within_bounds());
        assert!(icon.rect.w > 0 && icon.rect.h > 0);
    }
    for pair in mana_icons.windows(2) {
        assert!(
            pair[0].rect.x != pair[1].rect.x,
            "mana pips must occupy distinct horizontal slots"
        );
        assert!(
            !pair[0].rect.intersects(pair[1].rect),
            "mana pips must not overlap"
        );
    }

    let hand_scene = compose_card_layout(&card, CardRenderLod::HandCard);
    let kw_badges: Vec<_> = hand_scene
        .layers
        .iter()
        .filter(|layer| layer.role == LayerRole::KeywordBadge)
        .collect();
    assert!(!kw_badges.is_empty());
    assert!(kw_badges.len() <= card.keywords.len());
    for badge in &kw_badges {
        assert!(badge.rect.is_valid_within_bounds());
    }

    let foil_layers: Vec<_> = scene
        .layers
        .iter()
        .filter(|layer| layer.role == LayerRole::FoilSheen)
        .collect();
    assert_eq!(foil_layers.len(), 1);
    assert!(foil_layers[0].rect.is_valid_within_bounds());

    // Without foil sheen, zero FoilSheen layers are emitted.
    let mut non_foil = card.clone();
    non_foil.foil_sheen = false;
    let non_foil_scene = compose_card_layout(&non_foil, CardRenderLod::FullInspect);
    assert!(
        non_foil_scene
            .layers
            .iter()
            .all(|layer| layer.role != LayerRole::FoilSheen)
    );
}

#[test]
fn ascii_sanitization_and_svg_output_stay_pure_ascii_and_well_formed() {
    let mut card = sample_foil_commander();
    card.typeline = "Legendary Creature \u{2014} Construct".to_owned();
    card.flavor_text = Some("Order \u{201C}persists\u{201D} \u{2013} always.".to_owned());

    let raw_scene = compose_card_layout(&card, CardRenderLod::FullInspect);
    let ascii_scene = sanitize_scene_for_ascii(&raw_scene);
    for text_call in &ascii_scene.texts {
        assert!(
            is_pure_ascii(&text_call.text),
            "non-ASCII text leaked after sanitization: {:?}",
            text_call.text
        );
    }

    let svg = render_card_svg_from_scene(&card, &ascii_scene);
    assert!(svg.starts_with("<svg"));
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(is_pure_ascii(&svg));
    assert!(!svg.contains("<script"));
}
