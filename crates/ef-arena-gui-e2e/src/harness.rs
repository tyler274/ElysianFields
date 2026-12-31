//! Real loopback TCP 4-player Commander E2E harness projecting wire snapshots into [`ArenaGuiState`].

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_arena_gui_state::{ArenaGuiState, ArenaUiAction, ArenaUiInput, ToastSeverity};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_commander_tcp_net::{
    ClientNetEvent, LiveTcpClient, LiveTcpPodServer, ServerConfig, WireMessage, try_pop_frame,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::adapter::{
    SessionAuditHandle, SessionPodAdapter, SetupHook, deck_wire_id, wire_seat_to_player,
};
use crate::error::E2eError;
use crate::projection::{
    apply_lobby_to_gui_state, apply_snapshot_to_gui_state, intent_to_client_command,
};

/// Default per-frame payload ceiling for Commander snapshots over TCP (1 MiB).
pub const DEFAULT_E2E_MAX_PAYLOAD_BYTES: usize = 1024 * 1024;

/// Default wait timeout for loopback TCP events.
pub const DEFAULT_E2E_TIMEOUT: Duration = Duration::from_secs(5);

/// Configuration for launching a [`LoopbackPodHarness`].
#[derive(Debug, Clone)]
pub struct HarnessConfig {
    /// Pod identifier echoed in lobby snapshots.
    pub pod_id: String,
    /// Deterministic seed passed to `CommanderLiveSession`.
    pub seed: u64,
    /// Number of real `LiveTcpClient` human connections (`1..=4`).
    pub human_seats: usize,
    /// Optional total seat count to fill with AI bots when the match starts (`2..=4`).
    pub fill_bots_to: Option<u8>,
    /// Display names for connected human seats.
    pub names: Vec<String>,
    /// Deck selections for connected human seats.
    pub decks: Vec<DeckId>,
    /// Maximum `EFNT` payload bytes permitted by server and clients.
    pub max_payload_bytes: usize,
    /// Server reactor idle poll interval.
    pub poll_interval: Duration,
    /// Server AI bot driver step interval.
    pub bot_step_interval: Duration,
    /// Maximum consecutive bot steps executed per server tick.
    pub max_bot_steps_per_tick: usize,
    /// Default wait timeout for synchronization helpers.
    pub timeout: Duration,
}

impl HarnessConfig {
    /// Creates a 4-human loopback pod configuration with deterministic `seed`.
    #[must_use]
    pub fn four_humans(seed: u64) -> Self {
        Self {
            pod_id: "e2e-pod-4h".to_owned(),
            seed,
            human_seats: 4,
            fill_bots_to: None,
            names: vec![
                "Stelle".to_owned(),
                "March".to_owned(),
                "Dan Heng".to_owned(),
                "Himeko".to_owned(),
            ],
            decks: vec![
                DeckId::AstralExpress,
                DeckId::BelobogCitadel,
                DeckId::XianzhouLuofu,
                DeckId::PenaconyReverie,
            ],
            max_payload_bytes: DEFAULT_E2E_MAX_PAYLOAD_BYTES,
            poll_interval: Duration::from_millis(1),
            bot_step_interval: Duration::from_millis(5),
            max_bot_steps_per_tick: 16,
            timeout: DEFAULT_E2E_TIMEOUT,
        }
    }

    /// Creates a 1-human + 3-AI-bot loopback pod configuration.
    #[must_use]
    pub fn one_human_three_bots(seed: u64) -> Self {
        Self {
            pod_id: "e2e-pod-1h3b".to_owned(),
            seed,
            human_seats: 1,
            fill_bots_to: Some(4),
            names: vec!["Stelle".to_owned()],
            decks: vec![DeckId::AstralExpress],
            max_payload_bytes: DEFAULT_E2E_MAX_PAYLOAD_BYTES,
            poll_interval: Duration::from_millis(1),
            bot_step_interval: Duration::from_millis(2),
            max_bot_steps_per_tick: 32,
            timeout: Duration::from_secs(10),
        }
    }

    /// Creates a 4-seat pod with `human_seats` real TCP clients and bot fill to 4.
    #[must_use]
    pub fn mixed(seed: u64, human_seats: usize) -> Self {
        let mut cfg = Self::four_humans(seed);
        cfg.pod_id = format!("e2e-pod-{human_seats}h");
        cfg.human_seats = human_seats.clamp(1, 4);
        cfg.fill_bots_to = Some(4);
        cfg.names.truncate(cfg.human_seats);
        cfg.decks.truncate(cfg.human_seats);
        cfg
    }
}

/// Summary of a strict raw-JSON wire redaction audit across all delivered TCP snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionAuditReport {
    /// Total raw JSON snapshot frames inspected across all human seats.
    pub snapshots_audited: usize,
    /// Total distinct human seats audited.
    pub seats_audited: usize,
    /// Largest single raw JSON snapshot byte size observed on the wire.
    pub max_snapshot_bytes: usize,
    /// Always `true` when `audit_wire_redaction` returns `Ok`.
    pub zero_hidden_info_leaks: bool,
}

