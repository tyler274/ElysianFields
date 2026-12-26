//! Real loopback TCP and WebSocket-adapter Bevy `App::new()` integration tests
//! verifying 4-client auth, `bevy_replicon 0.45.11` replication, client events,
//! malformed/oversized/spoofed frame rejection, disconnect, and reconnect.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_commander_tcp_net::{CHANNEL_SYNC, FRAME_MAGIC, PROTOCOL_VERSION, SERVER_SEAT_ID};
use ef_replicon_transport::{
    AuthPolicy, ClientTransportEvent, ControlMessage, DEFAULT_MAX_FRAME_BYTES,
    EfRepliconTcpClientPlugin, EfRepliconTcpServerPlugin, LoopbackWsServerTransport,
    RepliconEnvelope, ServerTransportEvent, TcpClientConfig, TcpClientHandle, TcpServerConfig,
    TcpServerHandle, TransportStats, decode_envelope_frame, encode_control_frame,
    encode_data_frame, try_pop_envelope,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct TableSnapshot {
    turn: u32,
    active_seat: u8,
    pot: u32,
}

#[derive(Event, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct PlayerAction {
    seat: u8,
    choice: u32,
}

#[derive(Event, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct ServerNotice {
    code: u32,
}

#[derive(Resource, Default, Debug)]
struct ReceivedActions(Vec<(ClientId, PlayerAction)>);

#[derive(Resource, Default, Debug)]
struct ReceivedNotices(Vec<ServerNotice>);

fn register_protocol(app: &mut App) {
    app.replicate::<TableSnapshot>()
        .add_client_event::<PlayerAction>(Channel::Ordered)
        .add_server_event::<ServerNotice>(Channel::Ordered)
        .make_event_independent::<ServerNotice>();
}

fn on_player_action(ev: On<FromClient<PlayerAction>>, mut received: ResMut<ReceivedActions>) {
    received.0.push((ev.client_id, ev.event().message.clone()));
}

fn on_server_notice(ev: On<ServerNotice>, mut notices: ResMut<ReceivedNotices>) {
    notices.0.push(ev.event().clone());
}

fn build_server_app(policy: AuthPolicy, max_frame_bytes: usize) -> (App, SocketAddr) {
    let mut cfg = TcpServerConfig::new("127.0.0.1:0".parse().expect("loopback"));
    cfg.auth_policy = policy;
    cfg.max_frame_bytes = max_frame_bytes;
    cfg.max_inbound_buffer_bytes = max_frame_bytes.max(4096) * 4;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        EfRepliconTcpServerPlugin::with_config(cfg),
    ));
    register_protocol(&mut app);
    app.init_resource::<ReceivedActions>();
    app.add_observer(on_player_action);
    app.finish();
    app.cleanup();

    let addr = app
        .world()
        .resource::<TcpServerHandle>()
        .local_addr()
        .expect("server bound");
    (app, addr)
}

fn build_client_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        EfRepliconTcpClientPlugin::new(),
    ));
    register_protocol(&mut app);
    app.init_resource::<ReceivedNotices>();
    app.add_observer(on_server_notice);
    app.finish();
    app.cleanup();
    app
}

