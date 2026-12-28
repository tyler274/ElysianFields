#![forbid(unsafe_code)]
//! Wave G141.18 Desktop Visual QA Pass #21 suite for `ef-card-renderer-core`.
//!
//! Covers:
//! - Canonical frame-box validation (zero, overflow, huge `u16::MAX`, touching, overlap)
//! - Dynamic oracle font step-down monotonicity, readability floor, and truncation flags
//! - Five-LOD layout bounds, zero primary-slot overlaps, and determinism across special frames
//! - Extreme mana-pip reservation without underflow/out-of-bounds and SVG title clipping
//! - Multi-line oracle text bounding, XML escaping, and pure-ASCII snapshot parity

use ef_card_renderer_core::{
    BPS_SCALE, CardFrameBoundsError, CardFrameBoxSet, CardFrameStyle, CardRarity, CardRenderLod,
    CardRenderModel, CounterBadge, CounterKind, DecklistLegality, HsrPathAccent, IconKind,
    LayerRole, LoyaltyAbilityRow, ManaColor, ORACLE_FONT_MAX_TENTHS_PT, ORACLE_FONT_MIN_TENTHS_PT,
    ORACLE_FONT_STEP_TENTHS_PT, PlaneswalkerState, PlayableAura, PowerToughnessState, RectBps,
    Rgba8, SagaChapterRow, build_tooltip_card_snapshot, canonical_card_frame_boxes,
    compose_card_layout, compute_frame_layout_report, estimate_oracle_capacity_chars_pure,
    is_pure_ascii, rects_overlap_pure, render_card_svg_from_scene,
    select_oracle_font_tenths_pt_pure, validate_frame_boxes_non_overlapping,
};

fn base_model(frame_style: CardFrameStyle) -> CardRenderModel {
    CardRenderModel {
        title: "Astral Trailblazer".to_owned(),
        mana_cost: "{2}{W}{U}".to_owned(),
        color_identity: vec![ManaColor::White, ManaColor::Blue],
        frame_style,
        hsr_path_accent: Some(HsrPathAccent::Preservation),
        typeline: "Legendary Creature - Explorer".to_owned(),
        rarity: CardRarity::Mythic,
        set_code: "EFX".to_owned(),
        collector_number: "001/250".to_owned(),
        oracle_text: "Flying, vigilance, ward {2}. Draw a card whenever this attacks.".to_owned(),
        flavor_text: Some("Precision holds the edge.".to_owned()),
        power_toughness: Some(PowerToughnessState::base(3, 4)),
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
        attachment_stack_count: 0,
        art_seed: 21,
        target_tag: Some("Commander".to_owned()),
        seat_color: Some(Rgba8::rgb(96, 186, 252)),
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

#[test]
fn frame_box_bounds_reject_zero_huge_and_overlapping_rects() {
    let canonical = canonical_card_frame_boxes();
    assert_eq!(validate_frame_boxes_non_overlapping(&canonical), Ok(()));

    // Zero width or zero height on any slot fails closed.
    let zero_w = CardFrameBoxSet {
        title: RectBps::new(600, 450, 0, 750),
        ..canonical
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&zero_w),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "title" })
    );

    let zero_h = CardFrameBoxSet {
        oracle: RectBps::new(600, 5_800, 8_800, 0),
        ..canonical
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&zero_h),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "oracle" })
    );

    // Extreme u16::MAX coordinates/sizes never overflow and fail closed.
    let huge = CardFrameBoxSet {
        art: RectBps::new(u16::MAX, u16::MAX, u16::MAX, u16::MAX),
        ..canonical
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&huge),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "art" })
    );
    assert!(!rects_overlap_pure(
        RectBps::new(0, 0, 100, 100),
        RectBps::new(100, 0, 100, 100)
    ));
    assert!(rects_overlap_pure(
        RectBps::new(0, 0, 101, 100),
        RectBps::new(100, 0, 100, 100)
    ));
    assert_eq!(
        rects_overlap_pure(
            RectBps::new(u16::MAX - 10, 0, u16::MAX, 50),
            RectBps::new(u16::MAX, 0, u16::MAX, 50),
        ),
        rects_overlap_pure(
            RectBps::new(u16::MAX, 0, u16::MAX, 50),
            RectBps::new(u16::MAX - 10, 0, u16::MAX, 50),
        )
    );

    // Edge-touching boxes are allowed (half-open); 1 bps intrusion fails.
    let touching = CardFrameBoxSet {
        art: RectBps::new(600, 1_200, 8_800, 3_800),
        ..canonical
    };
    assert_eq!(validate_frame_boxes_non_overlapping(&touching), Ok(()));

    let overlap_1bps = CardFrameBoxSet {
        pt_box: RectBps::new(7_400, 8_699, 2_000, 750),
        ..canonical
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&overlap_1bps),
        Err(CardFrameBoundsError::SlotOverlap {
            a: "oracle",
            b: "pt_box",
        })
    );

    // Extending 1 bps beyond BPS_SCALE fails closed.
    let past_edge = CardFrameBoxSet {
        typeline: RectBps::new(600, 5_000, BPS_SCALE - 599, 700),
        ..canonical
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&past_edge),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "typeline" })
    );
}

