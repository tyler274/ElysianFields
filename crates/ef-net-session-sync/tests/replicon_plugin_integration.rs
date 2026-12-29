#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` + `bevy_replicon 0.45.11` integration tests for
//! [`SessionSyncRepliconPlugin`].

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, SeatZoneState,
    SessionSyncPrivateFaceDown, SessionSyncPrivateHand, SessionSyncPublicHeader,
    SessionSyncPublicSeat, SessionSyncSecurityMetrics, SessionSyncServerLibrary,
    SessionSyncServerSecretToken, build_session_sync_replicon_app, fail_closed_owner_filter,
    project_seat_zones_to_world, seat_id_checked, spawn_session_public_header,
};
use ef_replicon_commander_sync::{
    SeatVisibilityFilter, SecretCanary, ServerWireCapture, audit_wire_matrix,
    connect_and_authorize_seat, connect_and_authorize_spectator,
};
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3};

fn make_pod_zones() -> Vec<SeatZoneState> {
    (0..4)
        .map(|i| {
            let mut s = SeatZoneState::new(i, format!("Player-{i}"));
            s.battlefield = vec![format!("SYNC_PUB_BF_SEAT_{i}")];
            s.hand = vec![format!("SYNC_SECRET_HAND_SEAT_{i}")];
            s.exile_face_down = vec![format!("SYNC_SECRET_FACEDOWN_SEAT_{i}")];
            s.library = vec![format!("SYNC_TIER3_LIB_SEAT_{i}")];
            s
        })
        .collect()
}

#[test]
fn session_sync_plugin_registers_and_ticks_cleanly() {
    let mut app = build_session_sync_replicon_app();
    let coord = AuthoritativeSyncCoordinator::new(
        "sync-room-alpha",
        make_pod_zones(),
        DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
        2,
    )
    .expect("valid coordinator");

    let header = spawn_session_public_header(app.world_mut(), &coord);
    for _ in 0..5 {
        app.update();
    }

    assert!(app.world().get::<SessionSyncPublicHeader>(header).is_some());
    let metrics = app.world().resource::<SessionSyncSecurityMetrics>();
    assert_eq!(metrics.sync_passes, 1);
    assert_eq!(
        metrics.last_projected_checksum,
        coord.authoritative_checksum()
    );
}

