use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::query::With;
use bevy_replicon::prelude::Replicated;
use ef_commander_lobby::{DEFAULT_SPECTATOR_DELAY_TICKS, SeatZoneSnapshot};
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    BroadcastAdvanceTickEvent, BroadcastPinClipEvent, BroadcastPushSnapshotEvent,
    BroadcastRedactionMetrics, BroadcastSeatRow, BroadcastSetModeEvent,
    CasterBoothVisibilityFilter, ClipBookmark, MomentKind, ReplicatedBroadcastSeatPanel,
    ReplicatedCasterHandPanel, SeatBroadcastTelemetry, ServerOnlyBroadcastSecret,
    SpectatorBroadcastBevyPlugin, SpectatorBroadcastState, SpectatorOverlayMode,
};

#[test]
fn broadcast_plugin_enforces_delay_gate_and_tier_isolation() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, SpectatorBroadcastBevyPlugin));
    app.update();

    let snapshots = vec![
        SeatZoneSnapshot {
            player_id: PlayerId(1),
            battlefield: vec!["Sol Ring".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            stack: vec![],
            hand: vec!["DelayedCardP1".to_owned()],
            library_order: vec!["TopDeckSecret".to_owned()],
            exile_face_down: vec!["FaceDownSecret".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(2),
            battlefield: vec!["Arcane Signet".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            stack: vec![],
            hand: vec!["DelayedCardP2".to_owned()],
            library_order: vec!["TopDeckSecretP2".to_owned()],
            exile_face_down: vec![],
        },
    ];
    let telemetry = vec![
        SeatBroadcastTelemetry {
            player_id: PlayerId(1),
            display_name: "Stelle".to_owned(),
            life: 36,
            commander_damage_taken: 0,
            board_threat: 10,
        },
        SeatBroadcastTelemetry {
            player_id: PlayerId(2),
            display_name: "Dan Heng".to_owned(),
            life: 32,
            commander_damage_taken: 4,
            board_threat: 8,
        },
    ];

    app.world_mut().write_message(BroadcastPushSnapshotEvent {
        tick: 10,
        snapshots,
        telemetry,
        active_turn: PlayerId(1),
        stack_highlight: Some("Sol Ring".to_owned()),
        pinned_moment: None,
    });
    app.world_mut().write_message(BroadcastPinClipEvent {
        clip: ClipBookmark {
            bookmark_id: "clip-1".to_owned(),
            kind: MomentKind::CommanderCast,
            tick_start: 10,
            tick_end: 15,
            headline: "Stelle opens fast".to_owned(),
            featured_players: vec![PlayerId(1)],
        },
    });
    app.update();

    // Before delay clears, NO active frame or replicated hand panel may exist.
    assert!(
        app.world()
            .resource::<SpectatorBroadcastState>()
            .active_frame
            .is_none()
    );
    assert_eq!(
        app.world_mut()
            .query::<&ReplicatedCasterHandPanel>()
            .iter(app.world())
            .count(),
        0
    );

    // Advance past delay ticks.
    app.world_mut().write_message(BroadcastAdvanceTickEvent {
        current_tick: 10 + u64::from(DEFAULT_SPECTATOR_DELAY_TICKS),
    });
    app.update();

    // In default DelayRedacted mode, seat rows hide hands.
    let rows: Vec<_> = app
        .world_mut()
        .query::<&BroadcastSeatRow>()
        .iter(app.world())
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| !r.shows_revealed_hand));

    // Public replicated seat panels never carry hand card names.
    let public_panels = app
        .world_mut()
        .query::<&ReplicatedBroadcastSeatPanel>()
        .iter(app.world())
        .count();
    assert_eq!(public_panels, 2);

    // Caster panels are marked caster_authorized == true only after clearing delay.
    let caster_panels: Vec<_> = app
        .world_mut()
        .query::<(&ReplicatedCasterHandPanel, &CasterBoothVisibilityFilter)>()
        .iter(app.world())
        .collect();
    assert_eq!(caster_panels.len(), 2);
    assert!(caster_panels.iter().all(|(_, f)| f.caster_authorized));

    // Switching to CasterHandRevealDelayed reveals hands in HUD rows without leaking secrets.
    app.world_mut().write_message(BroadcastSetModeEvent {
        mode: SpectatorOverlayMode::CasterHandRevealDelayed,
    });
    app.update();
    let frame = app
        .world()
        .resource::<SpectatorBroadcastState>()
        .active_frame
        .as_ref()
        .unwrap();
    assert!(frame.has_revealed_hands());
    assert!(frame.exposes_card_name("DelayedCardP1"));
    assert!(!frame.exposes_card_name("TopDeckSecret"));
    assert!(!frame.exposes_card_name("FaceDownSecret"));
}

#[test]
fn broadcast_plugin_strips_replicated_from_server_secrets() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, SpectatorBroadcastBevyPlugin));
    app.update();

    let secret = app
        .world_mut()
        .spawn((
            Replicated,
            ServerOnlyBroadcastSecret {
                label: "library-top".to_owned(),
            },
        ))
        .id();
    app.update();

    let leaked = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<ServerOnlyBroadcastSecret>, With<Replicated>)>()
        .iter(app.world())
        .count();
    assert_eq!(leaked, 0);
    assert!(app.world().entity(secret).get::<Replicated>().is_none());
    assert_eq!(
        app.world()
            .resource::<BroadcastRedactionMetrics>()
            .secrets_stripped,
        1
    );
}