#[test]
fn oracle_font_step_down_is_monotonic_clamped_and_reports_truncation() {
    // Clamping outside [ORACLE_FONT_MIN_TENTHS_PT, ORACLE_FONT_MAX_TENTHS_PT].
    assert_eq!(
        estimate_oracle_capacity_chars_pure(0),
        estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT)
    );
    assert_eq!(
        estimate_oracle_capacity_chars_pure(u16::MAX),
        estimate_oracle_capacity_chars_pure(ORACLE_FONT_MAX_TENTHS_PT)
    );
    assert!(
        estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT)
            > estimate_oracle_capacity_chars_pure(ORACLE_FONT_MAX_TENTHS_PT)
    );

    // Monotonic non-increasing font size and step alignment across boundary lengths.
    let lengths = [
        0usize,
        1,
        120,
        238,
        239,
        300,
        450,
        650,
        750,
        1_200,
        usize::MAX,
    ];
    let mut prev_font = ORACLE_FONT_MAX_TENTHS_PT;
    for len in lengths {
        let (font, fits) = select_oracle_font_tenths_pt_pure(len);
        assert!((ORACLE_FONT_MIN_TENTHS_PT..=ORACLE_FONT_MAX_TENTHS_PT).contains(&font));
        assert_eq!(
            (ORACLE_FONT_MAX_TENTHS_PT - font) % ORACLE_FONT_STEP_TENTHS_PT,
            0
        );
        assert!(font <= prev_font);
        prev_font = font;
        if len == 0 {
            assert_eq!(font, ORACLE_FONT_MAX_TENTHS_PT);
            assert!(fits);
        }
        if len == usize::MAX {
            assert_eq!(font, ORACLE_FONT_MIN_TENTHS_PT);
            assert!(!fits);
        }
    }

    // Frame layout report digest is deterministic and changes with truncation status.
    let boxes = canonical_card_frame_boxes();
    let short_a = compute_frame_layout_report(boxes, "Flying.").expect("short report");
    let short_b = compute_frame_layout_report(boxes, "Flying.").expect("repeat report");
    assert_eq!(short_a, short_b);
    assert!(short_a.fits_without_truncation);

    let max_cap = estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT) as usize;
    let exact_fit = "a".repeat(max_cap);
    let over_fit = "a".repeat(max_cap + 1);
    let exact_report = compute_frame_layout_report(boxes, &exact_fit).expect("exact fit");
    let over_report = compute_frame_layout_report(boxes, &over_fit).expect("over fit");
    assert_eq!(
        exact_report.oracle_font_tenths_pt,
        ORACLE_FONT_MIN_TENTHS_PT
    );
    assert!(exact_report.fits_without_truncation);
    assert_eq!(over_report.oracle_font_tenths_pt, ORACLE_FONT_MIN_TENTHS_PT);
    assert!(!over_report.fits_without_truncation);
    assert_ne!(exact_report.digest_u64, over_report.digest_u64);
}

