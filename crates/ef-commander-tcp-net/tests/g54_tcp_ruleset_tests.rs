//! Integration tests for EFNT TCP Rule-0 ruleset broadcast, non-admin rejection, and custom decks.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    ClientNetEvent, LiveTcpClient, LiveTcpPodServer, LobbySeat, LobbySnapshot, PodCommandHandler,
};

struct RulesetMockHandler {
    seats: Vec<LobbySeat>,
    ruleset_json: Option<String>,
    started: bool,
}

impl RulesetMockHandler {
    fn new() -> Self {
        Self {
            seats: Vec::new(),
            ruleset_json: Some(r#"{"format_id":"commander","starting_life":40}"#.to_owned()),
            started: false,
        }
    }
}

impl PodCommandHandler for RulesetMockHandler {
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

    fn on_start_match(&mut self, _requester_seat: u8) -> Result<(), String> {
        self.started = true;
        Ok(())
    }

    fn on_command(&mut self, _seat: u8, _payload_json: &str) -> Result<(), String> {
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        format!(r#"{{"seat":{seat}}}"#)
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "g54-test-pod".to_owned(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.started
    }

    fn on_update_ruleset(
        &mut self,
        requester_seat: u8,
        ruleset_json: &str,
    ) -> Result<String, String> {
        if requester_seat != 0 {
            return Err("only seat 0 may update ruleset".to_owned());
        }
        self.ruleset_json = Some(ruleset_json.to_owned());
        Ok(ruleset_json.to_owned())
    }

    fn on_submit_custom_deck(
        &mut self,
        seat: u8,
        deck_json: &str,
    ) -> Result<(String, String), String> {
        if deck_json.contains("illegal") {
            return Err("deck rejected: banned card".to_owned());
        }
        let slug = format!("custom:seat-{seat}");
        if let Some(s) = self.seats.iter_mut().find(|x| x.seat == seat) {
            s.deck_id = slug.clone();
        }
        Ok((slug, "Custom Test Deck".to_owned()))
    }

    fn ruleset_json(&self) -> Option<String> {
        self.ruleset_json.clone()
    }
}

fn wait_for<F>(client: &mut LiveTcpClient, pred: F) -> ClientNetEvent
where
    F: Fn(&ClientNetEvent) -> bool,
{
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event()
            && pred(&ev)
        {
            return ev;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for expected ClientNetEvent");
}

#[test]
fn tcp_ruleset_broadcast_non_admin_reject_late_join_and_custom_deck() {
    let bind: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    let mut server = LiveTcpPodServer::bind(bind, RulesetMockHandler::new()).expect("server");
    let addr = server.local_addr();

    let mut host = LiveTcpClient::connect(addr).expect("host connect");
    host.send_join("Host", "astral-express").expect("host join");
    let _ = wait_for(&mut host, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 0, .. })
    });
    let _ = wait_for(&mut host, |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });

    let mut guest = LiveTcpClient::connect(addr).expect("guest connect");
    guest
        .send_join("Guest", "belobog-bastion")
        .expect("guest join");
    let _ = wait_for(&mut guest, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 1, .. })
    });
    let _ = wait_for(&mut guest, |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });

    // Non-admin seat 1 attempting to update ruleset MUST be rejected server-side.
    guest
        .send_update_lobby_ruleset(r#"{"format_id":"sandbox","starting_life":99}"#)
        .expect("send bad update");
    let rej = wait_for(&mut guest, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    match rej {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(
                reason.contains("unauthorized ruleset update"),
                "unexpected reject reason: {reason}"
            );
        }
        _ => unreachable!(),
    }
    assert!(server.rejected_frame_count() >= 1);

    // Admin seat 0 updates ruleset -> ALL connected clients receive RulesetUpdated.
    let updated_json = r#"{"format_id":"tiny-leaders","starting_life":25}"#;
    host.send_update_lobby_ruleset(updated_json)
        .expect("host update");
    for client in [&mut host, &mut guest] {
        let ev = wait_for(
            client,
            |e| matches!(e, ClientNetEvent::RulesetUpdated { ruleset_json } if ruleset_json.contains("tiny-leaders")),
        );
        assert!(matches!(ev, ClientNetEvent::RulesetUpdated { .. }));
    }

    // Late joiner immediately receives the active RulesetUpdated after Welcome.
    let mut late = LiveTcpClient::connect(addr).expect("late connect");
    late.send_join("Late", "xianzhou-vanguard")
        .expect("late join");
    let _ = wait_for(&mut late, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 2, .. })
    });
    let late_ruleset = wait_for(&mut late, |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });
    match late_ruleset {
        ClientNetEvent::RulesetUpdated { ruleset_json } => {
            assert!(
                ruleset_json.contains("tiny-leaders"),
                "late join missed ruleset: {ruleset_json}"
            );
        }
        _ => unreachable!(),
    }

    // Custom deck submission: legal deck broadcasts CustomDeckAccepted, illegal deck rejected.
    host.send_submit_custom_deck(r#"{"name":"Illegal"}"#)
        .expect("send ok");
    let acc = wait_for(&mut guest, |e| {
        matches!(e, ClientNetEvent::CustomDeckAccepted { seat: 0, .. })
    });
    assert!(
        matches!(acc, ClientNetEvent::CustomDeckAccepted { seat: 0, deck_id, .. } if deck_id == "custom:seat-0")
    );

    guest
        .send_submit_custom_deck(r#"{"name":"illegal-deck"}"#)
        .expect("send bad deck");
    let deck_rej = wait_for(&mut guest, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    match deck_rej {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(
                reason.contains("banned card"),
                "unexpected deck reject: {reason}"
            );
        }
        _ => unreachable!(),
    }

    host.disconnect();
    guest.disconnect();
    late.disconnect();
    server.shutdown();
}
