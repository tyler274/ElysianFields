#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` + `bevy_replicon 0.45.11` integration tests for
//! [`WsGatewayRepliconPlugin`].

use std::net::SocketAddr;

use bevy_replicon::prelude::*;
use ef_commander_dedicated_server::{DedicatedRoomSummary, DedicatedServerAdminSecret};
use ef_replicon_commander_sync::{
    ClientSeat, PrivateHandCard, SecretCanary, ServerWireCapture, SpectatorClient,
    audit_wire_matrix, spawn_private_hand_card,
};
use ef_replicon_transport::{
    ControlMessage, DEFAULT_MAX_FRAME_BYTES, ENVELOPE_SERVER_SEAT_ID, TcpServerConfig,
    TcpServerHandle, decode_envelope_frame, encode_control_frame,
};
use ef_table_chat_whispers::{SEAT_0, SEAT_1};
use ef_ws_multiplayer_gateway::{
    WsGatewayRepliconAdapter, WsGatewayRepliconConfig, WsGatewayRepliconMetrics,
    build_ws_gateway_replicon_app,
};

fn bind_ephemeral_tcp(app: &mut bevy::prelude::App) {
    let addr: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    let _bound = app
        .world_mut()
        .resource_mut::<TcpServerHandle>()
        .bind(TcpServerConfig::new(addr))
        .expect("bind loopback tcp");
}

#[test]
fn ws_gateway_plugin_registers_and_ticks_cleanly() {
    let mut app = build_ws_gateway_replicon_app(WsGatewayRepliconConfig::default());
    bind_ephemeral_tcp(&mut app);

    for _ in 0..4 {
        app.update();
    }

    assert!(app.world().resource::<TcpServerHandle>().is_running());
    assert_eq!(
        app.world()
            .resource::<WsGatewayRepliconMetrics>()
            .sync_ticks,
        4
    );
}