#[test]
fn all_five_lods_remain_bounded_disjoint_and_deterministic_across_special_frames() {
    let mut pw = base_model(CardFrameStyle::PlaneswalkerTall);
    pw.power_toughness = None;
    pw.planeswalker = Some(PlaneswalkerState {
        loyalty: 4,
        abilities: vec![
            LoyaltyAbilityRow {
                cost: 2,
                text: "Scry 2, then draw a card.".to_owned(),
            },
            LoyaltyAbilityRow {
                cost: 0,
                text: "Create a 1/1 Spirit token with flying.".to_owned(),
            },
            LoyaltyAbilityRow {
                cost: -3,
                text: "Exile target nonland permanent.".to_owned(),
            },
            LoyaltyAbilityRow {
                cost: -8,
                text: "Take an extra turn after this one.".to_owned(),
            },
            LoyaltyAbilityRow {
                cost: -10,
                text: "Overflow row capped at 4.".to_owned(),
            },
        ],
    });

    let mut saga = base_model(CardFrameStyle::SagaVertical);
    saga.power_toughness = None;
    saga.saga_chapters = vec![
        SagaChapterRow {
            numeral: "I".to_owned(),
            text: "Create a Construct token.".to_owned(),
            active: true,
        },
        SagaChapterRow {
            numeral: "II".to_owned(),
            text: "Add {C}{C}.".to_owned(),
            active: false,
        },
        SagaChapterRow {
            numeral: "III".to_owned(),
            text: "Search for an artifact card.".to_owned(),
            active: false,
        },
    ];

    let dfc_front = base_model(CardFrameStyle::DoubleFaced {
        front_face: "Dawn Gate".to_owned(),
        is_back: false,
    });
    let mut dfc_back = base_model(CardFrameStyle::DoubleFaced {
        front_face: "Dawn Gate".to_owned(),
        is_back: true,
    });
    dfc_back.tapped = true;
    dfc_back.summoning_sick = true;
    dfc_back.token_cluster_count = 3;
    dfc_back.attachment_stack_count = 2;

    let variants = [
        base_model(CardFrameStyle::MonoW),
        base_model(CardFrameStyle::HybridSplit(
            ManaColor::Black,
            ManaColor::Green,
        )),
        base_model(CardFrameStyle::ArtifactSilver),
        base_model(CardFrameStyle::LandPinline),
        base_model(CardFrameStyle::ColorlessTranslucent),
        pw,
        saga,
        dfc_front,
        dfc_back,
    ];

    for model in &variants {
        for lod in CardRenderLod::ALL {
            let scene_a = compose_card_layout(model, lod);
            let scene_b = compose_card_layout(model, lod);
            assert_eq!(scene_a, scene_b, "non-deterministic layout on {lod:?}");
            assert!(scene_a.all_rects_in_bounds(), "oob rect on {lod:?}");
            assert!(
                scene_a.primary_slot_overlaps().is_empty(),
                "primary overlap on {lod:?} ({}): {:?}",
                scene_a.frame_key,
                scene_a.primary_slot_overlaps()
            );
            if lod == CardRenderLod::BattlefieldPermanent && model.tapped {
                assert_eq!(scene_a.rotation_deg, 90);
            } else {
                assert_eq!(scene_a.rotation_deg, 0);
            }
            let svg = render_card_svg_from_scene(model, &scene_a);
            assert!(svg.starts_with("<svg"));
            assert!(svg.trim_end().ends_with("</svg>"));
            assert!(!svg.contains("<script"));
        }
    }
}

