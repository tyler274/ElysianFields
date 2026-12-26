//! Self-contained loopback `127.0.0.1:0` 4-client showcase and JSON report.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::client::LiveTcpClient;
use crate::codec::{TcpNetError, fnv1a_64};
use crate::server::LiveTcpPodServer;
use crate::types::{ClientNetEvent, LobbySeat, LobbySnapshot, PodCommandHandler};

const SHOWCASE_TIMEOUT: Duration = Duration::from_secs(3);

/// Summary report emitted by [`run_commander_tcp_net_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTcpNetShowcaseReport {
    /// Number of real loopback TCP clients that joined the pod.
    pub joined_seats: usize,
    /// Number of valid gameplay commands processed by the server.
    pub commands_processed: usize,
    /// Number of per-seat snapshot frames verified across clients.
    pub snapshots_verified: usize,
    /// Number of peer disconnect notifications observed by surviving seats.
    pub peer_disconnect_events: usize,
    /// Number of peer reconnect notifications observed by surviving seats.
    pub peer_reconnect_events: usize,
    /// True iff no seat ever received another seat's hidden hand secret.
    pub per_seat_isolation_verified: bool,
    /// True iff seat 2 disconnected and reconnected with token-verified catch-up.
    pub disconnect_reconnect_verified: bool,
    /// True iff all clients and the server shut down cleanly.
    pub clean_shutdown: bool,
    /// Deterministic FNV-1a 64-bit digest over the invariant protocol outcome metrics.
    pub outcome_digest: u64,
}

#[derive(Default)]
struct ShowcaseHandler {
    seats: Vec<LobbySeat>,
    match_started: bool,
    commands_applied: usize,
    last_action: String,
}

impl PodCommandHandler for ShowcaseHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        if self.seats.iter().any(|s| s.seat == seat) {
            return Err(format!("seat {seat} already occupied"));
        }
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id,
            connected: true,
            ready: false,
            is_bot: false,
        });
        Ok(())
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        if requester_seat != 0 {
            return Err("only host seat 0 may start the showcase match".to_string());
        }
        if self.seats.len() < 2 {
            return Err("need at least 2 players".to_string());
        }
        self.match_started = true;
        self.last_action = "match_started".to_string();
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        if !self.match_started {
            return Err("match has not started".to_string());
        }
        self.commands_applied = self.commands_applied.saturating_add(1);
        self.last_action = format!("seat_{seat}:{payload_json}");
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        serde_json::json!({
            "viewer_seat": seat,
            "secret_hand": format!("PRIVATE_HAND_SEAT_{seat}"),
            "commands_applied": self.commands_applied,
            "last_action": self.last_action,
            "match_started": self.match_started,
        })
        .to_string()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "showcase-pod".to_string(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.match_started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.match_started
    }
}

fn wait_for_event(
    client: &mut LiveTcpClient,
    timeout: Duration,
    mut predicate: impl FnMut(&ClientNetEvent) -> bool,
) -> Result<ClientNetEvent, TcpNetError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if predicate(&ev) {
                return Ok(ev);
            }
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    Err(TcpNetError::Protocol(
        "timed out waiting for expected client network event".to_string(),
    ))
}

fn snapshot_is_isolated_for_seat(snapshot_json: &str, expected_seat: u8) -> bool {
    let own_secret = format!("PRIVATE_HAND_SEAT_{expected_seat}");
    if !snapshot_json.contains(&own_secret) {
        return false;
    }
    for other in 0u8..4 {
        if other != expected_seat && snapshot_json.contains(&format!("PRIVATE_HAND_SEAT_{other}")) {
            return false;
        }
    }
    true
}

