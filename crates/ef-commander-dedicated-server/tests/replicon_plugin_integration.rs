#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` + `bevy_replicon 0.45.11` integration tests for
//! [`DedicatedServerRepliconPlugin`].

use std::net::SocketAddr;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_dedicated_server::{
    DedicatedRoomSummary, DedicatedServerAdminSecret, DedicatedServerRepliconConfig,
    DedicatedServerRepliconState, build_dedicated_server_replicon_app, deny_all_visibility_filter,
};
use ef_replicon_commander_sync::{
    ClientSeat, CommanderNetAction, PrivateHandCard, ReconnectSecretToken, SecretCanary,
    SecurityAuditLog, SecurityViolationKind, ServerWireCapture, SpectatorClient,
    TurnAuthorityState, audit_wire_matrix, spawn_private_hand_card,
};
use ef_replicon_transport::{ServerTransportEvent, TcpServerConfig, TcpServerHandle};
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3};

#[test]
fn dedicated_server_plugin_registers_replicon_transport_and_sync() {
    let bind_addr: SocketAddr = "127.0.0.1:0".parse().expect("valid addr");
    let cfg = DedicatedServerRepliconConfig::with_tcp(TcpServerConfig::new(bind_addr));
    let mut app = build_dedicated_server_replicon_app(cfg);

    for _ in 0..4 {
        app.update();
    }

    assert!(app.world().resource::<TcpServerHandle>().is_running());
    assert!(app.world().contains_resource::<TurnAuthorityState>());
    assert!(app.world().contains_resource::<SecurityAuditLog>());
    assert_eq!(
        app.world()
            .resource::<DedicatedServerRepliconState>()
            .tick_count,
        4
    );
    assert_eq!(deny_all_visibility_filter().raw_mask(), 0);
}

