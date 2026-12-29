#![forbid(unsafe_code)]

//! Audit regression tests for `replicon_ecs_bridge`:
//! fail-closed visibility/isolation defaults, seat-bound validation,
//! monotonic revision sync guards against stale replays, and clean disconnect resets.

use std::net::SocketAddr;

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::replicon_ecs_bridge::{
    MAX_REPLICON_SEATS, RepliconNetworkMode, RepliconNetworkStatus, connect_replicon_client_app,
    sync_arena_snapshot_to_ecs_tabletop,
};
use ef_arena_bevy_gui::{ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app};
use ef_arena_gui_state::ArenaUiInput;
use ef_bevy_ecs_tabletop::{TabletopScreenState, TurnStepState};

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn default_network_status_is_fail_closed_and_pure_ascii() {
    let status = RepliconNetworkStatus::default();
    assert_eq!(status.mode, RepliconNetworkMode::Offline);
    assert!(!status.ecs_tabletop_mounted);
    assert!(status.visibility_filter_active);
    assert!(status.tier3_isolation_active);
    assert_eq!(status.ecs_synced_snapshots, 0);
    assert_eq!(status.ecs_card_count, 0);
    assert_eq!(status.ecs_last_digest, 0);
    assert_eq!(status.last_synced_revision(), 0);
    assert!(status.bind_or_peer_addr.is_none());
    assert!(status.assigned_seat.is_none());
    assert_eq!(status.security_violations, 0);
    assert!(status.last_error.is_none());
    assert_eq!(
        status.ecs_screen_state,
        TabletopScreenState::default().label()
    );
    assert_eq!(status.ecs_turn_step, TurnStepState::default().label());

    let json = serde_json::to_string(&status).expect("serialize status");
    assert!(is_printable_ascii(&json));
}

#[test]
fn connect_client_rejects_out_of_range_seat_before_dialing() {
    let addr: SocketAddr = "127.0.0.1:1".parse().expect("valid addr");
    for seat in [MAX_REPLICON_SEATS, MAX_REPLICON_SEATS + 1, u8::MAX] {
        let err = connect_replicon_client_app(addr, "tok", Some(seat), "Stelle")
            .expect_err("out-of-range seat must be rejected");
        assert!(
            is_printable_ascii(&err.to_string()),
            "error message must remain pure ASCII"
        );
    }
}

#[test]
fn sync_rejects_regressed_revisions_and_preserves_monotonic_state() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();
    app.update();

    let (synced_rev, synced_count, synced_digest) = {
        let status = app.world().resource::<RepliconNetworkStatus>();
        assert!(status.last_synced_revision() >= 2);
        assert!(status.ecs_synced_snapshots >= 1);
        assert_ne!(status.ecs_last_digest, 0);
        (
            status.last_synced_revision(),
            status.ecs_synced_snapshots,
            status.ecs_last_digest,
        )
    };

    // Simulate a stale/replayed packet arriving with an older ui_revision.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .ui_revision = synced_rev.saturating_sub(1);
    sync_arena_snapshot_to_ecs_tabletop(app.world_mut());

    let after = app.world().resource::<RepliconNetworkStatus>();
    assert_eq!(after.last_synced_revision(), synced_rev);
    assert_eq!(after.ecs_synced_snapshots, synced_count);
    assert_eq!(after.ecs_last_digest, synced_digest);
}

#[test]
fn reset_for_disconnect_clears_transient_state_and_keeps_security_fail_closed() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();

    let mut status = app.world().resource::<RepliconNetworkStatus>().clone();
    assert!(status.last_synced_revision() >= 1);
    status.mode = RepliconNetworkMode::ConnectedClient;
    status.ecs_tabletop_mounted = true;
    status.ecs_synced_snapshots = 9;
    status.ecs_card_count = 42;
    status.ecs_screen_state = "in_match".to_owned();
    status.ecs_turn_step = "combat".to_owned();
    status.ecs_last_digest = 0x1234_5678;
    status.bind_or_peer_addr = Some("127.0.0.1:4000".to_owned());
    status.visibility_filter_active = false;
    status.tier3_isolation_active = false;
    status.assigned_seat = Some(2);
    status.security_violations = 3;
    status.last_error = Some("socket closed".to_owned());

    status.reset_for_disconnect();

    assert_eq!(status.mode, RepliconNetworkMode::Offline);
    assert!(status.ecs_tabletop_mounted);
    assert!(status.visibility_filter_active);
    assert!(status.tier3_isolation_active);
    assert_eq!(status.ecs_synced_snapshots, 0);
    assert_eq!(status.ecs_card_count, 0);
    assert_eq!(status.ecs_last_digest, 0);
    assert_eq!(status.last_synced_revision(), 0);
    assert!(status.bind_or_peer_addr.is_none());
    assert!(status.assigned_seat.is_none());
    assert_eq!(status.security_violations, 0);
    assert!(status.last_error.is_none());
    assert_eq!(
        status.ecs_screen_state,
        TabletopScreenState::default().label()
    );
    assert_eq!(status.ecs_turn_step, TurnStepState::default().label());

    // After disconnect reset, a fresh session starting at revision 0 syncs cleanly.
    let mut fresh_app = App::new();
    fresh_app.add_plugins(MinimalPlugins);
    fresh_app.insert_resource(status);
    sync_arena_snapshot_to_ecs_tabletop(fresh_app.world_mut());
    assert_eq!(
        fresh_app
            .world()
            .resource::<RepliconNetworkStatus>()
            .last_synced_revision(),
        0
    );
}