fn pump_all(server: &mut App, clients: &mut [App], ticks: usize) {
    for _ in 0..ticks {
        server.update();
        for c in clients.iter_mut() {
            c.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn pump_until<F>(server: &mut App, clients: &mut [App], timeout: Duration, mut cond: F) -> bool
where
    F: FnMut(&mut App, &mut [App]) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        server.update();
        for c in clients.iter_mut() {
            c.update();
        }
        if cond(server, clients) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn read_available(stream: &mut TcpStream, buf: &mut Vec<u8>) {
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }
}

fn read_one_control(
    server: &mut App,
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
) -> Option<ControlMessage> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        server.update();
        read_available(stream, buf);
        match try_pop_envelope(buf, DEFAULT_MAX_FRAME_BYTES, 8) {
            Ok(Some(frame)) => {
                if let RepliconEnvelope::Control(msg) = frame.envelope {
                    return Some(msg);
                }
            }
            Ok(None) => {}
            Err(_) => return None,
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

#[test]
fn four_clients_connect_auth_replicate_state_and_send_events() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut clients: Vec<App> = (0..4).map(|_| build_client_app()).collect();

    for (idx, client) in clients.iter_mut().enumerate() {
        let mut handle = client.world_mut().resource_mut::<TcpClientHandle>();
        handle
            .connect(
                TcpClientConfig::new(addr),
                format!("seat-token-{idx}"),
                Some(idx as u8),
                format!("Player-{idx}"),
            )
            .expect("connect");
    }

    let all_authorized = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| {
            let auth_count = s
                .world_mut()
                .query_filtered::<Entity, With<AuthorizedClient>>()
                .iter(s.world())
                .count();
            let connected_clients = cs
                .iter()
                .filter(|c| {
                    *c.world().resource::<State<ClientState>>().get() == ClientState::Connected
                })
                .count();
            auth_count == 4 && connected_clients == 4
        },
    );
    assert!(all_authorized, "all 4 clients must connect and authorize");

    // Verify server assigned seats 0..4.
    for (idx, c) in clients.iter().enumerate() {
        let handle = c.world().resource::<TcpClientHandle>();
        assert_eq!(handle.assigned_seat(), Some(idx as u8));
        assert!(handle.assigned_network_id().is_some());
    }

    // Spawn replicated entity on server and confirm all 4 clients receive it over TCP.
    let table_entity = server
        .world_mut()
        .spawn((
            Replicated,
            TableSnapshot {
                turn: 7,
                active_seat: 2,
                pot: 420,
            },
        ))
        .id();

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut synced = false;
    while Instant::now() < deadline {
        pump_all(&mut server, &mut clients, 1);
        synced = clients.iter_mut().all(|c| {
            let world = c.world_mut();
            world
                .query::<&TableSnapshot>()
                .iter(world)
                .any(|snap| snap.turn == 7 && snap.active_seat == 2 && snap.pot == 420)
        });
        if synced {
            break;
        }
    }
    assert!(synced, "all 4 clients must receive initial TableSnapshot");

    // Mutate component on server and confirm mutation propagates to all 4 clients.
    server
        .world_mut()
        .entity_mut(table_entity)
        .get_mut::<TableSnapshot>()
        .expect("snap")
        .pot = 900;

    let mut mutated = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        pump_all(&mut server, &mut clients, 1);
        mutated = clients.iter_mut().all(|c| {
            let world = c.world_mut();
            world
                .query::<&TableSnapshot>()
                .iter(world)
                .any(|snap| snap.turn == 7 && snap.pot == 900)
        });
        if mutated {
            break;
        }
    }
    assert!(mutated, "all 4 clients must receive mutated TableSnapshot");

    // Each client sends a client-to-server event over TCP.
    for (idx, c) in clients.iter_mut().enumerate() {
        c.world_mut().commands().client_trigger(PlayerAction {
            seat: idx as u8,
            choice: 100 + idx as u32,
        });
        c.world_mut().flush();
    }

    let got_events = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, _cs| s.world().resource::<ReceivedActions>().0.len() == 4,
    );
    assert!(got_events, "server must receive all 4 PlayerAction events");

    let actions = &server.world().resource::<ReceivedActions>().0;
    for seat in 0u8..4 {
        assert!(actions.iter().any(|(cid, act)| cid.entity().is_some()
            && act.seat == seat
            && act.choice == 100 + u32::from(seat)));
    }

    let s_stats = server.world().resource::<TransportStats>();
    assert_eq!(s_stats.auth_accepts, 4);
    assert_eq!(s_stats.active_clients, 4);
    assert!(s_stats.replicon_messages_sent >= 4);
    assert!(s_stats.replicon_messages_received >= 4);
    assert_ne!(s_stats.rolling_digest, TransportStats::new().rolling_digest);
}