#[test]
fn ws_gateway_relays_browser_efnt_auth_and_enforces_zero_leak() {
    let mut app = build_ws_gateway_replicon_app(WsGatewayRepliconConfig::default());
    bind_ephemeral_tcp(&mut app);

    let adapter = app.world().resource::<WsGatewayRepliconAdapter>().clone();
    let browser_0 = adapter.connect_loopback_peer();
    let browser_1 = adapter.connect_loopback_peer();

    let hello_0 = encode_control_frame(
        ENVELOPE_SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "ws-token-0".to_owned(),
            requested_seat: Some(0),
            client_label: "browser-seat-0".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("encode hello 0");
    let hello_1 = encode_control_frame(
        ENVELOPE_SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "ws-token-1".to_owned(),
            requested_seat: Some(1),
            client_label: "browser-seat-1".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("encode hello 1");

    browser_0.send_binary(hello_0).expect("send hello 0");
    browser_1.send_binary(hello_1).expect("send hello 1");

    // Tick once to process WS frames + auth events; tick again to apply ClientSeat bindings.
    app.update();
    app.update();

    let reply_0 = browser_0.drain_inbound();
    let reply_1 = browser_1.drain_inbound();
    assert!(!reply_0.is_empty(), "browser 0 must receive AuthAccepted");
    assert!(!reply_1.is_empty(), "browser 1 must receive AuthAccepted");
    let decoded_0 =
        decode_envelope_frame(&reply_0[0], DEFAULT_MAX_FRAME_BYTES, 16).expect("decode reply 0");
    assert!(matches!(
        decoded_0.envelope,
        ef_replicon_transport::RepliconEnvelope::Control(ControlMessage::AuthAccepted {
            seat: 0,
            ..
        })
    ));

    let metrics = app.world().resource::<WsGatewayRepliconMetrics>();
    assert_eq!(metrics.open_peer_count, 2);
    assert!(metrics.inbound_frames_relayed >= 2);
    assert!(metrics.outbound_frames_relayed >= 2);

    // Collect authenticated seat entities bound via DedicatedServerRepliconPlugin.
    let mut seat0_entity = None;
    let mut seat1_entity = None;
    let mut q = app
        .world_mut()
        .query::<(bevy::prelude::Entity, &ClientSeat)>();
    for (entity, cs) in q.iter(app.world()) {
        if cs.0 == SEAT_0 {
            seat0_entity = Some(entity);
        } else if cs.0 == SEAT_1 {
            seat1_entity = Some(entity);
        }
    }
    let seat0_entity = seat0_entity.expect("seat 0 entity");
    let seat1_entity = seat1_entity.expect("seat 1 entity");
    assert!(app.world().get::<AuthorizedClient>(seat0_entity).is_some());
    assert!(app.world().get::<AuthorizedClient>(seat1_entity).is_some());
    let spectator = app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id();

    app.world_mut().spawn((
        Replicated,
        DedicatedRoomSummary {
            room_id: "WS_CROSSPLAY_PUB_CANARY".to_owned(),
            status_label: "in_match".to_owned(),
            seated_count: 2,
            spectator_count: 1,
            max_seats: 4,
        },
    ));
    let _ = spawn_private_hand_card(
        app.world_mut(),
        PrivateHandCard {
            object_id: 700,
            owner: SEAT_0,
            card_name: "WS_PRIVATE_SEAT_0_CANARY".to_owned(),
            mana_cost_text: "{U}".to_owned(),
            rules_text: "Counter target spell.".to_owned(),
        },
    );
    let _ = spawn_private_hand_card(
        app.world_mut(),
        PrivateHandCard {
            object_id: 701,
            owner: SEAT_1,
            card_name: "WS_PRIVATE_SEAT_1_CANARY".to_owned(),
            mana_cost_text: "{B}".to_owned(),
            rules_text: "Destroy target creature.".to_owned(),
        },
    );
    app.world_mut().spawn((
        Replicated,
        DedicatedServerAdminSecret {
            room_id: "WS_CROSSPLAY_PUB_CANARY".to_owned(),
            admin_token_secret: "WS_TIER3_ADMIN_SECRET_CANARY".to_owned(),
        },
    ));

    use bevy::prelude::IntoScheduleConfigs as _;
    #[derive(bevy::prelude::Resource, Default)]
    struct WireTap(ServerWireCapture);
    fn tap_server_messages(
        server_messages: bevy::prelude::Res<
            bevy_replicon::shared::backend::server_messages::ServerMessages,
        >,
        mut tap: bevy::prelude::ResMut<WireTap>,
    ) {
        for (client, channel_id, payload) in server_messages.iter_sent() {
            tap.0
                .bytes_by_client
                .entry(client)
                .or_default()
                .extend_from_slice(payload);
            tap.0
                .messages_by_client
                .entry(client)
                .or_default()
                .push((channel_id, payload.to_vec()));
        }
    }
    app.init_resource::<WireTap>().add_systems(
        bevy::prelude::PostUpdate,
        tap_server_messages
            .after(ServerSystems::Send)
            .before(ServerSystems::SendPackets),
    );

    let mut ws_0_bytes = Vec::new();
    let mut ws_1_bytes = Vec::new();
    for _ in 0..3 {
        app.update();
        for frame in browser_0.drain_inbound() {
            ws_0_bytes.extend_from_slice(&frame);
        }
        for frame in browser_1.drain_inbound() {
            ws_1_bytes.extend_from_slice(&frame);
        }
    }
    let capture_res = app.world().resource::<WireTap>().0.clone();

    // Tier-2 and Tier-3 secret canaries (0 unauthorized bytes allowed).
    let canaries = vec![
        SecretCanary {
            label: "hand_0".to_owned(),
            bytes: b"WS_PRIVATE_SEAT_0_CANARY".to_vec(),
            authorized_seat_mask: 1 << 0,
        },
        SecretCanary {
            label: "hand_1".to_owned(),
            bytes: b"WS_PRIVATE_SEAT_1_CANARY".to_vec(),
            authorized_seat_mask: 1 << 1,
        },
        SecretCanary {
            label: "tier3_admin".to_owned(),
            bytes: b"WS_TIER3_ADMIN_SECRET_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
    ];

    let views = vec![
        ("ws-seat-0".to_owned(), Some(0), ws_0_bytes.as_slice()),
        ("ws-seat-1".to_owned(), Some(1), ws_1_bytes.as_slice()),
        (
            "spectator".to_owned(),
            None,
            capture_res.bytes_for(spectator),
        ),
    ];
    let report = audit_wire_matrix(&views, &canaries, true).expect("zero byte leak");
    assert!(report.total_bytes_scanned > 0);
    assert_eq!(report.authorized_hits_verified, 2);
    assert_eq!(report.unauthorized_pairs_checked, 7);

    // Explicitly verify Tier-1 public room summary reached both WS browser peers AND spectator.
    let pub_needle = b"WS_CROSSPLAY_PUB_CANARY";
    for (name, bytes) in [
        ("ws-seat-0", ws_0_bytes.as_slice()),
        ("ws-seat-1", ws_1_bytes.as_slice()),
        ("spectator", capture_res.bytes_for(spectator)),
    ] {
        assert!(
            bytes.windows(pub_needle.len()).any(|w| w == pub_needle),
            "Tier-1 public room summary must reach {name}"
        );
    }
}

#[test]
fn ws_gateway_rejects_oversized_frame_fail_closed() {
    let cfg = WsGatewayRepliconConfig {
        max_ws_frame_bytes: 64,
        max_ws_clients: 4,
        attach_dedicated_server: true,
        gateway_label: "ws-bounded-test".to_owned(),
    };
    let mut app = build_ws_gateway_replicon_app(cfg);
    bind_ephemeral_tcp(&mut app);

    let adapter = app.world().resource::<WsGatewayRepliconAdapter>().clone();
    let peer = adapter.connect_loopback_peer();
    peer.send_binary(vec![0xAB; 128]).expect("queue oversized");

    app.update();
    app.update();

    let metrics = app.world().resource::<WsGatewayRepliconMetrics>();
    assert_eq!(metrics.oversized_frames_rejected, 1);
    assert_eq!(metrics.open_peer_count, 0);
    assert!(!peer.drain_close_reasons().is_empty());
}
