#![forbid(unsafe_code)]
//! Loopback TCP 4-player precon combat/stack command handling, turn/phase sync,
//! spectator/hidden-zone redaction, and clean CR 800.4a concession E2E tests for
//! `ef-commander-dedicated-server`.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedClientMsg, DedicatedCommanderServer, DedicatedServerClient,
    DedicatedServerMsg, RoomId, SpectatorTableSnapshot,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_format_ruleset_engine::FormatId;
use ef_mtg_rules::{CardKind, CombatStep, Phase};

const TEST_TIMEOUT: Duration = Duration::from_secs(5);

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, label: &str, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50)) {
            if let Some(val) = pred(msg.clone()) {
                return val;
            }
            seen.push(format!("{msg:?}"));
        }
    }
    panic!("timed out waiting for {label}; seen: {seen:?}");
}

fn drain_player_snapshot(client: &mut DedicatedServerClient) -> Option<RedactedTableSnapshot> {
    let mut latest = None;
    while let Some(msg) = client.recv_timeout(Duration::from_millis(40)) {
        if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
        | DedicatedServerMsg::MatchStarted { snapshot, .. } = msg
        {
            latest = Some(snapshot);
        }
    }
    latest
}

fn drain_spectator_snapshot(client: &mut DedicatedServerClient) -> Option<SpectatorTableSnapshot> {
    let mut latest = None;
    while let Some(msg) = client.recv_timeout(Duration::from_millis(40)) {
        if let DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
        | DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } = msg
        {
            latest = Some(snapshot);
        }
    }
    latest
}

fn hand_ids(snap: &RedactedTableSnapshot) -> BTreeSet<u64> {
    snap.viewer_hand.iter().map(|c| c.object_id.0).collect()
}

fn seat_index_of_priority(snap: &RedactedTableSnapshot) -> Option<usize> {
    let target = snap.priority_player?;
    snap.seats.iter().position(|s| s.player == target)
}

fn assert_sync_and_redaction(
    players: &[RedactedTableSnapshot; 4],
    spectator: &SpectatorTableSnapshot,
) {
    let hands: Vec<BTreeSet<u64>> = players.iter().map(hand_ids).collect();
    for i in 0..4 {
        for j in (i + 1)..4 {
            assert!(hands[i].is_disjoint(&hands[j]));
        }
    }
    let mut spec_ids = BTreeSet::new();
    for card in &spectator.exile_zone {
        spec_ids.insert(card.card.object_id.0);
    }
    for seat in &spectator.seats {
        for card in seat
            .battlefield
            .iter()
            .chain(seat.graveyard.iter())
            .chain(seat.command_zone.iter())
        {
            spec_ids.insert(card.card.object_id.0);
        }
    }
    for (idx, hand) in hands.iter().enumerate() {
        assert!(
            hand.is_disjoint(&spec_ids),
            "spectator leaked seat {idx} hand IDs"
        );
    }
    for (idx, snap) in players.iter().enumerate() {
        assert_eq!(snap.turn_number, spectator.turn_number, "seat {idx} turn");
        assert_eq!(snap.phase, spectator.phase, "seat {idx} phase");
        assert_eq!(
            snap.active_player, spectator.active_player,
            "seat {idx} active"
        );
        assert_eq!(
            snap.priority_player, spectator.priority_player,
            "seat {idx} priority"
        );
    }
}

