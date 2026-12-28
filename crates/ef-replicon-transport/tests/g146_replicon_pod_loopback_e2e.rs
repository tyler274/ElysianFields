#![forbid(unsafe_code)]

//! Live localhost loopback (`127.0.0.1:0`) 4-client `bevy_replicon` pod E2E tests
//! verifying auth token hygiene, per-seat targeted hidden-hand replication,
//! forged/wrong-seat reconnect rejection, and reconnect recovery with persistent
//! `NetworkId`.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_replicon_transport::{
    AuthPolicy, AuthTable, DEFAULT_MAX_FRAME_BYTES, EfRepliconTcpClientPlugin,
    EfRepliconTcpServerPlugin, SessionToken, TcpClientConfig, TcpClientHandle, TcpServerConfig,
    TcpServerHandle, private_zone_allowed_recipients_pure,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct PodPublicState {
    turn: u32,
    priority_seat: u8,
    closed_decklists: bool,
}

#[derive(Event, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct SeatPrivateHand {
    seat: u8,
    hand_secret: String,
    decklist_secret: String,
}

#[derive(Event, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct SeatCommand {
    op: String,
}

#[derive(Resource, Default, Debug)]
struct ReceivedHands(Vec<SeatPrivateHand>);

#[derive(Resource, Default, Debug)]
struct ReceivedCommands(Vec<(ClientId, SeatCommand)>);

fn register_protocol(app: &mut App) {
    app.replicate::<PodPublicState>()
        .add_server_event::<SeatPrivateHand>(Channel::Ordered)
        .make_event_independent::<SeatPrivateHand>()
        .add_client_event::<SeatCommand>(Channel::Ordered);
}

fn on_private_hand(ev: On<SeatPrivateHand>, mut inbox: ResMut<ReceivedHands>) {
    inbox.0.push(ev.event().clone());
}

fn on_seat_command(ev: On<FromClient<SeatCommand>>, mut inbox: ResMut<ReceivedCommands>) {
    inbox.0.push((ev.client_id, ev.event().message.clone()));
}

fn build_server_app(policy: AuthPolicy) -> (App, SocketAddr) {
    let mut cfg = TcpServerConfig::new("127.0.0.1:0".parse().expect("loopback"));
    cfg.auth_policy = policy;
    cfg.max_frame_bytes = DEFAULT_MAX_FRAME_BYTES;
    cfg.max_inbound_buffer_bytes = DEFAULT_MAX_FRAME_BYTES * 4;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        EfRepliconTcpServerPlugin::with_config(cfg),
    ));
    register_protocol(&mut app);
    app.init_resource::<ReceivedCommands>();
    app.add_observer(on_seat_command);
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
    app.init_resource::<ReceivedHands>();
    app.add_observer(on_private_hand);
    app.finish();
    app.cleanup();
    app
}

fn pump_until<F>(server: &mut App, clients: &mut [App], timeout: Duration, mut cond: F) -> bool
where
    F: FnMut(&mut App, &mut [App]) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        server.update();
        for client in clients.iter_mut() {
            client.update();
        }
        if cond(server, clients) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn session_token_rejects_non_ascii_c1_and_bidi_bytes() {
    assert!(SessionToken::parse("valid_Token-09").is_ok());
    assert!(SessionToken::parse("").is_err());
    assert!(SessionToken::parse("bad token").is_err());
    assert!(SessionToken::parse("tok\x00").is_err());
    assert!(SessionToken::parse("tok\x7f").is_err());
    assert!(SessionToken::parse("tok\u{0085}").is_err());
    assert!(SessionToken::parse("tok\u{200B}").is_err());
    assert!(SessionToken::parse("tok\u{202E}").is_err());
    assert!(SessionToken::parse("tok\u{FEFF}").is_err());
    // Verify private-zone mask allows only the owning seat.
    for seat in 0u8..4 {
        let mask = private_zone_allowed_recipients_pure(usize::from(seat), 0xFF);
        assert_eq!(mask, 1u8 << seat);
    }
}

