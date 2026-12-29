//! Integration tests verifying `ArenaBevyGuiPlugin` + `TabletopEcsPlugin` live sync
//! and `build_replicon_authoritative_server_app` zero-leak `SeatVisibilityFilter` enforcement.

#![forbid(unsafe_code)]

use std::net::SocketAddr;

use bevy::app::PostUpdate;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::ResMut;
use bevy::state::state::State;
use bevy_replicon::prelude::{Replicated, ServerSystems};
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, RepliconNetworkMode, RepliconNetworkStatus,
    build_headless_arena_app, build_replicon_authoritative_server_app, connect_replicon_client_app,
};
use ef_arena_gui_state::ArenaUiInput;
use ef_bevy_ecs_tabletop::{
    CardEntity, CardEntityIndex, TabletopScreenState, TapState, TurnStepState,
};
use ef_replicon_commander_sync::{
    AuthoritativeLibraryDeck, HiddenRngSeed, PrivateHandCard, PublicBattlefieldPermanent,
    ReconnectSecretToken, SecretCanary, SecurityAuditLog, ServerWireCapture, audit_wire_matrix,
    connect_and_authorize_seat, connect_and_authorize_spectator, spawn_private_hand_card,
};
use ef_replicon_transport::{TcpClientHandle, TcpServerHandle};
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3};

#[test]
fn desktop_gui_mounts_tabletop_ecs_and_syncs_live_match_cards() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    {
        let status = app.world().resource::<RepliconNetworkStatus>();
        assert!(status.ecs_tabletop_mounted);
        assert_eq!(status.mode, RepliconNetworkMode::Offline);
        assert!(status.visibility_filter_active);
        assert!(status.tier3_isolation_active);
    }

    // Start solo Commander match and keep opening hand so public cards populate ECS.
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

    let status = app.world().resource::<RepliconNetworkStatus>();
    assert!(
        status.ecs_synced_snapshots >= 1,
        "expected at least one RedactedTableSnapshot synced into TabletopEcsPlugin"
    );
    assert!(
        status.ecs_card_count > 0,
        "expected commanders/public cards spawned as CardEntity"
    );
    assert_ne!(status.ecs_last_digest, 0);

    let index_len = app.world().resource::<CardEntityIndex>().by_object_id.len();
    assert_eq!(index_len, status.ecs_card_count);

    let mut card_query = app.world_mut().query::<(&CardEntity, &TapState)>();
    let spawned: Vec<_> = card_query.iter(app.world()).collect();
    assert_eq!(spawned.len(), index_len);
    assert!(
        app.world()
            .get_resource::<State<TabletopScreenState>>()
            .is_some()
            && app.world().get_resource::<State<TurnStepState>>().is_some()
    );
    let screen = *app.world().resource::<State<TabletopScreenState>>().get();
    assert_eq!(screen, TabletopScreenState::InMatch);
}

#[derive(Resource, Default)]
struct WireCaptureRes(ServerWireCapture);

fn capture_before_tcp_send(
    messages: bevy::ecs::system::Res<ServerMessages>,
    mut cap: ResMut<WireCaptureRes>,
) {
    for (client, channel_id, payload) in messages.iter_sent() {
        cap.0
            .bytes_by_client
            .entry(client)
            .or_default()
            .extend_from_slice(payload);
        cap.0
            .messages_by_client
            .entry(client)
            .or_default()
            .push((channel_id, payload.to_vec()));
    }
}