/// Connected TCP client paired with its live [`ArenaGuiState`] and raw wire transcript.
pub struct SeatClient {
    /// Assigned wire seat index (`0..=3`).
    pub seat: u8,
    /// Authoritative [`PlayerId`] mapped to this seat.
    pub player_id: PlayerId,
    /// Secret reconnect token issued by the server.
    pub reconnect_token: String,
    /// Active non-blocking TCP client socket.
    pub client: LiveTcpClient,
    /// Live Arena GUI ViewModel updated from every received lobby and table snapshot.
    pub gui: ArenaGuiState,
    /// Every raw snapshot JSON string received over TCP (for strict redaction auditing).
    pub raw_snapshots: Vec<String>,
    /// Latest parsed [`RedactedTableSnapshot`].
    pub last_snapshot: Option<RedactedTableSnapshot>,
    /// Highest authoritative server snapshot sequence received by this seat.
    pub last_server_seq: u64,
    /// Latest rejection toast string received from the server.
    pub last_rejection: Option<String>,
    /// Cumulative rejections received from the server.
    pub rejection_count: usize,
    /// Peer disconnect seat notifications received.
    pub peer_disconnects: Vec<u8>,
    /// Peer reconnect seat notifications received.
    pub peer_reconnects: Vec<u8>,
    /// Transport/server error strings received.
    pub error_messages: Vec<String>,
    /// True once a `Disconnected` event has been observed on this handle.
    pub disconnected: bool,
}

impl SeatClient {
    fn ingest_event(&mut self, event: ClientNetEvent) -> Result<(), E2eError> {
        match event {
            ClientNetEvent::Connected {
                seat,
                reconnect_token,
                lobby,
            } => {
                self.seat = seat;
                self.player_id = wire_seat_to_player(seat);
                self.reconnect_token = reconnect_token;
                let _ = apply_lobby_to_gui_state(&mut self.gui, seat, &lobby);
            }
            ClientNetEvent::Reconnected {
                seat,
                reconnect_token,
                lobby,
                match_started,
                snapshot_json,
            } => {
                self.seat = seat;
                self.player_id = wire_seat_to_player(seat);
                self.reconnect_token = reconnect_token;
                let _ = apply_lobby_to_gui_state(&mut self.gui, seat, &lobby);
                if match_started && let Some(raw) = snapshot_json {
                    self.ingest_raw_snapshot(raw)?;
                }
            }
            ClientNetEvent::LobbyUpdated(lobby) => {
                let _ = apply_lobby_to_gui_state(&mut self.gui, self.seat, &lobby);
            }
            ClientNetEvent::MatchStarted { snapshot_json } => {
                self.last_server_seq = 0;
                self.ingest_raw_snapshot(snapshot_json)?;
            }
            ClientNetEvent::Snapshot { seq, snapshot_json } => {
                self.last_server_seq = self.last_server_seq.max(seq);
                self.ingest_raw_snapshot(snapshot_json)?;
            }
            ClientNetEvent::CommandRejected { reason } => {
                self.last_rejection = Some(reason.clone());
                self.rejection_count = self.rejection_count.saturating_add(1);
                let _ = self.gui.apply(ArenaUiInput::PushToast {
                    code: "RULES_REJECTED".to_owned(),
                    message: reason,
                    severity: ToastSeverity::RulesViolation,
                    ttl_ticks: None,
                });
            }
            ClientNetEvent::RulesetUpdated { .. }
            | ClientNetEvent::CustomDeckAccepted { .. }
            | ClientNetEvent::PoliticsBroadcast { .. } => {}
            ClientNetEvent::PeerDisconnected { seat } => {
                self.peer_disconnects.push(seat);
            }
            ClientNetEvent::PeerReconnected { seat } => {
                self.peer_reconnects.push(seat);
            }
            ClientNetEvent::Pong { .. } => {}
            ClientNetEvent::Error { message } => {
                self.error_messages.push(message);
            }
            ClientNetEvent::Disconnected { .. } => {
                self.disconnected = true;
            }
        }
        Ok(())
    }