#[test]
fn four_client_replicon_loopback_enforces_fog_of_war_priority_and_reconnect() {
    let policy = AuthPolicy::pre_shared(["tok-s0", "tok-s1", "tok-s2", "tok-s3"])
        .expect("valid pre-shared policy");
    let (mut server, addr) = build_server_app(policy);
    let mut clients: Vec<App> = (0..4).map(|_| build_client_app()).collect();

    for (idx, client) in clients.iter_mut().enumerate() {
        let mut handle = client.world_mut().resource_mut::<TcpClientHandle>();
        handle
            .connect(
                TcpClientConfig::new(addr),
                format!("tok-s{idx}"),
                Some(idx as u8),
                format!("Seat{idx}"),
            )
            .expect("connect client");
    }

    let all_connected = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(4),
        |s, cs| {
            let auth_count = s
                .world_mut()
                .query_filtered::<Entity, With<AuthorizedClient>>()
                .iter(s.world())
                .count();
            let client_count = cs
                .iter()
                .filter(|c| {
                    *c.world().resource::<State<ClientState>>().get() == ClientState::Connected
                })
                .count();
            auth_count == 4 && client_count == 4
        },
    );
    assert!(all_connected, "all 4 clients must connect and authorize");

    // Capture reconnect tokens and persistent NetworkIds for all 4 seats.
    let mut reconnect_tokens = Vec::with_capacity(4);
    let mut initial_network_ids = Vec::with_capacity(4);
    for (idx, client) in clients.iter().enumerate() {
        let handle = client.world().resource::<TcpClientHandle>();
        assert_eq!(handle.assigned_seat(), Some(idx as u8));
        reconnect_tokens.push(
            handle
                .reconnect_token()
                .expect("reconnect token issued")
                .to_owned(),
        );
        initial_network_ids.push(handle.assigned_network_id().expect("network id issued"));
    }

    // Replicate public pod state (Closed decklists) and deliver strictly per-seat
    // private hand/decklist triggers via SendTargets::Single.
    let pod_entity = server
        .world_mut()
        .spawn((
            Replicated,
            PodPublicState {
                turn: 1,
                priority_seat: 0,
                closed_decklists: true,
            },
        ))
        .id();

    for seat in 0u8..4 {
        let target = server
            .world()
            .resource::<AuthTable>()
            .binding_by_seat(seat)
            .expect("seat binding")
            .client_entity
            .expect("seat connected");
        server.world_mut().commands().server_trigger(ToClients {
            targets: SendTargets::Single(ClientId::Client(target)),
            message: SeatPrivateHand {
                seat,
                hand_secret: format!("HAND_SECRET_SEAT_{seat}"),
                decklist_secret: format!("DECK_SECRET_SEAT_{seat}"),
            },
        });
    }

    let synced_hands = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(4),
        |_, cs| {
            cs.iter_mut().enumerate().all(|(seat, c)| {
                let has_public = c
                    .world_mut()
                    .query::<&PodPublicState>()
                    .iter(c.world())
                    .any(|st| st.turn == 1 && st.priority_seat == 0 && st.closed_decklists);
                let hands = &c.world().resource::<ReceivedHands>().0;
                has_public && hands.len() == 1 && hands[0].seat == seat as u8
            })
        },
    );
    assert!(
        synced_hands,
        "all 4 seats must receive public state + own hand"
    );

    // Verify strict zero cross-seat hand/decklist leakage.
    for (viewer, client) in clients.iter().enumerate() {
        let hands = &client.world().resource::<ReceivedHands>().0;
        assert_eq!(hands.len(), 1);
        assert_eq!(hands[0].hand_secret, format!("HAND_SECRET_SEAT_{viewer}"));
        assert_eq!(
            hands[0].decklist_secret,
            format!("DECK_SECRET_SEAT_{viewer}")
        );
        for other in 0..4 {
            if other != viewer {
                assert!(
                    !hands
                        .iter()
                        .any(|h| h.hand_secret == format!("HAND_SECRET_SEAT_{other}"))
                );
                assert!(
                    !hands
                        .iter()
                        .any(|h| h.decklist_secret == format!("DECK_SECRET_SEAT_{other}"))
                );
            }
        }
    }

    // Drive priority pass 0 -> 1 -> 2 -> 3 -> turn 2 across all 4 live seats.
    for step in 0u8..4 {
        clients[usize::from(step)]
            .world_mut()
            .commands()
            .client_trigger(SeatCommand {
                op: "pass_priority".to_owned(),
            });
        let expected_cmds = usize::from(step) + 1;
        let got_cmd = pump_until(&mut server, &mut clients, Duration::from_secs(3), |s, _| {
            s.world().resource::<ReceivedCommands>().0.len() >= expected_cmds
        });
        assert!(
            got_cmd,
            "server must receive pass_priority from seat {step}"
        );

        let next_turn = if step == 3 { 2 } else { 1 };
        let next_priority = (step + 1) % 4;
        let mut ent = server.world_mut().entity_mut(pod_entity);
        let mut st = ent.get_mut::<PodPublicState>().expect("public state");
        st.turn = next_turn;
        st.priority_seat = next_priority;
    }

    let advanced = pump_until(
        &mut server,
        &mut clients,
        Duration::from_secs(3),
        |_, cs| {
            cs.iter_mut().all(|c| {
                c.world_mut()
                    .query::<&PodPublicState>()
                    .iter(c.world())
                    .any(|st| st.turn == 2 && st.priority_seat == 0)
            })
        },
    );
    assert!(advanced, "all 4 clients must observe turn 2 priority 0");

    // Disconnect seat 2 and verify forged and active-other-seat reconnect tokens fail closed.
    clients[2]
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .disconnect("simulate drop");
    let seat2_dropped = pump_until(&mut server, &mut clients, Duration::from_secs(3), |s, _| {
        s.world()
            .resource::<AuthTable>()
            .binding_by_seat(2)
            .is_some_and(|b| !b.connected)
    });
    assert!(seat2_dropped, "seat 2 disconnect must propagate to server");

    let mut attacker = build_client_app();
    attacker
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .reconnect(TcpClientConfig::new(addr), reconnect_tokens[1].clone())
        .expect("send wrong-seat token");
    let wrong_rejected = pump_until(
        &mut server,
        std::slice::from_mut(&mut attacker),
        Duration::from_secs(2),
        |_, cs| {
            *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Disconnected
                && cs[0]
                    .world()
                    .resource::<TcpClientHandle>()
                    .assigned_seat()
                    .is_none()
        },
    );
    assert!(
        wrong_rejected,
        "replaying still-connected seat 1 token must be rejected"
    );

    let mut forged = build_client_app();
    forged
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .reconnect(TcpClientConfig::new(addr), "rt_2_forged0000000000000000")
        .expect("send forged token");
    let forged_rejected = pump_until(
        &mut server,
        std::slice::from_mut(&mut forged),
        Duration::from_secs(2),
        |_, cs| {
            *cs[0].world().resource::<State<ClientState>>().get() == ClientState::Disconnected
                && cs[0]
                    .world()
                    .resource::<TcpClientHandle>()
                    .assigned_seat()
                    .is_none()
        },
    );
    assert!(forged_rejected, "forged reconnect token must be rejected");

    // Valid reconnect restores seat 2 with the exact same persistent NetworkId.
    let mut seat2_re = build_client_app();
    seat2_re
        .world_mut()
        .resource_mut::<TcpClientHandle>()
        .reconnect(TcpClientConfig::new(addr), reconnect_tokens[2].clone())
        .expect("send valid seat 2 reconnect");
    let reconnected = pump_until(
        &mut server,
        std::slice::from_mut(&mut seat2_re),
        Duration::from_secs(3),
        |s, cs| {
            let server_ok = s
                .world()
                .resource::<AuthTable>()
                .binding_by_seat(2)
                .is_some_and(|b| b.connected && b.network_id.get() == initial_network_ids[2]);
            let client_ok = *cs[0].world().resource::<State<ClientState>>().get()
                == ClientState::Connected
                && cs[0].world().resource::<TcpClientHandle>().assigned_seat() == Some(2);
            server_ok && client_ok
        },
    );
    assert!(
        reconnected,
        "seat 2 valid reconnect must preserve NetworkId"
    );
    assert_eq!(
        seat2_re
            .world()
            .resource::<TcpClientHandle>()
            .assigned_network_id(),
        Some(initial_network_ids[2])
    );

    // Re-deliver seat 2's private hand and ensure no opponent secrets leak.
    let target2 = server
        .world()
        .resource::<AuthTable>()
        .binding_by_seat(2)
        .expect("seat 2 binding")
        .client_entity
        .expect("seat 2 connected");
    server.world_mut().commands().server_trigger(ToClients {
        targets: SendTargets::Single(ClientId::Client(target2)),
        message: SeatPrivateHand {
            seat: 2,
            hand_secret: "HAND_SECRET_SEAT_2".to_owned(),
            decklist_secret: "DECK_SECRET_SEAT_2".to_owned(),
        },
    });
    let restored_hand = pump_until(
        &mut server,
        std::slice::from_mut(&mut seat2_re),
        Duration::from_secs(3),
        |_, cs| cs[0].world().resource::<ReceivedHands>().0.len() == 1,
    );
    assert!(restored_hand, "reconnected seat 2 must receive own hand");
    let h = &seat2_re.world().resource::<ReceivedHands>().0[0];
    assert_eq!(h.seat, 2);
    assert_eq!(h.hand_secret, "HAND_SECRET_SEAT_2");
    assert_eq!(h.decklist_secret, "DECK_SECRET_SEAT_2");
}