#[test]
fn session_sync_three_tier_zero_byte_leak_four_seats_plus_spectator() {
    let mut app = build_session_sync_replicon_app();
    let seats = [
        connect_and_authorize_seat(&mut app, SEAT_0),
        connect_and_authorize_seat(&mut app, SEAT_1),
        connect_and_authorize_seat(&mut app, SEAT_2),
        connect_and_authorize_seat(&mut app, SEAT_3),
    ];
    let spectator = connect_and_authorize_spectator(&mut app);

    let zones = make_pod_zones();
    let (tier1, _tier2, _tier3) =
        project_seat_zones_to_world(app.world_mut(), &zones, 1).expect("project zones");
    assert_eq!(tier1.len(), 8);

    // Deliberately attach a default-constructed private hand (mask 0 deny-all).
    app.world_mut().spawn((
        Replicated,
        SessionSyncPrivateHand {
            owner_seat: 0,
            cards: vec!["SYNC_DENY_ALL_HAND_CANARY".to_owned()],
            seq: 2,
        },
    ));

    // Deliberately attach `Replicated` onto a Tier-3 server-only secret to verify guard stripping.
    let secret_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SessionSyncServerSecretToken {
                owner_seat: 1,
                token_secret: "SYNC_TIER3_TOKEN_CANARY".to_owned(),
            },
        ))
        .id();
    let lib_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SessionSyncServerLibrary {
                owner_seat: 2,
                ordered_cards: vec!["SYNC_TIER3_ACCIDENTAL_LIB_CANARY".to_owned()],
            },
        ))
        .id();

    let mut capture = ServerWireCapture::new();
    for _ in 0..4 {
        app.update();
        let _ = capture.drain_server_messages(&mut app);
    }

    assert!(app.world().get::<Replicated>(secret_entity).is_none());
    assert!(app.world().get::<Replicated>(lib_entity).is_none());
    let metrics = app.world().resource::<SessionSyncSecurityMetrics>();
    assert_eq!(metrics.tier3_replicated_stripped, 2);

    // Tier-2 and Tier-3 secret canaries (0 unauthorized bytes allowed).
    let mut canaries = Vec::new();
    for i in 0..4_u8 {
        canaries.push(SecretCanary {
            label: format!("priv_hand_{i}"),
            bytes: format!("SYNC_SECRET_HAND_SEAT_{i}").into_bytes(),
            authorized_seat_mask: 1_u8 << i,
        });
        canaries.push(SecretCanary {
            label: format!("priv_facedown_{i}"),
            bytes: format!("SYNC_SECRET_FACEDOWN_SEAT_{i}").into_bytes(),
            authorized_seat_mask: 0,
        });
        canaries.push(SecretCanary {
            label: format!("tier3_lib_{i}"),
            bytes: format!("SYNC_TIER3_LIB_SEAT_{i}").into_bytes(),
            authorized_seat_mask: 0,
        });
    }
    canaries.push(SecretCanary {
        label: "deny_all_hand".to_owned(),
        bytes: b"SYNC_DENY_ALL_HAND_CANARY".to_vec(),
        authorized_seat_mask: 0,
    });
    canaries.push(SecretCanary {
        label: "tier3_token".to_owned(),
        bytes: b"SYNC_TIER3_TOKEN_CANARY".to_vec(),
        authorized_seat_mask: 0,
    });
    canaries.push(SecretCanary {
        label: "tier3_accidental_lib".to_owned(),
        bytes: b"SYNC_TIER3_ACCIDENTAL_LIB_CANARY".to_vec(),
        authorized_seat_mask: 0,
    });

    let views = vec![
        ("seat-0".to_owned(), Some(0), capture.bytes_for(seats[0])),
        ("seat-1".to_owned(), Some(1), capture.bytes_for(seats[1])),
        ("seat-2".to_owned(), Some(2), capture.bytes_for(seats[2])),
        ("seat-3".to_owned(), Some(3), capture.bytes_for(seats[3])),
        ("spectator".to_owned(), None, capture.bytes_for(spectator)),
    ];

    let report = audit_wire_matrix(&views, &canaries, true).expect("zero byte leak");
    assert!(report.total_bytes_scanned > 0);
    assert_eq!(report.authorized_hits_verified, 4);
    assert!(report.unauthorized_pairs_checked > 0);

    // Explicitly verify Tier-1 public battlefield data reached all 4 seats AND spectator.
    for i in 0..4_u8 {
        let needle = format!("SYNC_PUB_BF_SEAT_{i}");
        for &entity in seats.iter().chain(std::iter::once(&spectator)) {
            assert!(
                capture
                    .bytes_for(entity)
                    .windows(needle.len())
                    .any(|w| w == needle.as_bytes()),
                "Tier-1 {needle} must reach all seats and spectator"
            );
        }
    }
    assert_eq!(
        app.world_mut()
            .query::<&SessionSyncPublicSeat>()
            .iter(app.world())
            .count(),
        4
    );
}

#[test]
fn session_sync_out_of_range_seats_fail_closed_and_default_mask_is_zero() {
    assert!(seat_id_checked(0).is_some());
    assert!(seat_id_checked(3).is_some());
    assert!(seat_id_checked(4).is_none());
    assert!(seat_id_checked(5).is_none());
    assert_eq!(fail_closed_owner_filter(4).raw_mask(), 0);
    assert_eq!(fail_closed_owner_filter(99).raw_mask(), 0);

    let mut app = build_session_sync_replicon_app();
    let entity = app
        .world_mut()
        .spawn((
            Replicated,
            SessionSyncPrivateFaceDown {
                owner_seat: 0,
                cards: vec!["HIDDEN".to_owned()],
                seq: 1,
            },
        ))
        .id();
    let filter = app
        .world()
        .get::<SeatVisibilityFilter>(entity)
        .expect("#[require(SeatVisibilityFilter)] must insert default");
    assert_eq!(filter.raw_mask(), 0);
}