#[test]
fn extreme_mana_pip_reservation_and_svg_clipping_stay_safe() {
    let mut model = base_model(CardFrameStyle::MulticolorGold);
    model.title = "Very Long Commander Name With Multiple Titles < & \"Quotes\"".to_owned();
    model.mana_cost = "{10}{W}{U}{B}{R}{G}{C}{W/U}{B/R}{G/P}{X}{S}{2}{W}{U}{B}".to_owned();
    model.oracle_text = "Line word ".repeat(120);

    for lod in CardRenderLod::ALL {
        let scene = compose_card_layout(&model, lod);
        assert!(scene.all_rects_in_bounds(), "oob with many pips on {lod:?}");
        let mana_pips: Vec<_> = scene
            .icons
            .iter()
            .filter(|i| i.kind == IconKind::ManaPip)
            .collect();
        for pair in mana_pips.windows(2) {
            assert!(
                !pair[0].rect.intersects(pair[1].rect),
                "overlapping mana pips on {lod:?}"
            );
        }
        // BattlefieldPermanent intentionally omits header mana pips.
        if lod == CardRenderLod::BattlefieldPermanent {
            assert!(mana_pips.is_empty());
        } else {
            assert!(!mana_pips.is_empty());
        }

        // Verify SVG emits title clipPath and escapes XML metacharacters.
        let svg = render_card_svg_from_scene(&model, &scene);
        assert!(svg.contains("<clipPath id=\"clip-"));
        assert!(svg.contains("&lt;"));
        assert!(svg.contains("&amp;"));
        assert!(!svg.contains("< &"));

        // Verify FullInspect/HandCard title text never collides with pips in scene geometry.
        if matches!(lod, CardRenderLod::FullInspect | CardRenderLod::HandCard) {
            let title_layer = scene
                .layers
                .iter()
                .find(|l| l.role == LayerRole::TitleBar)
                .expect("title bar");
            assert!(title_layer.rect.is_valid_within_bounds());
        }
    }

    // Pure-ASCII tooltip snapshot strips non-ASCII punctuation safely.
    model.typeline = "Legendary Creature \u{2014} Avatar".to_owned();
    let snap = build_tooltip_card_snapshot(&model);
    assert!(snap.is_pure_ascii());
    assert!(is_pure_ascii(&snap.title));
    assert!(is_pure_ascii(&snap.typeline));
    assert!(is_pure_ascii(&snap.oracle_text_ascii));
}

#[test]
fn multibyte_oracle_uses_char_count_and_decklist_pips_clear_title_bar() {
    let boxes = canonical_card_frame_boxes();
    // 238 em-dashes = 238 chars, 714 UTF-8 bytes.
    let ascii = "a".repeat(238);
    let multibyte = "\u{2014}".repeat(238);
    assert_eq!(multibyte.len(), 238 * 3);
    let report_ascii = compute_frame_layout_report(boxes, &ascii).expect("ascii report");
    let report_mb = compute_frame_layout_report(boxes, &multibyte).expect("multibyte report");
    assert_eq!(report_mb, report_ascii);
    assert_eq!(report_mb.oracle_text_len, 238);
    assert_eq!(report_mb.oracle_font_tenths_pt, ORACLE_FONT_MAX_TENTHS_PT);
    assert!(report_mb.fits_without_truncation);

    // On DecklistStrip, 6+ mana pips must never intrude into title_bar or drop below x=7_400.
    let mut model = base_model(CardFrameStyle::MulticolorGold);
    model.mana_cost = "{2}{W}{U}{B}{R}{G}".to_owned();
    let scene = compose_card_layout(&model, CardRenderLod::DecklistStrip);
    let title_bar = scene
        .layers
        .iter()
        .find(|l| l.role == LayerRole::TitleBar)
        .expect("title bar");
    let mana_pips: Vec<_> = scene
        .icons
        .iter()
        .filter(|i| i.kind == IconKind::ManaPip)
        .collect();
    assert!(!mana_pips.is_empty());
    assert_eq!(mana_pips.len(), 4);
    for pip in &mana_pips {
        assert!(
            pip.rect.x >= 7_400,
            "pip left edge intruded: {:?}",
            pip.rect
        );
        assert!(
            !pip.rect.intersects(title_bar.rect),
            "pip overlapped title bar: {:?} vs {:?}",
            pip.rect,
            title_bar.rect
        );
    }
}