#[test]
fn preshared_policy_rejects_unknown_and_duplicate_tokens() {
    let policy = AuthPolicy::pre_shared(["valid-a", "valid-b"]).expect("policy");
    let (mut server, addr) = build_server_app(policy, DEFAULT_MAX_FRAME_BYTES);
    let mut c_ok = build_client_app();
    let mut c_bad = build_client_app();

    c_ok.world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(TcpClientConfig::new(addr), "valid-a", None, "Good")
        .expect("ok connect");
    c_bad
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(TcpClientConfig::new(addr), "forged-token", None, "Bad")
        .expect("bad connect");

    let mut clients = vec![c_ok, c_bad];
    let ok_authed = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(2),
        |s, _cs| {
            s.world().resource::<TransportStats>().auth_accepts == 1
                && s.world().resource::<TransportStats>().auth_rejects >= 1
        },
    );
    assert!(ok_authed);

    // Duplicate token from a third client must be rejected while valid-a stays live.
    let mut stream = TcpStream::connect(addr).expect("raw dup");
    stream.set_nonblocking(true).expect("nb");
    let dup_hello = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "valid-a".to_owned(),
            requested_seat: None,
            client_label: "Dup".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("dup hello");
    stream.write_all(&dup_hello).expect("write");

    let mut rbuf = Vec::new();
    let reply = read_one_control(&mut server, &mut stream, &mut rbuf);
    assert!(matches!(reply, Some(ControlMessage::AuthRejected { .. })));

    let stats = server.world().resource::<TransportStats>();
    assert_eq!(stats.auth_accepts, 1);
    assert!(stats.auth_rejects >= 2);
    assert_eq!(stats.active_clients, 1);
}

#[test]
fn malformed_oversized_and_unauth_data_frames_rejected_without_crash() {
    let max_frame = 256;
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, max_frame);
    let mut good_client = build_client_app();
    good_client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(
            TcpClientConfig {
                max_frame_bytes: max_frame,
                max_inbound_buffer_bytes: max_frame * 4,
                ..TcpClientConfig::new(addr)
            },
            "good-tok",
            None,
            "Good",
        )
        .expect("connect");

    // 1. Bad magic.
    let mut s1 = TcpStream::connect(addr).expect("s1");
    s1.write_all(b"NOPEgarbage_bytes_here_01234567890123456789")
        .expect("w1");

    // 2. Corrupted checksum.
    let mut s2 = TcpStream::connect(addr).expect("s2");
    let mut bad_crc = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::Ping { nonce: 5 },
        max_frame,
    )
    .expect("crc");
    let tail = bad_crc.len() - 1;
    bad_crc[tail] ^= 0xAA;
    s2.write_all(&bad_crc).expect("w2");

    // 3. Oversized frame header declaration.
    let mut s3 = TcpStream::connect(addr).expect("s3");
    let mut over = vec![0u8; 28];
    over[0..4].copy_from_slice(&FRAME_MAGIC);
    over[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    over[6] = SERVER_SEAT_ID;
    over[7] = CHANNEL_SYNC;
    over[24..28].copy_from_slice(&((max_frame + 64) as u32).to_le_bytes());
    s3.write_all(&over).expect("w3");

    // 4. Unauthenticated data frame.
    let mut s4 = TcpStream::connect(addr).expect("s4");
    let unauth_data = encode_data_frame(0, 1, 0, 0, &[1, 2, 3], max_frame).expect("unauth");
    s4.write_all(&unauth_data).expect("w4");

    let mut clients = vec![good_client];
    let ok = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| {
            let st = s.world().resource::<TransportStats>();
            st.malformed_frames_rejected >= 2
                && st.oversized_frames_rejected >= 1
                && st.spoofed_frames_rejected >= 1
                && *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Connected
        },
    );
    assert!(
        ok,
        "server must reject bad peers and keep good client connected"
    );
}

#[test]
fn spoofed_seat_id_on_authenticated_tcp_connection_disconnected() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_nonblocking(true).expect("nb");

    let hello = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "spoofer-tok".to_owned(),
            requested_seat: Some(0),
            client_label: "Spoofer".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("hello");
    stream.write_all(&hello).expect("write");

    let mut rbuf = Vec::new();
    let accepted = read_one_control(&mut server, &mut stream, &mut rbuf);
    assert!(matches!(
        accepted,
        Some(ControlMessage::AuthAccepted { seat: 0, .. })
    ));

    // Claim seat 1 despite server-authoritative binding to seat 0.
    let spoofed =
        encode_data_frame(1, 2, 1, 0, &[0xDE, 0xAD], DEFAULT_MAX_FRAME_BYTES).expect("spoofed");
    stream.write_all(&spoofed).expect("write spoofed");

    let bye = read_one_control(&mut server, &mut stream, &mut rbuf);
    assert!(matches!(bye, Some(ControlMessage::Bye { .. })));

    let stats = server.world().resource::<TransportStats>();
    assert!(stats.spoofed_frames_rejected >= 1);
    assert_eq!(stats.active_clients, 0);
}

