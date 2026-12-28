#![cfg(feature = "bevy-plugin")]

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::feathers::theme::UiTheme;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use ef_live_match_spectator_hud::{
    BroadcastAccessMode, DeckCardCategory, DecklistEntry, HighlightKind, SeatWinProbInput,
    SeatZoneState, SpectatorAddBookmarkEvent, SpectatorBookmarkButton, SpectatorHudBevyPlugin,
    SpectatorHudRoot, SpectatorHudState, SpectatorIngestFrameEvent, SpectatorInitMatchEvent,
    SpectatorSeatSidebarPanel, SpectatorSetAccessModeEvent, SpectatorSetCasterLiveOverrideEvent,
    SpectatorWinProbBarSegment, TOTAL_WIN_PROB_BPS,
};

fn make_hit() -> HitData {
    HitData::new(
        bevy::ecs::entity::Entity::PLACEHOLDER,
        1.0,
        Some(Vec3::ZERO),
        Some(Vec3::Y),
    )
}

fn make_pointer() -> Pointer {
    Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::None {
                width: 1280,
                height: 720,
            },
            position: bevy::math::Vec2::ZERO,
        },
    )
}

fn seat(id: u8, name: &str, life: i32) -> SeatWinProbInput {
    SeatWinProbInput {
        seat_id: id,
        display_name: name.to_owned(),
        life,
        board_power: 4,
        board_toughness: 4,
        hand_count: 5,
        open_mana: 3,
        commander_damage_taken: 0,
        poison_counters: 0,
        is_monarch: id == 1,
        has_initiative: false,
    }
}

#[test]
fn spectator_hud_plugin_enforces_delay_gate_and_hidden_info_redaction() {
    let mut app = App::new();
    app.add_plugins(SpectatorHudBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        app.world_mut()
            .query::<&SpectatorHudRoot>()
            .iter(app.world())
            .count(),
        1
    );

    let mut decklists = BTreeMap::new();
    let sample = vec![
        DecklistEntry {
            card_name: "Secret Combo Piece".to_owned(),
            category: DeckCardCategory::Wincon,
            registered_count: 2,
        },
        DecklistEntry {
            card_name: "Plains".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 10,
        },
    ];
    decklists.insert(1, sample.clone());
    decklists.insert(2, sample);

    app.world_mut().write_message(SpectatorInitMatchEvent {
        match_id: "bevy-match-1".to_owned(),
        delay_ticks: 120,
        capacity: 32,
        draw_horizon: 1,
        decklists,
        named_outs: BTreeMap::new(),
        initial_mode: BroadcastAccessMode::PublicDelayed,
    });

    let mut zones = BTreeMap::new();
    let mut private_hand = BTreeMap::new();
    private_hand.insert("Secret Combo Piece".to_owned(), 1);
    zones.insert(
        1,
        SeatZoneState {
            public_revealed: BTreeMap::new(),
            private_hand,
            hand_count: 1,
        },
    );
    zones.insert(2, SeatZoneState::default());

    app.world_mut().write_message(SpectatorIngestFrameEvent {
        tick: 50,
        turn: 2,
        timestamp_secs: 50,
        active_seat_id: 1,
        seats: vec![seat(1, "Alice", 40), seat(2, "Bob", 36)],
        seat_zones: zones.clone(),
        stack_headline: None,
    });
    app.world_mut().write_message(SpectatorIngestFrameEvent {
        tick: 200,
        turn: 6,
        timestamp_secs: 200,
        active_seat_id: 2,
        seats: vec![seat(1, "Alice", 22), seat(2, "Bob", 38)],
        seat_zones: zones,
        stack_headline: Some("Counter War".to_owned()),
    });
    app.world_mut().write_message(SpectatorAddBookmarkEvent {
        bookmark_id: "bm-early".to_owned(),
        tick: 50,
        turn: 2,
        timestamp_secs: 50,
        kind: HighlightKind::CommanderCast,
        headline: "Early cast".to_owned(),
        featured_seat_id: 1,
    });
    app.world_mut().write_message(SpectatorAddBookmarkEvent {
        bookmark_id: "bm-live".to_owned(),
        tick: 200,
        turn: 6,
        timestamp_secs: 200,
        kind: HighlightKind::CounterWar,
        headline: "Future war".to_owned(),
        featured_seat_id: 2,
    });
    app.update();

    // PublicDelayed sees tick 50 (NOT tick 200) and redacts Seat 1's secret hand card.
    let view = app
        .world()
        .resource::<SpectatorHudState>()
        .latest_view
        .clone()
        .unwrap();
    assert_eq!(view.tick, 50);
    assert_eq!(view.access_mode, BroadcastAccessMode::PublicDelayed);
    let win_prob_sum: u16 = app
        .world_mut()
        .query::<&SpectatorWinProbBarSegment>()
        .iter(app.world())
        .map(|s| s.share_bps)
        .sum();
    assert_eq!(win_prob_sum, TOTAL_WIN_PROB_BPS);

    let s1_panel = app
        .world_mut()
        .query::<&SpectatorSeatSidebarPanel>()
        .iter(app.world())
        .find(|p| p.seat_id == 1)
        .copied()
        .unwrap();
    assert!(s1_panel.redacted);
    assert_eq!(s1_panel.public_hand_count, 1);

    // Only the delayed bookmark is visible (NOT bm-live at tick 200).
    let bms: Vec<_> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &SpectatorBookmarkButton)>()
        .iter(app.world())
        .map(|(e, b)| (e, b.clone()))
        .collect();
    assert_eq!(bms.len(), 1);
    assert_eq!(bms[0].1.bookmark_id, "bm-early");

    // Requesting CasterLive WITHOUT caster_live_override MUST stay PublicDelayed!
    app.world_mut().write_message(SpectatorSetAccessModeEvent {
        mode: BroadcastAccessMode::CasterLive,
    });
    app.update();
    let gated_view = app
        .world()
        .resource::<SpectatorHudState>()
        .latest_view
        .clone()
        .unwrap();
    assert_eq!(gated_view.tick, 50);
    assert_eq!(gated_view.access_mode, BroadcastAccessMode::PublicDelayed);

    // Re-query the rebuilt bookmark entity after mode change and click it cleanly.
    let bm_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &SpectatorBookmarkButton)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity: bm_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<SpectatorHudState>()
            .selected_bookmark_id
            .as_deref(),
        Some("bm-early")
    );

    // Enabling caster_live_override unlocks tick 200 & unredacted hands & both bookmarks.
    app.world_mut()
        .write_message(SpectatorSetCasterLiveOverrideEvent { enabled: true });
    app.world_mut()
        .write_message(ef_live_match_spectator_hud::SpectatorReturnLiveEvent);
    app.update();
    let live_view = app
        .world()
        .resource::<SpectatorHudState>()
        .latest_view
        .clone()
        .unwrap();
    assert_eq!(live_view.tick, 200);
    assert_eq!(live_view.access_mode, BroadcastAccessMode::CasterLive);
    assert_eq!(
        app.world_mut()
            .query::<&SpectatorBookmarkButton>()
            .iter(app.world())
            .count(),
        2
    );
}