#[test]
fn dedicated_server_binds_auth_events_and_enforces_three_tier_zero_leak() {
    let mut app = build_dedicated_server_replicon_app(DedicatedServerRepliconConfig::headless());
    app.world_mut()
        .resource_mut::<NextState<ServerState>>()
        .as_mut()
        .set_if_different(ServerState::Running);

    let seat_entities = [
        app.world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id(),
        app.world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id(),
        app.world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id(),
        app.world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id(),
    ];
    let invalid_entity = app
        .world_mut()
        .spawn(ConnectedClient { max_size: 1200 })
        .id();
    let spectator = app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id();

    {
        let mut events = app
            .world_mut()
            .resource_mut::<Messages<ServerTransportEvent>>();
        for (seat_idx, &entity) in seat_entities.iter().enumerate() {
            events.write(ServerTransportEvent::ClientAuthenticated {
                seat: seat_idx as u8,
                network_id: 100 + seat_idx as u64,
                entity,
            });
        }
        // Out-of-range seat MUST fail closed without ClientSeat/AuthorizedClient.
        events.write(ServerTransportEvent::ClientAuthenticated {
            seat: 9,
            network_id: 999,
            entity: invalid_entity,
        });
    }

    // Tier-1 public room summary.
    app.world_mut().spawn((
        Replicated,
        DedicatedRoomSummary {
            room_id: "DEDICATED_PUB_ROOM_CANARY".to_owned(),
            status_label: "in_match".to_owned(),
            seated_count: 4,
            spectator_count: 1,
            max_seats: 4,
        },
    ));

    // Tier-2 private hands.
    for (idx, seat) in [SEAT_0, SEAT_1, SEAT_2, SEAT_3].into_iter().enumerate() {
        let _ = spawn_private_hand_card(
            app.world_mut(),
            PrivateHandCard {
                object_id: 500 + idx as u64,
                owner: seat,
                card_name: format!("DEDICATED_HAND_SEAT_{idx}_CANARY"),
                mana_cost_text: "{1}{U}".to_owned(),
                rules_text: "Draw a card.".to_owned(),
            },
        );
    }

    // Tier-3 admin secret (accidentally tagged `Replicated`) and reconnect token.
    let admin_entity = app
        .world_mut()
        .spawn((
            Replicated,
            DedicatedServerAdminSecret {
                room_id: "DEDICATED_PUB_ROOM_CANARY".to_owned(),
                admin_token_secret: "DEDICATED_TIER3_ADMIN_CANARY".to_owned(),
            },
        ))
        .id();
    let reconnect_entity = app
        .world_mut()
        .spawn((
            Replicated,
            ReconnectSecretToken {
                seat: SEAT_0,
                token_secret: "DEDICATED_TIER3_RECONNECT_CANARY".to_owned(),
                generation: 1,
            },
        ))
        .id();

    let mut capture = ServerWireCapture::new();
    for _ in 0..4 {
        app.update();
        let _ = capture.drain_server_messages(&mut app);
    }

    // Auth bridge assertions.
    let state = app.world().resource::<DedicatedServerRepliconState>();
    assert_eq!(state.seats_authorized, 4);
    assert_eq!(state.invalid_seat_bindings_rejected, 1);
    assert_eq!(state.tier3_admin_secrets_stripped, 1);
    assert!(app.world().get::<ClientSeat>(invalid_entity).is_none());
    assert!(
        app.world()
            .get::<AuthorizedClient>(invalid_entity)
            .is_none()
    );
    assert!(app.world().get::<Replicated>(admin_entity).is_none());
    assert!(app.world().get::<Replicated>(reconnect_entity).is_none());

    // Tier-2 and Tier-3 secret canaries (must have 0 unauthorized bytes leaked).
    let mut canaries = vec![
        SecretCanary {
            label: "tier3_admin".to_owned(),
            bytes: b"DEDICATED_TIER3_ADMIN_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
        SecretCanary {
            label: "tier3_reconnect".to_owned(),
            bytes: b"DEDICATED_TIER3_RECONNECT_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
    ];
    for i in 0..4_u8 {
        canaries.push(SecretCanary {
            label: format!("hand_{i}"),
            bytes: format!("DEDICATED_HAND_SEAT_{i}_CANARY").into_bytes(),
            authorized_seat_mask: 1 << i,
        });
    }

    let views = vec![
        (
            "seat-0".to_owned(),
            Some(0),
            capture.bytes_for(seat_entities[0]),
        ),
        (
            "seat-1".to_owned(),
            Some(1),
            capture.bytes_for(seat_entities[1]),
        ),
        (
            "seat-2".to_owned(),
            Some(2),
            capture.bytes_for(seat_entities[2]),
        ),
        (
            "seat-3".to_owned(),
            Some(3),
            capture.bytes_for(seat_entities[3]),
        ),
        ("spectator".to_owned(), None, capture.bytes_for(spectator)),
        (
            "invalid-seat-9".to_owned(),
            None,
            capture.bytes_for(invalid_entity),
        ),
    ];

    let report = audit_wire_matrix(&views, &canaries, true).expect("zero byte leak");
    assert!(report.total_bytes_scanned > 0);
    assert_eq!(report.authorized_hits_verified, 4);
    assert_eq!(capture.bytes_for(invalid_entity).len(), 0);

    // Explicitly verify Tier-1 public room summary reached all 4 seats AND the spectator.
    let pub_needle = b"DEDICATED_PUB_ROOM_CANARY";
    for &entity in seat_entities.iter().chain(std::iter::once(&spectator)) {
        assert!(
            capture
                .bytes_for(entity)
                .windows(pub_needle.len())
                .any(|w| w == pub_needle),
            "Tier-1 public room summary must reach every authorized seat and spectator"
        );
    }
}

#[test]
fn dedicated_server_rejects_spoofed_seat_action() {
    let mut app = build_dedicated_server_replicon_app(DedicatedServerRepliconConfig::headless());
    let seat0 = app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            ClientSeat(SEAT_0),
        ))
        .id();
    app.update();

    app.world_mut().trigger(FromClient {
        client_id: ClientId::Client(seat0),
        message: CommanderNetAction::PassPriority { claimed_seat: 2 },
    });
    app.update();

    let audit = app.world().resource::<SecurityAuditLog>();
    assert_eq!(
        audit.last().map(|e| e.kind),
        Some(SecurityViolationKind::SpoofedSeatId)
    );
}