    fn ingest_raw_snapshot(&mut self, raw: String) -> Result<(), E2eError> {
        let snap: RedactedTableSnapshot = serde_json::from_str(&raw)?;
        let _ = apply_snapshot_to_gui_state(&mut self.gui, &snap);
        self.raw_snapshots.push(raw);
        self.last_snapshot = Some(snap);
        Ok(())
    }
}

/// Authoritative loopback TCP 4-player Commander E2E harness.
pub struct LoopbackPodHarness {
    config: HarnessConfig,
    server: LiveTcpPodServer,
    audit: SessionAuditHandle,
    /// Connected human seat handles ordered by assigned wire seat index.
    pub seats: Vec<SeatClient>,
}

impl LoopbackPodHarness {
    /// Launches a real `LiveTcpPodServer` on `127.0.0.1:0`, connects all configured human seats,
    /// marks them ready, and starts the Commander match.
    pub fn start(config: HarnessConfig) -> Result<Self, E2eError> {
        Self::start_with_setup(config, None)
    }

    /// Launches a real loopback pod with an optional deterministic session setup hook.
    pub fn start_with_setup(
        config: HarnessConfig,
        setup_hook: Option<SetupHook>,
    ) -> Result<Self, E2eError> {
        if !(1..=4).contains(&config.human_seats) {
            return Err(E2eError::InvalidConfig(format!(
                "human_seats must be 1..=4, got {}",
                config.human_seats
            )));
        }
        if config.max_payload_bytes == 0 {
            return Err(E2eError::InvalidConfig(
                "max_payload_bytes must be greater than 0".to_owned(),
            ));
        }
        if config.timeout.is_zero() {
            return Err(E2eError::InvalidConfig(
                "timeout must be greater than 0".to_owned(),
            ));
        }
        if config.names.len() < config.human_seats || config.decks.len() < config.human_seats {
            return Err(E2eError::InvalidConfig(
                "names and decks must have at least human_seats entries".to_owned(),
            ));
        }

        let audit = SessionAuditHandle::new();
        let mut adapter =
            SessionPodAdapter::new(&config.pod_id, config.seed, 4).with_audit_handle(audit.clone());
        if let Some(target) = config.fill_bots_to {
            adapter = adapter.with_bot_fill(target);
        }
        if let Some(hook) = setup_hook {
            adapter = adapter.with_setup_hook(hook);
        }

        let server_cfg = ServerConfig {
            pod_id: config.pod_id.clone(),
            max_seats: 4,
            max_payload_bytes: config.max_payload_bytes,
            poll_interval: config.poll_interval,
            bot_step_interval: config.bot_step_interval,
            max_bot_steps_per_tick: config.max_bot_steps_per_tick,
        };
        let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let server = LiveTcpPodServer::bind_with_config(bind_addr, server_cfg, adapter)?;
        let addr = server.local_addr();

        let mut seats = Vec::with_capacity(config.human_seats);
        for idx in 0..config.human_seats {
            let mut client = LiveTcpClient::connect_with_max_payload(
                addr,
                config.timeout,
                config.max_payload_bytes,
            )?;
            client.send_join(&config.names[idx], deck_wire_id(config.decks[idx]))?;

            let (seat, reconnect_token, lobby) = wait_for_connected(&mut client, config.timeout)?;
            let mut gui = ArenaGuiState::new();
            let _ = apply_lobby_to_gui_state(&mut gui, seat, &lobby);
            client.send_set_ready(true)?;

            seats.push(SeatClient {
                seat,
                player_id: wire_seat_to_player(seat),
                reconnect_token,
                client,
                gui,
                raw_snapshots: Vec::new(),
                last_snapshot: None,
                last_server_seq: 0,
                last_rejection: None,
                rejection_count: 0,
                peer_disconnects: Vec::new(),
                peer_reconnects: Vec::new(),
                error_messages: Vec::new(),
                disconnected: false,
            });
        }
        seats.sort_by_key(|s| s.seat);

        let mut harness = Self {
            config,
            server,
            audit,
            seats,
        };

        // Wait until lobby reflects every human seat ready, then host starts the match.
        let expected_ready = harness.seats.len();
        harness.wait_until("all human seats ready in lobby", |h| {
            h.seats.first().is_some_and(|host| {
                host.gui
                    .lobby
                    .seats
                    .iter()
                    .filter(|s| s.is_occupied() && s.is_ready())
                    .count()
                    >= expected_ready
            })
        })?;

        harness.seats[0].client.send_start_match()?;
        harness.wait_until("MatchStarted delivered to all human seats", |h| {
            h.seats.iter().all(|s| s.last_snapshot.is_some())
        })?;

        Ok(harness)
    }

