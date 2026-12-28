#![forbid(unsafe_code)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    ClientNetEvent, LiveTcpClient, LiveTcpPodServer, LobbySeat, LobbySnapshot, PodCommandHandler,
};

const TIMEOUT: Duration = Duration::from_secs(4);

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for(
    client: &mut LiveTcpClient,
    timeout: Duration,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for ClientNetEvent");
}

struct PodPrivacyHandler {
    seats: Vec<LobbySeat>,
    match_started: bool,
    turn: u32,
    priority_seat: u8,
    consecutive_passes: u8,
}

impl Default for PodPrivacyHandler {
    fn default() -> Self {
        Self {
            seats: Vec::new(),
            match_started: false,
            turn: 1,
            priority_seat: 0,
            consecutive_passes: 0,
        }
    }
}

impl PodCommandHandler for PodPrivacyHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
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
            return Err("only seat 0 may start".to_owned());
        }
        self.match_started = true;
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        if !self.match_started {
            return Err("match not started".to_owned());
        }
        if seat != self.priority_seat {
            return Err(format!("not seat {seat}'s priority"));
        }
        if payload_json.contains("pass_priority") {
            let count = self.seats.len().max(1) as u8;
            self.priority_seat = (self.priority_seat + 1) % count;
            self.consecutive_passes = self.consecutive_passes.saturating_add(1);
            if self.consecutive_passes >= count {
                self.consecutive_passes = 0;
                self.turn = self.turn.saturating_add(1);
            }
            return Ok(());
        }
        Err("unknown command".to_owned())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        serde_json::json!({
            "seat": seat,
            "turn": self.turn,
            "priority_seat": self.priority_seat,
            "private_hand": format!("CLOSED_HAND_SECRET_{seat}"),
            "private_library": format!("CLOSED_LIB_SECRET_{seat}"),
            "private_decklist": format!("CLOSED_DECK_SECRET_{seat}"),
        })
        .to_string()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "g146-loopback-pod".to_owned(),
            max_seats: 4,
            host_seat: Some(0),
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

fn assert_seat_isolated(json: &str, own_seat: u8) {
    assert!(json.contains(&format!("CLOSED_HAND_SECRET_{own_seat}")));
    assert!(json.contains(&format!("CLOSED_LIB_SECRET_{own_seat}")));
    assert!(json.contains(&format!("CLOSED_DECK_SECRET_{own_seat}")));
    for other in 0u8..4 {
        if other != own_seat {
            assert!(!json.contains(&format!("CLOSED_HAND_SECRET_{other}")));
            assert!(!json.contains(&format!("CLOSED_LIB_SECRET_{other}")));
            assert!(!json.contains(&format!("CLOSED_DECK_SECRET_{other}")));
        }
    }
}

#[test]
fn four_client_loopback_tcp_enforces_privacy_priority_and_reconnect_isolation() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), PodPrivacyHandler::default())
        .expect("bind server");
    let addr = server.local_addr();

    let mut clients: Vec<(LiveTcpClient, u8, String)> = Vec::new();
    for i in 0..4 {
        let mut c = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("connect");
        c.send_join(format!("Player{i}"), format!("secret_deck_{i}"))
            .expect("join");
        let ev = wait_for(&mut c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Connected { .. })
        });
        match ev {
            ClientNetEvent::Connected {
                seat,
                reconnect_token,
                ..
            } => clients.push((c, seat, reconnect_token)),
            other => panic!("expected Connected, got {other:?}"),
        }
    }

    clients[0].0.send_start_match().expect("start match");
    for (c, seat, _) in &mut clients {
        let ev = wait_for(c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
        if let ClientNetEvent::MatchStarted { snapshot_json } = ev {
            assert_seat_isolated(&snapshot_json, *seat);
        }
    }

    // Full 4-seat priority pass cycle advances turn 1 -> turn 2.
    for pass_seat in 0..4 {
        clients[pass_seat]
            .0
            .send_command_json(r#"{"op":"pass_priority"}"#)
            .expect("pass priority");
        for (c, seat, _) in &mut clients {
            let ev = wait_for(c, TIMEOUT, |e| matches!(e, ClientNetEvent::Snapshot { .. }));
            if let ClientNetEvent::Snapshot { snapshot_json, .. } = ev {
                assert_seat_isolated(&snapshot_json, *seat);
            }
        }
    }

    // Disconnect seat 2 and verify forged/wrong-seat reconnect tokens fail closed.
    let seat1_token = clients[1].2.clone();
    let seat2_token = clients[2].2.clone();
    let (old_seat2, _, _) = clients.remove(2);
    drop(old_seat2);
    std::thread::sleep(Duration::from_millis(50));

    let mut wrong_tok = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("connect forged");
    wrong_tok
        .send_reconnect(2, &seat1_token)
        .expect("send wrong token");
    let err_ev = wait_for(&mut wrong_tok, TIMEOUT, |e| {
        matches!(
            e,
            ClientNetEvent::CommandRejected { .. } | ClientNetEvent::Disconnected { .. }
        )
    });
    assert!(matches!(
        err_ev,
        ClientNetEvent::CommandRejected { .. } | ClientNetEvent::Disconnected { .. }
    ));
    drop(wrong_tok);

    // Valid reconnect restores seat 2 isolated on turn 2 with zero foreign secrets.
    let mut restored = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("reconnect");
    restored
        .send_reconnect(2, &seat2_token)
        .expect("send valid reconnect");
    let snap_ev = wait_for(&mut restored, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { .. })
    });
    if let ClientNetEvent::Reconnected {
        seat,
        match_started,
        snapshot_json,
        ..
    } = snap_ev
    {
        assert_eq!(seat, 2);
        assert!(match_started);
        let json = snapshot_json.expect("catchup snapshot json");
        assert_seat_isolated(&json, 2);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid snapshot json");
        assert_eq!(parsed["turn"], 2);
        assert_eq!(parsed["priority_seat"], 0);
    }

    drop(restored);
    drop(clients);
    server.shutdown();
}
