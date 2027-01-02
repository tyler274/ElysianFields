#![forbid(unsafe_code)]

//! Audit regression tests for `ef-arena-bevy-gui::ui`:
//! pure-ASCII source hygiene, UTF-8-safe bounded mana badge parsing, finite
//! hand-card frame palettes, `u8::MAX` seat overflow safety, `Overflow::clip()`
//! toolbar bounds, and zero `B0004` UI hierarchy gaps across screens.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::{Node, Overflow};
use ef_arena_bevy_gui::ui::{
    MAX_ASCII_MANA_BADGES, TopToolbarMarker, hand_card_frame_palette, parse_ascii_mana_badges,
};
use ef_arena_bevy_gui::{ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app};
use ef_arena_gui_state::{
    ArenaScreen, CardKindFlag, CardZone, GuiCardView, LegalityStatus, MatchSummaryView,
    StandingEntry,
};

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn parse_ascii_mana_badges_bounds_count_and_survives_multibyte_utf8() {
    let huge = "{W}".repeat(MAX_ASCII_MANA_BADGES + 20);
    let capped = parse_ascii_mana_badges(&huge);
    assert_eq!(capped.len(), MAX_ASCII_MANA_BADGES);
    for badge in &capped {
        assert!(is_printable_ascii(&badge.symbol));
        assert!(is_printable_ascii(&badge.label));
    }

    // Multibyte UTF-8 and control bytes around/inside braces must not panic or leak non-ASCII.
    let nasty = "prefix\u{2014}{\u{00e9}W\x07/U}\u{2605}{B\x1b}{unclosed";
    let parsed = parse_ascii_mana_badges(nasty);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].symbol, "W/U");
    assert_eq!(parsed[1].symbol, "B");
    for badge in &parsed {
        assert!(is_printable_ascii(&badge.symbol));
        assert!(is_printable_ascii(&badge.label));
    }
}

#[test]
fn hand_card_frame_palette_stays_finite_and_bounded() {
    let card = GuiCardView {
        object_id: 1,
        name: "Starlight Test".to_owned(),
        mana_cost: "{2}{W}{U}".to_owned(),
        mana_value: 4,
        type_line: "Creature - Wizard".to_owned(),
        oracle_text: "Flying".to_owned(),
        power: Some(2),
        toughness: Some(3),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    };
    for hovered in [false, true] {
        let pal = hand_card_frame_palette(&card, hovered);
        for color in [
            pal.outer_border,
            pal.top_sheen,
            pal.frame_body,
            pal.title_bar,
            pal.title_text,
            pal.pinline,
            pal.art_bands[0],
            pal.art_bands[1],
            pal.art_bands[2],
            pal.art_bands[3],
            pal.art_accent,
            pal.art_secondary,
            pal.role_badge_bg,
            pal.role_badge_text,
            pal.pt_bg,
            pal.pt_text,
        ] {
            let s = color.to_srgba();
            assert!(s.red.is_finite() && (0.0..=1.0).contains(&s.red));
            assert!(s.green.is_finite() && (0.0..=1.0).contains(&s.green));
            assert!(s.blue.is_finite() && (0.0..=1.0).contains(&s.blue));
            assert!(s.alpha.is_finite() && (0.0..=1.0).contains(&s.alpha));
        }
    }
}

#[test]
fn ui_survives_u8_max_seats_clips_toolbar_and_has_zero_b0004_gaps() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    // LiveTabletop with u8::MAX priority_seat and opponent seat must not panic.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ef_arena_gui_state::ArenaUiInput::ClickPlaySoloVsBots);
    }
    app.update();
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        if let Some(table) = session.gui.table.as_mut() {
            table.priority_seat = u8::MAX;
            if let Some(opp) = table.opponents.first_mut() {
                opp.seat = u8::MAX;
            }
        }
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();

    {
        let world = app.world_mut();
        let mut toolbar_q = world.query_filtered::<&Node, With<TopToolbarMarker>>();
        if let Ok(toolbar) = toolbar_q.single(world) {
            assert_eq!(toolbar.overflow.x, Overflow::clip().x);
        }
        let mut parent_q = world.query::<(Entity, &Children)>();
        for (entity, _) in parent_q.iter(world) {
            assert!(
                world.entity(entity).contains::<Node>(),
                "entity {entity:?} has Children without Node (B0004 risk)"
            );
        }
    }

    // MatchSummary with winner_seat = u8::MAX must not panic.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MatchSummary;
        session.gui.summary = Some(MatchSummaryView {
            winner_seat: u8::MAX,
            winner_name: "Pilot".to_owned(),
            reason: "Victory".to_owned(),
            total_turns: 7,
            standings: vec![StandingEntry {
                rank: 1,
                seat: u8::MAX,
                player_name: "Pilot".to_owned(),
                deck_name: "Core Guard".to_owned(),
                final_life: 40,
                commander_damage_dealt: 21,
                eliminated_on_turn: None,
            }],
        });
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();

    let ui_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
    let mut ui_files: Vec<_> = fs::read_dir(&ui_dir)
        .expect("read src/ui dir")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rs"))
        .collect();
    ui_files.sort();
    assert!(!ui_files.is_empty(), "src/ui must contain .rs modules");
    for ui_src in ui_files {
        let content = fs::read_to_string(&ui_src)
            .unwrap_or_else(|err| panic!("read {}: {err}", ui_src.display()));
        assert!(
            content.is_ascii(),
            "{} must remain strictly pure ASCII",
            ui_src.display()
        );
    }
}