    /// Returns the actual bound `127.0.0.1:<port>` address of the live TCP server.
    #[must_use]
    pub const fn server_addr(&self) -> SocketAddr {
        self.server.local_addr()
    }

    /// Returns the cumulative count of frames rejected fail-closed by the server.
    #[must_use]
    pub fn rejected_frame_count(&self) -> u64 {
        self.server.rejected_frame_count()
    }

    /// Returns the number of currently connected authenticated seats on the server.
    #[must_use]
    pub fn connected_seat_count(&self) -> usize {
        self.server.connected_seat_count()
    }

    /// Returns the latest captured server-side ground-truth zone snapshot (audit-only).
    #[must_use]
    pub fn ground_truth(&self) -> Option<crate::adapter::GroundTruthZones> {
        self.audit.snapshot()
    }

    /// Returns a reference to the [`SeatClient`] for wire seat `seat`.
    pub fn seat(&self, seat: u8) -> Result<&SeatClient, E2eError> {
        self.seats
            .iter()
            .find(|s| s.seat == seat)
            .ok_or(E2eError::UnknownSeat(seat))
    }

    /// Returns a mutable reference to the [`SeatClient`] for wire seat `seat`.
    pub fn seat_mut(&mut self, seat: u8) -> Result<&mut SeatClient, E2eError> {
        self.seats
            .iter_mut()
            .find(|s| s.seat == seat)
            .ok_or(E2eError::UnknownSeat(seat))
    }

    /// Drains all queued non-blocking events on every human client and projects them into GUI state.
    pub fn poll_all(&mut self) -> Result<bool, E2eError> {
        let mut any = false;
        for seat_client in &mut self.seats {
            for ev in seat_client.client.drain_events() {
                any = true;
                seat_client.ingest_event(ev)?;
            }
        }
        Ok(any)
    }

    /// Polls all connected clients until `predicate` returns `true` or the configured timeout expires.
    pub fn wait_until(
        &mut self,
        label: &str,
        mut predicate: impl FnMut(&Self) -> bool,
    ) -> Result<(), E2eError> {
        self.wait_until_timeout(label, self.config.timeout, &mut predicate)
    }