#[test]
fn dedicated_server_4p_precon_combat_sync_and_spectator_redaction() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    let mut clients: Vec<DedicatedServerClient> = (0..4)
        .map(|_| DedicatedServerClient::connect(addr).expect("connect player"))
        .collect();
    let mut spectator = DedicatedServerClient::connect(addr).expect("connect spectator");

    clients[0]
        .send(DedicatedClientMsg::CreateRoom(CreateRoomRequest {
            name: "G147 Dedicated Precon Pod".to_owned(),
            format: FormatId::Commander,
            max_seats: 4,
            password: None,
            allow_spectators: true,
            chess_clock_secs: 0,
            creator_name: "Seat0".to_owned(),
            deck_id: DeckId::AstralExpress,
            submitted_deck: None,
            seed: Some(202614799),
        }))
        .expect("create room");
    let room_id: RoomId = wait_for(&mut clients[0], "RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    for (idx, deck_id) in [
        DeckId::BelobogCitadel,
        DeckId::XianzhouLuofu,
        DeckId::PenaconyReverie,
    ]
    .into_iter()
    .enumerate()
    {
        let seat_idx = idx + 1;
        clients[seat_idx]
            .send(DedicatedClientMsg::JoinRoom {
                room_id: room_id.clone(),
                player_name: format!("Seat{seat_idx}"),
                password: None,
                deck_id,
                submitted_deck: None,
            })
            .expect("join room");
        wait_for(&mut clients[seat_idx], "JoinedRoom", |msg| match msg {
            DedicatedServerMsg::JoinedRoom { seat, .. } if usize::from(seat) == seat_idx => {
                Some(())
            }
            _ => None,
        });
    }

    spectator
        .send(DedicatedClientMsg::SpectateRoom {
            room_id: room_id.clone(),
            spectator_name: "Ref".to_owned(),
        })
        .expect("spectate");
    wait_for(&mut spectator, "SpectatingRoom", |msg| match msg {
        DedicatedServerMsg::SpectatingRoom { room_id: r, .. } if r == room_id => Some(()),
        _ => None,
    });

    for cli in &mut clients {
        cli.send(DedicatedClientMsg::SetAutoPassNoMoves { enabled: false })
            .expect("disable autopass");
        cli.send(DedicatedClientMsg::SetReady { ready: true })
            .expect("set ready");
    }
    wait_for(&mut clients[0], "all ready", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            (lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)).then_some(())
        }
        _ => None,
    });

    clients[0]
        .send(DedicatedClientMsg::StartMatch)
        .expect("start match");
    let mut started = Vec::with_capacity(4);
    for (seat_idx, cli) in clients.iter_mut().enumerate() {
        let snap = wait_for(cli, "MatchStarted", |msg| match msg {
            DedicatedServerMsg::MatchStarted { seat, snapshot, .. }
                if usize::from(seat) == seat_idx =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        started.push(snap);
    }
    let mut latest: [RedactedTableSnapshot; 4] = started.try_into().expect("4 snapshots");
    let mut latest_spec = wait_for(&mut spectator, "SpectatorMatchStarted", |msg| match msg {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_sync_and_redaction(&latest, &latest_spec);

    // Keep hands -> ActiveGame.
    for cli in &mut clients {
        cli.send(DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        })
        .expect("keep hand");
    }
    for (idx, cli) in clients.iter_mut().enumerate() {
        latest[idx] = wait_for(cli, "ActiveGame", |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.session_phase == SessionPhase::ActiveGame =>
            {
                Some(snapshot)
            }
            _ => None,
        });
    }
    latest_spec = wait_for(&mut spectator, "ActiveGame spec", |msg| match msg {
        DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_sync_and_redaction(&latest, &latest_spec);

    let active_idx = seat_index_of_priority(&latest[0]).expect("priority holder");
    let other_idx = (active_idx + 1) % 4;
    clients[other_idx]
        .send(DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::DeclareAttackers {
                declarations: Vec::new(),
            },
        })
        .expect("out of turn atk");
    let _ = wait_for(&mut clients[other_idx], "reject", |msg| match msg {
        DedicatedServerMsg::CommandRejected { reason } => Some(reason),
        _ => None,
    });

    if let Some(land) = latest[active_idx]
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
        .cloned()
    {
        clients[active_idx]
            .send(DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::PlayLand {
                    object_id: land.object_id,
                },
            })
            .expect("play land");
        latest[active_idx] = wait_for(&mut clients[active_idx], "land in play", |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot
                    .seats
                    .iter()
                    .flat_map(|s| &s.battlefield)
                    .any(|c| c.object_id == land.object_id) =>
            {
                Some(snapshot)
            }
            _ => None,
        });
    }

    // Advance priority into DeclareAttackers.
    let mut reached_combat = false;
    for _ in 0..16 {
        if latest[0].phase == Phase::Combat(CombatStep::DeclareAttackers) {
            reached_combat = true;
            break;
        }
        let holder = seat_index_of_priority(&latest[0]).expect("holder");
        let prev_phase = latest[0].phase;
        let prev_prio = latest[0].priority_player;
        clients[holder]
            .send(DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::PassPriority,
            })
            .expect("pass");
        latest[0] = wait_for(&mut clients[0], "advance", |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.phase != prev_phase || snapshot.priority_player != prev_prio =>
            {
                Some(snapshot)
            }
            _ => None,
        });
    }
    assert!(reached_combat, "must reach DeclareAttackers");
    for (idx, cli) in clients.iter_mut().enumerate() {
        if let Some(s) = drain_player_snapshot(cli) {
            latest[idx] = s;
        }
    }
    if let Some(s) = drain_spectator_snapshot(&mut spectator) {
        latest_spec = s;
    }
    assert_sync_and_redaction(&latest, &latest_spec);

    // Concede seats 1..=3 -> GameOver.
    for cli in clients.iter_mut().skip(1) {
        cli.send(DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::Concede,
        })
        .expect("concede");
    }
    let game_over = wait_for(&mut clients[0], "GameOver", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if matches!(snapshot.session_phase, SessionPhase::GameOver { .. }) =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(
        game_over.session_phase,
        SessionPhase::GameOver {
            winner: Some(game_over.seats[0].player)
        }
    );

    drop(spectator);
    drop(clients);
    server.shutdown();
}