/// Runs a real ephemeral loopback `127.0.0.1:0` 4-client handshake, match start,
/// command fan-out, disconnect, and token-authenticated reconnect cycle.
pub fn run_commander_tcp_net_showcase() -> Result<CommanderTcpNetShowcaseReport, TcpNetError> {
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let mut server = LiveTcpPodServer::bind(bind_addr, ShowcaseHandler::default())?;
    let addr = server.local_addr();

    let mut clients: Vec<LiveTcpClient> = Vec::with_capacity(4);
    let mut assigned: Vec<(u8, String)> = Vec::with_capacity(4);
    let names = ["March", "DanHeng", "Himeko", "Welt"];
    let decks = [
        "astral_express",
        "xianzhou_luofu",
        "belobog_architects",
        "penacony_dream",
    ];

    for idx in 0..4 {
        let mut client = LiveTcpClient::connect_with_timeout(addr, SHOWCASE_TIMEOUT)?;
        client.send_join(names[idx], decks[idx])?;
        let ev = wait_for_event(&mut client, SHOWCASE_TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Connected { .. })
        })?;
        let ClientNetEvent::Connected {
            seat,
            reconnect_token,
            ..
        } = ev
        else {
            return Err(TcpNetError::Protocol(
                "expected Connected event".to_string(),
            ));
        };
        client.send_set_ready(true)?;
        assigned.push((seat, reconnect_token));
        clients.push(client);
    }

    // Start match from host seat 0.
    clients[0].send_start_match()?;

    let mut snapshots_verified = 0usize;
    let mut per_seat_isolation_verified = true;
    for (idx, client) in clients.iter_mut().enumerate() {
        let expected_seat = assigned[idx].0;
        let ev = wait_for_event(client, SHOWCASE_TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        })?;
        if let ClientNetEvent::MatchStarted { snapshot_json } = ev {
            per_seat_isolation_verified &=
                snapshot_is_isolated_for_seat(&snapshot_json, expected_seat);
            snapshots_verified += 1;
        }
    }

    // Seat 0 sends a command; all 4 seats must receive strictly isolated snapshots.
    clients[0].send_command_json(r#"{"kind":"pass_priority"}"#)?;
    for (idx, client) in clients.iter_mut().enumerate() {
        let expected_seat = assigned[idx].0;
        let ev = wait_for_event(client, SHOWCASE_TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Snapshot { .. })
        })?;
        if let ClientNetEvent::Snapshot { snapshot_json, .. } = ev {
            per_seat_isolation_verified &=
                snapshot_is_isolated_for_seat(&snapshot_json, expected_seat);
            snapshots_verified += 1;
        }
    }

    // Disconnect seat 2 and confirm surviving seats receive PeerDisconnected { seat: 2 }.
    let (seat2_id, seat2_token) = assigned[2].clone();
    clients[2].disconnect();

    let mut peer_disconnect_events = 0usize;
    for (idx, client) in clients.iter_mut().enumerate() {
        if idx == 2 {
            continue;
        }
        let ev = wait_for_event(
            client,
            SHOWCASE_TIMEOUT,
            |e| matches!(e, ClientNetEvent::PeerDisconnected { seat } if *seat == seat2_id),
        )?;
        if matches!(ev, ClientNetEvent::PeerDisconnected { seat } if seat == seat2_id) {
            peer_disconnect_events += 1;
        }
    }

    // Reconnect seat 2 using its issued reconnect token and verify catch-up snapshot.
    let mut reconnected = LiveTcpClient::connect_with_timeout(addr, SHOWCASE_TIMEOUT)?;
    reconnected.send_reconnect(seat2_id, seat2_token)?;
    let catchup = wait_for_event(&mut reconnected, SHOWCASE_TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { .. })
    })?;
    let mut disconnect_reconnect_verified = false;
    if let ClientNetEvent::Reconnected {
        seat,
        match_started,
        snapshot_json: Some(snapshot),
        ..
    } = catchup
    {
        let isolated = snapshot_is_isolated_for_seat(&snapshot, seat);
        per_seat_isolation_verified &= isolated;
        disconnect_reconnect_verified =
            seat == seat2_id && match_started && isolated && snapshot.contains("pass_priority");
        snapshots_verified += 1;
    }

    let mut peer_reconnect_events = 0usize;
    for (idx, client) in clients.iter_mut().enumerate() {
        if idx == 2 {
            continue;
        }
        let ev = wait_for_event(
            client,
            SHOWCASE_TIMEOUT,
            |e| matches!(e, ClientNetEvent::PeerReconnected { seat } if *seat == seat2_id),
        )?;
        if matches!(ev, ClientNetEvent::PeerReconnected { seat } if seat == seat2_id) {
            peer_reconnect_events += 1;
        }
    }

    // Clean shutdown of all clients and the server.
    reconnected.disconnect();
    for client in &mut clients {
        client.disconnect();
    }
    server.shutdown();
    let clean_shutdown = !server.is_running() && server.connected_seat_count() == 0;

    let digest_input = format!(
        "joined=4;cmds=1;snaps={snapshots_verified};disc={peer_disconnect_events};reconn={peer_reconnect_events};iso={per_seat_isolation_verified};dr={disconnect_reconnect_verified};clean={clean_shutdown}"
    );
    let outcome_digest = fnv1a_64(digest_input.as_bytes());

    Ok(CommanderTcpNetShowcaseReport {
        joined_seats: assigned.len(),
        commands_processed: 1,
        snapshots_verified,
        peer_disconnect_events,
        peer_reconnect_events,
        per_seat_isolation_verified,
        disconnect_reconnect_verified,
        clean_shutdown,
        outcome_digest,
    })
}

/// Runs [`run_commander_tcp_net_showcase`] and returns its pretty-printed JSON representation.
pub fn run_commander_tcp_net_showcase_json() -> Result<String, TcpNetError> {
    let report = run_commander_tcp_net_showcase()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