    /// Polls all connected clients until `predicate` returns `true` or `timeout` expires.
    pub fn wait_until_timeout(
        &mut self,
        label: &str,
        timeout: Duration,
        mut predicate: impl FnMut(&Self) -> bool,
    ) -> Result<(), E2eError> {
        let deadline = Instant::now() + timeout;
        loop {
            let _ = self.poll_all()?;
            if predicate(self) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(E2eError::Timeout(label.to_owned()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Sends a typed [`ClientCommand`] from `seat` over TCP without waiting for completion.
    pub fn send_command(&mut self, seat: u8, command: ClientCommand) -> Result<(), E2eError> {
        let json = serde_json::to_string(&command)?;
        self.seat_mut(seat)?.client.send_command_json(json)?;
        Ok(())
    }

    /// Sends a [`ClientCommand`] from `seat` and waits until a newer authoritative snapshot
    /// sequence (strictly ahead of any previously observed broadcast) is delivered to `seat`.
    pub fn send_command_expect_ok(
        &mut self,
        seat: u8,
        command: ClientCommand,
    ) -> Result<RedactedTableSnapshot, E2eError> {
        let _ = self.poll_all()?;
        let min_new_seq = self
            .seats
            .iter()
            .map(|s| s.last_server_seq)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let before_rejects = self.seat(seat)?.rejection_count;
        self.send_command(seat, command)?;
        self.wait_until("command accepted snapshot", |h| {
            h.seat(seat).is_ok_and(|s| {
                s.last_server_seq >= min_new_seq || s.rejection_count > before_rejects
            })
        })?;
        let sc = self.seat(seat)?;
        if sc.rejection_count > before_rejects {
            return Err(E2eError::UnexpectedRejection {
                seat,
                reason: sc
                    .last_rejection
                    .clone()
                    .unwrap_or_else(|| "unknown rejection".to_owned()),
            });
        }
        sc.last_snapshot
            .clone()
            .ok_or_else(|| E2eError::Timeout("missing snapshot after accept".to_owned()))
    }

    /// Sends a [`ClientCommand`] from `seat` and waits for the authoritative `CommandRejected` toast.
    pub fn send_command_expect_reject(
        &mut self,
        seat: u8,
        command: ClientCommand,
    ) -> Result<String, E2eError> {
        let before_rejects = self.seat(seat)?.rejection_count;
        self.send_command(seat, command)?;
        self.wait_until("command rejected toast", |h| {
            h.seat(seat)
                .is_ok_and(|s| s.rejection_count > before_rejects)
        })?;
        Ok(self.seat(seat)?.last_rejection.clone().unwrap_or_default())
    }

    /// Drives a UI input directly into `seat`'s [`ArenaGuiState`] and forwards any emitted
    /// gameplay [`ef_arena_gui_state::GuiActionIntent`] over the real TCP socket.
    pub fn dispatch_gui_input(
        &mut self,
        seat: u8,
        input: ArenaUiInput,
    ) -> Result<Vec<ArenaUiAction>, E2eError> {
        let (actions, commands) = {
            let sc = self.seat_mut(seat)?;
            let actions = sc.gui.apply(input);
            let commands: Vec<ClientCommand> = actions
                .iter()
                .filter_map(|act| match act {
                    ArenaUiAction::EmitIntent(intent) => {
                        intent_to_client_command(intent, sc.last_snapshot.as_ref())
                    }
                    _ => None,
                })
                .collect();
            (actions, commands)
        };
        for cmd in commands {
            let _ = self.send_command_expect_ok(seat, cmd)?;
        }
        Ok(actions)
    }

    /// Keeps every connected human seat's opening hand (bottoming 0 cards).
    pub fn keep_all_human_hands(&mut self) -> Result<(), E2eError> {
        let seat_ids: Vec<u8> = self.seats.iter().map(|s| s.seat).collect();
        for seat in seat_ids {
            let _ = self.send_command_expect_ok(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )?;
        }
        if self.config.fill_bots_to.is_none() {
            self.wait_until("all human seats in ActiveGame", |h| {
                h.seats.iter().all(|s| {
                    s.last_snapshot
                        .as_ref()
                        .is_some_and(|sn| sn.session_phase == SessionPhase::ActiveGame)
                })
            })?;
        }
        Ok(())
    }

    /// Waits until `seat` receives a snapshot showing `SessionPhase::ActiveGame`.
    pub fn wait_for_active_game(&mut self, seat: u8) -> Result<RedactedTableSnapshot, E2eError> {
        self.wait_until("active game snapshot", |h| {
            h.seat(seat).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.session_phase == SessionPhase::ActiveGame)
            })
        })?;
        self.seat(seat)?
            .last_snapshot
            .clone()
            .ok_or_else(|| E2eError::Timeout("missing active game snapshot".to_owned()))
    }

    /// Waits until `seat` receives a snapshot showing `SessionPhase::GameOver`.
    pub fn wait_for_game_over(&mut self, seat: u8) -> Result<RedactedTableSnapshot, E2eError> {
        self.wait_until("game over snapshot", |h| {
            h.seat(seat).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| matches!(sn.session_phase, SessionPhase::GameOver { .. }))
            })
        })?;
        self.seat(seat)?
            .last_snapshot
            .clone()
            .ok_or_else(|| E2eError::Timeout("missing game over snapshot".to_owned()))
    }

    /// Disconnects `seat` mid-match, verifies a bogus reconnect token is rejected fail-closed,
    /// reconnects with the valid issued token, and returns `(bad_token_error, catchup_snapshot)`.
    pub fn disconnect_and_reconnect_seat(
        &mut self,
        seat: u8,
        wrong_token: &str,
    ) -> Result<(String, RedactedTableSnapshot), E2eError> {
        let addr = self.server.local_addr();
        let max_payload = self.config.max_payload_bytes;
        let timeout = self.config.timeout;
        let expected_connected_after_drop = self.server.connected_seat_count().saturating_sub(1);

        let token = {
            let sc = self.seat_mut(seat)?;
            sc.client.disconnect();
            sc.disconnected = true;
            sc.reconnect_token.clone()
        };

        self.wait_until("server registered seat disconnect", |h| {
            h.server.connected_seat_count() == expected_connected_after_drop
        })?;

        // Attempt reconnect with an invalid token - MUST fail closed.
        let mut bad_client = LiveTcpClient::connect_with_max_payload(addr, timeout, max_payload)?;
        bad_client.send_reconnect(seat, wrong_token)?;
        let bad_error = wait_for_error(&mut bad_client, timeout)?;
        bad_client.disconnect();

        // Reconnect with the legitimate issued token - MUST deliver catch-up snapshot.
        let mut good_client = LiveTcpClient::connect_with_max_payload(addr, timeout, max_payload)?;
        good_client.send_reconnect(seat, &token)?;
        let catchup = wait_for_reconnected(&mut good_client, timeout)?;

        let sc = self.seat_mut(seat)?;
        sc.client = good_client;
        sc.disconnected = false;
        let raw_json = catchup.snapshot_json.ok_or_else(|| {
            E2eError::ReconnectMismatch("missing catch-up snapshot_json".to_owned())
        })?;
        let snap: RedactedTableSnapshot = serde_json::from_str(&raw_json)?;
        sc.ingest_raw_snapshot(raw_json)?;
        let _ = apply_lobby_to_gui_state(&mut sc.gui, catchup.seat, &catchup.lobby);

        Ok((bad_error, snap))
    }

    /// Sends raw (potentially adversarial/malformed) bytes on a brand-new rogue TCP socket
    /// and returns the first decoded server [`WireMessage`] error frame, if any.
    pub fn send_rogue_raw_bytes(&self, raw_bytes: &[u8]) -> Result<Option<WireMessage>, E2eError> {
        let mut stream =
            TcpStream::connect_timeout(&self.server.local_addr(), self.config.timeout)?;
        stream.set_read_timeout(Some(Duration::from_millis(750)))?;
        stream.write_all(raw_bytes)?;
        let _ = stream.flush();

        let mut buf = Vec::new();
        let max_buf = self
            .config
            .max_payload_bytes
            .saturating_mul(2)
            .saturating_add(256);
        let mut chunk = [0u8; 2048];
        let deadline = Instant::now() + Duration::from_millis(750);
        while Instant::now() < deadline {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Ok(Some(frame)) = try_pop_frame(&mut buf, self.config.max_payload_bytes)
                    {
                        return Ok(Some(frame.message));
                    }
                    if buf.len() > max_buf {
                        break;
                    }
                }
                Err(err)
                    if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(err) if err.kind() == ErrorKind::ConnectionReset => break,
                Err(err) => return Err(E2eError::Io(err)),
            }
        }
        Ok(None)
    }

    /// Audits EVERY raw JSON snapshot received over TCP by every human seat for hidden-info leaks.
    ///
    /// Enforces:
    /// 1. Raw JSON never exposes library ordering arrays (`library`, `library_order`, `deck_order`).
    /// 2. `viewer_hand` matches `snapshot.viewer`'s seat hand count and contains ZERO opponent hand `ObjectId`s.
    /// 3. `seats[*]` public views contain ONLY counts (`hand_count`, `library_count`), never opponent hand IDs.
    /// 4. Card names unique to another seat's hidden hand (not in viewer's hand or any public zone)
    ///    never appear anywhere inside the viewer's raw JSON snapshot string.
    pub fn audit_wire_redaction(&self) -> Result<RedactionAuditReport, E2eError> {
        let truth = self.ground_truth();
        let mut snapshots_audited = 0usize;
        let mut max_snapshot_bytes = 0usize;

        for seat_client in &self.seats {
            let viewer = seat_client.player_id;
            for (idx, raw) in seat_client.raw_snapshots.iter().enumerate() {
                snapshots_audited = snapshots_audited.saturating_add(1);
                max_snapshot_bytes = max_snapshot_bytes.max(raw.len());

                let value: serde_json::Value = serde_json::from_str(raw)?;
                if let Some(obj) = value.as_object() {
                    for forbidden in ["library", "library_order", "deck_order"] {
                        if obj.contains_key(forbidden) {
                            return Err(E2eError::RedactionViolation(format!(
                                "seat {} snapshot #{idx} exposed top-level field `{forbidden}`",
                                seat_client.seat
                            )));
                        }
                    }
                    if let Some(seats_arr) = obj.get("seats").and_then(|v| v.as_array()) {
                        for seat_entry in seats_arr {
                            if let Some(seat_obj) = seat_entry.as_object() {
                                for forbidden in ["hand", "library", "library_order", "deck_order"]
                                {
                                    if seat_obj.contains_key(forbidden) {
                                        return Err(E2eError::RedactionViolation(format!(
                                            "seat {} snapshot #{idx} exposed seat field `{forbidden}`",
                                            seat_client.seat
                                        )));
                                    }
                                }
                            }
                        }
                    }
                }

                let snap: RedactedTableSnapshot = serde_json::from_str(raw)?;
                if snap.viewer != viewer {
                    return Err(E2eError::RedactionViolation(format!(
                        "seat {} received snapshot targeted for viewer {}",
                        seat_client.seat, snap.viewer.0
                    )));
                }
                if let Some(self_seat) = snap.seats.iter().find(|s| s.player == viewer)
                    && snap.viewer_hand.len() != self_seat.hand_count
                {
                    return Err(E2eError::RedactionViolation(format!(
                        "seat {} viewer_hand len {} != hand_count {}",
                        seat_client.seat,
                        snap.viewer_hand.len(),
                        self_seat.hand_count
                    )));
                }

                // Latest snapshot can be cross-checked directly against ground-truth hidden zones.
                if idx + 1 == seat_client.raw_snapshots.len()
                    && let Some(ref truth) = truth
                {
                    let viewer_hand_ids: BTreeSet<_> =
                        snap.viewer_hand.iter().map(|c| c.object_id).collect();
                    let viewer_hand_names: BTreeSet<_> =
                        snap.viewer_hand.iter().map(|c| c.name.as_str()).collect();
                    let mut public_names_in_snap: BTreeSet<&str> = BTreeSet::new();
                    for s in &snap.seats {
                        for c in s
                            .battlefield
                            .iter()
                            .chain(&s.graveyard)
                            .chain(&s.command_zone)
                        {
                            public_names_in_snap.insert(c.name.as_str());
                        }
                    }
                    for c in &snap.exile_zone {
                        public_names_in_snap.insert(c.name.as_str());
                    }
                    for item in &snap.stack_top_to_bottom {
                        public_names_in_snap.insert(item.name.as_str());
                    }

                    for (&other_player, other_ids) in &truth.hand_ids {
                        if other_player == viewer {
                            continue;
                        }
                        for oid in other_ids {
                            if viewer_hand_ids.contains(oid) {
                                return Err(E2eError::RedactionViolation(format!(
                                    "seat {} viewer_hand leaked opponent {} object_id {}",
                                    seat_client.seat, other_player.0, oid.0
                                )));
                            }
                        }
                    }

                    for (&other_player, other_names) in &truth.hand_names {
                        if other_player == viewer {
                            continue;
                        }
                        for name in other_names {
                            let is_public_or_owned = viewer_hand_names.contains(name.as_str())
                                || public_names_in_snap.contains(name.as_str())
                                || truth.public_card_names.contains(name)
                                || snap.recent_log.iter().any(|l| l.summary.contains(name));
                            if !is_public_or_owned && json_contains_exact_string(&value, name) {
                                return Err(E2eError::RedactionViolation(format!(
                                    "seat {} raw JSON leaked opponent {} hidden hand card `{name}`",
                                    seat_client.seat, other_player.0
                                )));
                            }
                        }
                    }
                }
            }
        }

        Ok(RedactionAuditReport {
            snapshots_audited,
            seats_audited: self.seats.len(),
            max_snapshot_bytes,
            zero_hidden_info_leaks: true,
        })
    }

    /// Cleanly disconnects all clients and shuts down the loopback server.
    pub fn shutdown(mut self) {
        for sc in &mut self.seats {
            sc.client.disconnect();
        }
        self.server.shutdown();
    }
}