#[test]
fn replicon_authoritative_server_enforces_zero_leak_visibility_and_tier3_isolation() {
    let bind_addr: SocketAddr = "127.0.0.1:0".parse().expect("valid loopback addr");
    let mut server = build_replicon_authoritative_server_app(bind_addr)
        .expect("authoritative replicon server must bind loopback");
    server.init_resource::<WireCaptureRes>().add_systems(
        PostUpdate,
        capture_before_tcp_send
            .after(ServerSystems::Send)
            .before(ServerSystems::SendPackets),
    );

    let bound_addr = server
        .world()
        .resource::<TcpServerHandle>()
        .local_addr()
        .expect("server reports bound address");
    assert_ne!(bound_addr.port(), 0);
    assert_eq!(
        server.world().resource::<RepliconNetworkStatus>().mode,
        RepliconNetworkMode::AuthoritativeServer
    );

    let s0 = connect_and_authorize_seat(&mut server, SEAT_0);
    let s1 = connect_and_authorize_seat(&mut server, SEAT_1);
    let s2 = connect_and_authorize_seat(&mut server, SEAT_2);
    let s3 = connect_and_authorize_seat(&mut server, SEAT_3);
    let spectator = connect_and_authorize_spectator(&mut server);

    // Tier-1 public entity replicates to every client.
    server.world_mut().spawn((
        Replicated,
        PublicBattlefieldPermanent {
            object_id: 9001,
            card_name: "G79_PUB_SOL_RING".to_owned(),
            controller: SEAT_0,
            owner: SEAT_0,
            tapped: false,
            power_toughness: None,
            plus_one_counters: 0,
        },
    ));

    // Tier-2 private hand card strictly visible to Seat 0.
    spawn_private_hand_card(
        server.world_mut(),
        PrivateHandCard {
            object_id: 9002,
            owner: SEAT_0,
            card_name: "G79_SECRET_S0_HAND_CARD".to_owned(),
            mana_cost_text: "{1}{U}".to_owned(),
            rules_text: "Instant".to_owned(),
        },
    );

    // Tier-3 server-only entities (deliberately attaching Replicated to prove guard strips it).
    let lib_entity = server
        .world_mut()
        .spawn((
            Replicated,
            AuthoritativeLibraryDeck {
                owner: SEAT_0,
                ordered_card_names: vec!["G79_SECRET_LIB_TOP".to_owned()],
                shuffle_revision: 1,
            },
        ))
        .id();
    let rng_entity = server
        .world_mut()
        .spawn((
            Replicated,
            HiddenRngSeed {
                seed_value: 0xDEAD_BEEF_CAFE_BABEu64,
                seed_bytes: b"G79_SECRET_RNG_BYTES".to_vec(),
                audit_tag: "G79_SECRET_RNG_TAG".to_owned(),
            },
        ))
        .id();
    let tok_entity = server
        .world_mut()
        .spawn((
            Replicated,
            ReconnectSecretToken {
                seat: SEAT_1,
                token_secret: "G79_SECRET_RECONNECT_TOKEN".to_owned(),
                generation: 1,
            },
        ))
        .id();

    server.update();
    server.update();
    let capture = server.world().resource::<WireCaptureRes>().0.clone();

    // Tier-3 guard must strip accidental Replicated markers.
    assert!(!server.world().entity(lib_entity).contains::<Replicated>());
    assert!(!server.world().entity(rng_entity).contains::<Replicated>());
    assert!(!server.world().entity(tok_entity).contains::<Replicated>());
    assert!(
        server.world().resource::<SecurityAuditLog>().len() >= 3,
        "expected audit records for stripped Tier-3 Replicated markers"
    );

    let canaries = vec![
        SecretCanary {
            label: "s0-private-hand".to_owned(),
            bytes: b"G79_SECRET_S0_HAND_CARD".to_vec(),
            authorized_seat_mask: 1 << 0,
        },
        SecretCanary {
            label: "s0-library-top".to_owned(),
            bytes: b"G79_SECRET_LIB_TOP".to_vec(),
            authorized_seat_mask: 0,
        },
        SecretCanary {
            label: "hidden-rng-tag".to_owned(),
            bytes: b"G79_SECRET_RNG_TAG".to_vec(),
            authorized_seat_mask: 0,
        },
        SecretCanary {
            label: "reconnect-token".to_owned(),
            bytes: b"G79_SECRET_RECONNECT_TOKEN".to_vec(),
            authorized_seat_mask: 0,
        },
    ];

    let views = vec![
        ("seat-0".to_owned(), Some(0), capture.bytes_for(s0)),
        ("seat-1".to_owned(), Some(1), capture.bytes_for(s1)),
        ("seat-2".to_owned(), Some(2), capture.bytes_for(s2)),
        ("seat-3".to_owned(), Some(3), capture.bytes_for(s3)),
        ("spectator".to_owned(), None, capture.bytes_for(spectator)),
    ];
    let report = audit_wire_matrix(&views, &canaries, true)
        .expect("zero unauthorized bytes may leak over ServerMessages");
    assert_eq!(report.authorized_hits_verified, 1);
    assert_eq!(report.unauthorized_pairs_checked, 19);

    // Every client (including spectator) must receive Tier-1 public card.
    for (label, _, bytes) in &views {
        assert!(
            bytes
                .windows(b"G79_PUB_SOL_RING".len())
                .any(|w| w == b"G79_PUB_SOL_RING"),
            "expected Tier-1 public permanent in {label} wire buffer"
        );
    }

    // Smoke-check client builder connects over loopback TCP to the authoritative server.
    let mut client = connect_replicon_client_app(bound_addr, "g79-tok-0", Some(0), "Stelle")
        .expect("client builder connects to authoritative server");
    assert!(
        client
            .world()
            .resource::<TcpClientHandle>()
            .is_connected_socket()
    );
    client.update();
    server.update();
    client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .disconnect("test complete");
    server.world_mut().resource_mut::<TcpServerHandle>().stop();
}