#[test]
fn channel_oob_frame_from_client_rejected_without_crash() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_nonblocking(true).expect("nb");

    let hello = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "oob-tok".to_owned(),
            requested_seat: Some(0),
            client_label: "Oob".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("hello");
    stream.write_all(&hello).expect("write");
    let mut rbuf = Vec::new();
    assert!(matches!(
        read_one_control(&mut server, &mut stream, &mut rbuf),
        Some(ControlMessage::AuthAccepted { seat: 0, .. })
    ));

    let oob = encode_data_frame(0, 2, 1, 99, &[1, 2, 3], DEFAULT_MAX_FRAME_BYTES).expect("oob");
    stream.write_all(&oob).expect("write oob");
    let bye = read_one_control(&mut server, &mut stream, &mut rbuf);
    assert!(matches!(bye, Some(ControlMessage::Bye { .. })));

    let stats = server.world().resource::<TransportStats>();
    assert!(stats.channel_oob_rejected >= 1);
}

#[test]
fn disconnect_and_reconnect_restores_seat_and_resumes_replication() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut client = build_client_app();
    client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(
            TcpClientConfig::new(addr),
            "reconn-tok",
            Some(2),
            "Dan Heng",
        )
        .expect("connect");

    let mut clients = vec![client];
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| s.world().resource::<TransportStats>().active_clients == 1
            && *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Connected
            && s.world_mut()
                .query_filtered::<Entity, With<AuthorizedClient>>()
                .iter(s.world())
                .count()
                == 1
    ));

    let orig_seat = clients[0]
        .world()
        .resource::<TcpClientHandle>()
        .assigned_seat()
        .expect("seat");
    let orig_net_id = clients[0]
        .world()
        .resource::<TcpClientHandle>()
        .assigned_network_id()
        .expect("net_id");
    let reconnect_token = clients[0]
        .world()
        .resource::<TcpClientHandle>()
        .reconnect_token()
        .expect("rt")
        .to_owned();

    // Attacker tries to hijack while seat is active.
    let mut attacker = TcpStream::connect(addr).expect("attacker");
    attacker.set_nonblocking(true).expect("nb");
    let hijack = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::Reconnect {
            reconnect_token: reconnect_token.clone(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("hijack");
    attacker.write_all(&hijack).expect("write");
    let mut abuf = Vec::new();
    assert!(matches!(
        read_one_control(&mut server, &mut attacker, &mut abuf),
        Some(ControlMessage::AuthRejected { .. })
    ));

    // Clean disconnect by rightful owner.
    clients[0]
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .disconnect("network blip");
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(2),
        |s, cs| s.world().resource::<TransportStats>().active_clients == 0
            && *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Disconnected
    ));

    // Reconnect using issued reconnect_token.
    clients[0]
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .reconnect(TcpClientConfig::new(addr), reconnect_token)
        .expect("reconnect");
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| s.world().resource::<TransportStats>().reconnects == 1
            && s.world().resource::<TransportStats>().active_clients == 1
            && *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Connected
            && s.world_mut()
                .query_filtered::<Entity, With<AuthorizedClient>>()
                .iter(s.world())
                .count()
                == 1
    ));

    assert_eq!(
        clients[0]
            .world()
            .resource::<TcpClientHandle>()
            .assigned_seat(),
        Some(orig_seat)
    );
    assert_eq!(
        clients[0]
            .world()
            .resource::<TcpClientHandle>()
            .assigned_network_id(),
        Some(orig_net_id)
    );

    // Server spawns a fresh replicated entity after reconnect and verifies delivery.
    server.world_mut().spawn((
        Replicated,
        TableSnapshot {
            turn: 12,
            active_seat: orig_seat,
            pot: 1234,
        },
    ));
    let mut got_after = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        pump_all(&mut server, &mut clients, 1);
        let world = clients[0].world_mut();
        if world
            .query::<&TableSnapshot>()
            .iter(world)
            .any(|s| s.turn == 12 && s.pot == 1234)
        {
            got_after = true;
            break;
        }
    }
    assert!(got_after, "reconnected client must resume receiving state");
}