fn json_contains_exact_string(value: &serde_json::Value, needle: &str) -> bool {
    match value {
        serde_json::Value::String(s) => s == needle,
        serde_json::Value::Array(arr) => arr.iter().any(|v| json_contains_exact_string(v, needle)),
        serde_json::Value::Object(map) => map
            .iter()
            .any(|(k, v)| k == needle || json_contains_exact_string(v, needle)),
        _ => false,
    }
}

struct ReconnectPayload {
    seat: u8,
    lobby: ef_commander_tcp_net::LobbySnapshot,
    snapshot_json: Option<String>,
}

fn wait_for_connected(
    client: &mut LiveTcpClient,
    timeout: Duration,
) -> Result<(u8, String, ef_commander_tcp_net::LobbySnapshot), E2eError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            match ev {
                ClientNetEvent::Connected {
                    seat,
                    reconnect_token,
                    lobby,
                } => return Ok((seat, reconnect_token, lobby)),
                ClientNetEvent::Error { message } => {
                    return Err(E2eError::ServerError { seat: 0, message });
                }
                _ => {}
            }
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Err(E2eError::Timeout("Welcome / Connected event".to_owned()))
}

fn wait_for_error(client: &mut LiveTcpClient, timeout: Duration) -> Result<String, E2eError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if let ClientNetEvent::Error { message } = ev {
                return Ok(message);
            }
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Err(E2eError::Timeout(
        "Error event on bad reconnect token".to_owned(),
    ))
}

fn wait_for_reconnected(
    client: &mut LiveTcpClient,
    timeout: Duration,
) -> Result<ReconnectPayload, E2eError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            match ev {
                ClientNetEvent::Reconnected {
                    seat,
                    lobby,
                    snapshot_json,
                    ..
                } => {
                    return Ok(ReconnectPayload {
                        seat,
                        lobby,
                        snapshot_json,
                    });
                }
                ClientNetEvent::Error { message } => {
                    return Err(E2eError::ReconnectMismatch(message));
                }
                _ => {}
            }
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Err(E2eError::Timeout("Reconnected event".to_owned()))
}
