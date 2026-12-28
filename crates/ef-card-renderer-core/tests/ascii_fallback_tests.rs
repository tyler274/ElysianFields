#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, CounterBadge, CounterKind,
    DecklistLegality, HsrPathAccent, IconKind, LoyaltyAbilityRow, ManaColor, PlaneswalkerState,
    PlayableAura, PowerToughnessState, Rgba8, SagaChapterRow, TooltipCardSnapshot,
    build_tooltip_card_snapshot, compose_card_layout, format_loyalty_cost_ascii,
    format_mana_cost_ascii, format_oracle_text_ascii, format_saga_row_ascii, is_pure_ascii,
    sanitize_card_text_ascii, sanitize_scene_for_ascii,
};

fn unicode_heavy_creature() -> CardRenderModel {
    CardRenderModel {
        title: "Astral Trailblazer \u{2014} Paragon".to_string(),
        mana_cost: "{W}{U}{B}{R}{G}".to_string(),
        color_identity: vec![
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ],
        frame_style: CardFrameStyle::MulticolorGold,
        hsr_path_accent: Some(HsrPathAccent::Preservation),
        typeline: "Legendary Creature \u{2014} Explorer".to_string(),
        rarity: CardRarity::Mythic,
        set_code: "EFX".to_string(),
        collector_number: "001/250".to_string(),
        oracle_text: "Choose one \u{2014}\n\u{2022} Pay {W}{U}{B}{R}{G} and {T}: Gain 3 life.\n\u{2022} Creatures get \u{2212}2/\u{2212}2 until end of turn. (EF-HSR \u{00a7}3.1)".to_string(),
        flavor_text: Some("\u{201c}Rules are meant to be broken.\u{201d} \u{2014} Trailblazer".to_string()),
        power_toughness: Some(PowerToughnessState {
            base_power: 3,
            base_toughness: 4,
            current_power: 4,
            current_toughness: 5,
            damage_marked: 1,
        }),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec!["Vigilance".to_string(), "Ward {2}".to_string()],
        counters: vec![
            CounterBadge {
                kind: CounterKind::Shield,
                count: 1,
            },
            CounterBadge {
                kind: CounterKind::PlusOnePlusOne,
                count: 2,
            },
        ],
        tapped: true,
        summoning_sick: true,
        playable_aura: PlayableAura::CastInstant,
        foil_sheen: true,
        token_cluster_count: 2,
        attachment_stack_count: 1,
        art_seed: 42,
        target_tag: Some("Commander \u{2014} Seat 1".to_string()),
        seat_color: Some(Rgba8::rgb(96, 186, 252)),
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

#[test]
fn mana_cost_and_oracle_helpers_produce_bracketed_pure_ascii() {
    assert_eq!(format_mana_cost_ascii("{W}{U}{B}{R}{G}"), "[W][U][B][R][G]");
    assert_eq!(
        format_mana_cost_ascii("{2}{R/G}{B/P}{S}"),
        "[2][R/G][B/P][S]"
    );
    assert_eq!(format_loyalty_cost_ascii(2), "[+2]");
    assert_eq!(format_loyalty_cost_ascii(0), "[0]");
    assert_eq!(format_loyalty_cost_ascii(-6), "[-6]");

    let oracle = format_oracle_text_ascii(
        "I \u{2014} Pay {T} or {W}{U} \u{2022} \u{2212}1/\u{2212}1 (\u{00a7}2.1)",
    );
    assert!(is_pure_ascii(&oracle));
    assert_eq!(oracle, "I -- Pay [T] or [W][U] * -1/-1 (Sec. 2.1)");

    let saga = format_saga_row_ascii(&SagaChapterRow {
        numeral: "II".to_string(),
        text: "Add {G}{G} \u{2014} draw a card.".to_string(),
        active: true,
    });
    assert!(is_pure_ascii(&saga));
    assert_eq!(saga, "*II -- Add [G][G] -- draw a card.");

    let raw =
        sanitize_card_text_ascii("EFX #001 \u{00b7} M \u{00b7} WU \u{00d7} 2 \u{2014} \u{e600}");
    assert!(raw.is_ascii());
    assert!(raw.contains('|'));
    assert!(raw.contains(" x 2 -- ?"));
}

#[test]
fn sanitize_scene_for_ascii_clears_all_lods_without_mutating_original() {
    let model = unicode_heavy_creature();
    for lod in CardRenderLod::ALL {
        let raw_scene = compose_card_layout(&model, lod);
        let ascii_scene = sanitize_scene_for_ascii(&raw_scene);

        // Original scene remains untouched (e.g. typeline keeps em-dash in FullInspect).
        if lod == CardRenderLod::FullInspect {
            assert!(raw_scene.texts.iter().any(|t| t.text.contains('\u{2014}')));
            assert!(raw_scene.texts.iter().any(|t| t.text.contains('\u{00b7}')));
        }

        // Sanitized scene guarantees zero non-ASCII bytes in every text & icon call.
        for text in &ascii_scene.texts {
            assert!(
                text.text.is_ascii(),
                "LOD {lod:?} text '{}' leaked non-ASCII: {:?}",
                text.id,
                text.text
            );
        }
        for icon in &ascii_scene.icons {
            assert!(
                icon.label.is_ascii(),
                "LOD {lod:?} icon '{}' leaked non-ASCII: {:?}",
                icon.id,
                icon.label
            );
            if icon.kind == IconKind::ManaPip {
                assert!(icon.label.starts_with('[') && icon.label.ends_with(']'));
            }
        }
        assert!(ascii_scene.all_rects_in_bounds());
        assert!(ascii_scene.primary_slot_overlaps().is_empty());
        assert_ne!(ascii_scene.digest_fnv1a, raw_scene.digest_fnv1a);

        let repeat = sanitize_scene_for_ascii(&raw_scene);
        assert_eq!(ascii_scene.digest_fnv1a, repeat.digest_fnv1a);
    }
}

#[test]
fn tooltip_card_snapshot_is_pure_ascii_deterministic_and_json_round_trips() {
    let model = unicode_heavy_creature();
    let snap_a = build_tooltip_card_snapshot(&model);
    let snap_b = model.tooltip_snapshot();

    assert_eq!(snap_a, snap_b);
    assert!(snap_a.is_pure_ascii());
    assert_eq!(snap_a.mana_cost_ascii, "[W][U][B][R][G]");
    assert_eq!(snap_a.typeline, "Legendary Creature -- Explorer");
    assert_eq!(snap_a.collector_line_ascii, "EFX #001/250 | M | WUBRG");
    assert!(snap_a.oracle_text_ascii.contains("[W][U][B][R][G]"));
    assert!(snap_a.oracle_text_ascii.contains("Sec. 3.1"));
    assert!(snap_a.status_badges_ascii.contains(&"TAPPED".to_string()));
    assert!(snap_a.status_badges_ascii.contains(&"FOIL".to_string()));

    let plain = snap_a.render_plain_text();
    assert!(plain.is_ascii(), "plain text leaked non-ASCII: {plain:?}");
    assert!(plain.contains("---"));

    let json = snap_a.to_json_pretty().expect("serialize tooltip snapshot");
    assert!(json.is_ascii());
    let decoded: TooltipCardSnapshot =
        serde_json::from_str(&json).expect("deserialize tooltip snapshot");
    assert_eq!(snap_a, decoded);

    let mut modified = model;
    modified.title = "Different Title".to_string();
    let snap_c = modified.tooltip_snapshot();
    assert_ne!(snap_a.digest_fnv1a, snap_c.digest_fnv1a);
}

#[test]
fn tooltip_card_snapshot_handles_planeswalker_and_saga_layouts() {
    let mut pw = unicode_heavy_creature();
    pw.frame_style = CardFrameStyle::PlaneswalkerTall;
    pw.power_toughness = None;
    pw.planeswalker = Some(PlaneswalkerState {
        loyalty: 4,
        abilities: vec![
            LoyaltyAbilityRow {
                cost: 1,
                text: "Add {U} \u{2014} draw a card.".to_string(),
            },
            LoyaltyAbilityRow {
                cost: -6,
                text: "Create a 4/4 emblem.".to_string(),
            },
        ],
    });
    let pw_snap = pw.tooltip_snapshot();
    assert!(pw_snap.is_pure_ascii());
    assert_eq!(pw_snap.stat_line_ascii.as_deref(), Some("Loyalty: 4"));
    assert_eq!(
        pw_snap.loyalty_abilities_ascii[0],
        "[+1]: Add [U] -- draw a card."
    );
    assert_eq!(
        pw_snap.loyalty_abilities_ascii[1],
        "[-6]: Create a 4/4 emblem."
    );

    let mut saga = unicode_heavy_creature();
    saga.frame_style = CardFrameStyle::SagaVertical;
    saga.power_toughness = None;
    saga.planeswalker = None;
    saga.saga_chapters = vec![
        SagaChapterRow {
            numeral: "I".to_string(),
            text: "Scry 2.".to_string(),
            active: false,
        },
        SagaChapterRow {
            numeral: "II".to_string(),
            text: "Add {R}{G} \u{2014} deal 2 damage.".to_string(),
            active: true,
        },
    ];
    let saga_snap = saga.tooltip_snapshot();
    assert!(saga_snap.is_pure_ascii());
    assert_eq!(saga_snap.saga_chapters_ascii[0], "I -- Scry 2.");
    assert_eq!(
        saga_snap.saga_chapters_ascii[1],
        "*II -- Add [R][G] -- deal 2 damage."
    );
}