#[test]
fn ping_pong_keepalive_over_real_tcp() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut client = build_client_app();
    client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(TcpClientConfig::new(addr), "ping-tok", None, "Pinger")
        .expect("connect");

    let mut clients = vec![client];
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(2),
        |_s, cs| *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Connected
    ));

    clients[0]
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .send_ping(0xCAFE_BABE)
        .expect("ping");

    let mut saw_pong = false;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        pump_all(&mut server, &mut clients, 1);
        let world = clients[0].world_mut();
        if let Some(mut msgs) = world.get_resource_mut::<Messages<ClientTransportEvent>>() {
            for ev in msgs.drain() {
                if ev == (ClientTransportEvent::Pong { nonce: 0xCAFE_BABE }) {
                    saw_pong = true;
                }
            }
        }
        if saw_pong {
            break;
        }
    }
    assert!(saw_pong, "client must receive echoed Pong nonce");
}

#[test]
fn mixed_tcp_and_ws_adapter_crossplay_share_server_auth_table() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let ws_transport = LoopbackWsServerTransport::new();
    let ws_peer = ws_transport.connect_peer();
    server
        .world_mut()
        .resource_mut::<TcpServerHandle>()
        .attach_ws_transport(Box::new(ws_transport));

    let mut tcp_client = build_client_app();
    tcp_client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(TcpClientConfig::new(addr), "tcp-seat", Some(0), "NativeTcp")
        .expect("tcp connect");

    let ws_hello = encode_control_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &ControlMessage::AuthHello {
            token: "ws-seat".to_owned(),
            requested_seat: Some(1),
            client_label: "BrowserWs".to_owned(),
        },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("ws hello");
    ws_peer.send_binary(ws_hello).expect("ws send");

    let mut clients = vec![tcp_client];
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, _cs| s.world().resource::<TransportStats>().active_clients == 2
    ));

    let ws_replies = ws_peer.drain_inbound();
    let accepted = ws_replies.iter().any(|raw| {
        matches!(
            decode_envelope_frame(raw, DEFAULT_MAX_FRAME_BYTES, 8).map(|d| d.envelope),
            Ok(RepliconEnvelope::Control(ControlMessage::AuthAccepted {
                seat: 1,
                ..
            }))
        )
    });
    assert!(accepted, "WS peer must receive AuthAccepted for seat 1");

    ws_peer.disconnect("tab closed");
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(2),
        |s, _cs| s.world().resource::<TransportStats>().active_clients == 1
    ));

    // Verify ServerTransportEvent was emitted.
    let world = server.world_mut();
    let evs: Vec<_> = world
        .resource_mut::<Messages<ServerTransportEvent>>()
        .drain()
        .collect();
    assert!(!evs.is_empty());
}

#[test]
fn server_disconnect_request_flushes_notice_before_closing_client() {
    let (mut server, addr) = build_server_app(AuthPolicy::OpenUnique, DEFAULT_MAX_FRAME_BYTES);
    let mut client = build_client_app();
    client
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(TcpClientConfig::new(addr), "notice-tok", None, "Himeko")
        .expect("connect");

    let mut clients = vec![client];
    assert!(pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Connected
            && s.world_mut()
                .query_filtered::<Entity, With<AuthorizedClient>>()
                .iter(s.world())
                .count()
                == 1
    ));

    let target_entity = server
        .world_mut()
        .query_filtered::<Entity, With<ConnectedClient>>()
        .single(server.world())
        .expect("one client");

    server.world_mut().commands().server_trigger(ToClients {
        targets: SendTargets::Single(ClientId::Client(target_entity)),
        message: ServerNotice { code: 42 },
    });
    server
        .world_mut()
        .resource_mut::<Messages<DisconnectRequest>>()
        .write(DisconnectRequest {
            client: target_entity,
        });

    let got_notice_and_disconnected = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |s, cs| {
            let saw_notice = cs[0]
                .world()
                .resource::<ReceivedNotices>()
                .0
                .contains(&ServerNotice { code: 42 });
            let active = s.world().resource::<TransportStats>().active_clients;
            saw_notice && active == 0
        },
    );
    assert!(
        got_notice_and_disconnected,
        "client must receive flushed ServerNotice before DisconnectRequest closes socket"
    );
}
