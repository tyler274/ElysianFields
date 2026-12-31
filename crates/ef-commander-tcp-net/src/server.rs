//! Multi-client `EFNT`-framed TCP pod server with seat auth, reconnect tokens,
//! fail-closed validation, and strictly per-seat snapshot fan-out.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::codec::{
    MAX_JSON_NESTING_DEPTH, SERVER_SEAT_ID, TcpNetError, WireMessage, encode_wire_frame,
    try_pop_frame, validate_display_text, validate_json_nesting_depth,
};
use crate::types::{LobbySnapshot, PodCommandHandler, ServerConfig, ServerLimits};

const READ_CHUNK_BYTES: usize = 4096;
const MAX_FIELD_LEN: usize = 128;
const MAX_OUTBOUND_BUF_MULTIPLIER: usize = 4;
const MAX_ACCEPTS_PER_TICK: usize = 16;

#[derive(Debug)]
struct SeatAuth {
    token: String,
    ready: bool,
    connected: bool,
    conn_id: Option<u64>,
}

#[derive(Debug)]
struct ClientConn {
    stream: TcpStream,
    seat: Option<u8>,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    next_seq: u64,
    last_client_seq: u64,
    has_seen_client_seq: bool,
    accepted_at: Instant,
    last_rx_at: Instant,
    close_after_flush: bool,
    force_drop: bool,
}

impl ClientConn {
    fn new(stream: TcpStream) -> Self {
        let now = Instant::now();
        Self {
            stream,
            seat: None,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
            next_seq: 1,
            last_client_seq: 0,
            has_seen_client_seq: false,
            accepted_at: now,
            last_rx_at: now,
            close_after_flush: false,
            force_drop: false,
        }
    }

    fn queue_message(&mut self, msg: &WireMessage, max_payload_bytes: usize) {
        let max_write_buf = max_payload_bytes.saturating_mul(MAX_OUTBOUND_BUF_MULTIPLIER);
        let seq = self.next_seq;
        match encode_wire_frame(
            SERVER_SEAT_ID,
            seq,
            self.last_client_seq,
            msg,
            max_payload_bytes,
        ) {
            Ok(bytes) => {
                if self.write_buf.len().saturating_add(bytes.len()) > max_write_buf {
                    eprintln!(
                        "ef-commander-tcp-net: outbound write buffer cap ({max_write_buf} bytes) exceeded for seat {:?}; dropping slow reader",
                        self.seat
                    );
                    self.force_drop = true;
                    return;
                }
                self.next_seq = self.next_seq.saturating_add(1);
                self.write_buf.extend_from_slice(&bytes);
            }
            Err(encode_err) => {
                eprintln!(
                    "ef-commander-tcp-net: failed to encode outbound frame for seat {:?}: {encode_err}; closing connection",
                    self.seat
                );
                if !matches!(msg, WireMessage::Error { .. }) {
                    let err_msg = WireMessage::Error {
                        message: format!("outbound frame encoding failed: {encode_err}"),
                    };
                    if let Ok(err_bytes) = encode_wire_frame(
                        SERVER_SEAT_ID,
                        seq,
                        self.last_client_seq,
                        &err_msg,
                        max_payload_bytes,
                    ) && self.write_buf.len().saturating_add(err_bytes.len()) <= max_write_buf
                    {
                        self.next_seq = self.next_seq.saturating_add(1);
                        self.write_buf.extend_from_slice(&err_bytes);
                    }
                }
                self.close_after_flush = true;
            }
        }
    }

    fn flush(&mut self) -> Result<bool, std::io::Error> {
        let mut wrote_any = false;
        while !self.write_buf.is_empty() {
            match self.stream.write(&self.write_buf) {
                Ok(0) => {
                    return Err(std::io::Error::new(
                        ErrorKind::WriteZero,
                        "socket closed during write",
                    ));
                }
                Ok(written) => {
                    wrote_any = true;
                    self.write_buf.drain(..written);
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            }
        }
        Ok(wrote_any)
    }
}

struct ServerShared {
    shutdown: AtomicBool,
    running: AtomicBool,
    connected_seats: AtomicUsize,
    rejected_frames: AtomicU64,
}

struct ReactorState<H: PodCommandHandler + Send + 'static> {
    listener: TcpListener,
    config: ServerConfig,
    limits: ServerLimits,
    handler: H,
    shared: Arc<ServerShared>,
    conns: BTreeMap<u64, ClientConn>,
    seats: [Option<SeatAuth>; 4],
    next_conn_id: u64,
    server_seq: u64,
    token_nonce: u64,
    last_bot_step: Instant,
}

impl<H: PodCommandHandler + Send + 'static> ReactorState<H> {
    fn run(mut self) {
        while !self.shared.shutdown.load(Ordering::Acquire) {
            let mut did_work = false;
            did_work |= self.accept_pending();
            did_work |= self.service_clients();
            did_work |= self.maybe_step_bots();

            if !did_work {
                thread::sleep(self.config.poll_interval);
            }
        }

        // Best-effort graceful shutdown notification before closing sockets.
        let shutdown_msg = WireMessage::ServerShuttingDown;
        let max_bytes = self.config.max_payload_bytes;
        for conn in self.conns.values_mut() {
            conn.queue_message(&shutdown_msg, max_bytes);
            let _ = conn.flush();
        }
        self.conns.clear();
        for seat_auth in self.seats.iter_mut().flatten() {
            seat_auth.conn_id = None;
            seat_auth.connected = false;
        }
        self.update_connected_count();
        self.shared.running.store(false, Ordering::Release);
    }

    fn accept_pending(&mut self) -> bool {
        let mut accepted_any = false;
        for _ in 0..MAX_ACCEPTS_PER_TICK {
            match self.listener.accept() {
                Ok((stream, _peer)) => {
                    if self.conns.len() >= self.limits.max_concurrent_connections {
                        let _ = stream;
                        continue;
                    }
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    let id = self.next_conn_id;
                    self.next_conn_id = self.next_conn_id.saturating_add(1);
                    self.conns.insert(id, ClientConn::new(stream));
                    accepted_any = true;
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_accept_err) => break,
            }
        }
        accepted_any
    }

    fn service_clients(&mut self) -> bool {
        let mut did_work = false;
        let conn_ids: Vec<u64> = self.conns.keys().copied().collect();
        let mut drop_list: Vec<(u64, bool)> = Vec::new();
        let mut incoming: Vec<(u64, u8, u64, WireMessage)> = Vec::new();
        let mut reject_msgs: Vec<(u64, String)> = Vec::new();

        let now = Instant::now();
        for id in conn_ids {
            let Some(conn) = self.conns.get_mut(&id) else {
                continue;
            };

            // Reap idle or slow-drip unauthenticated connections (slowloris protection).
            if conn.seat.is_none() && !self.limits.unauth_idle_timeout.is_zero() {
                let idle_expired = now.saturating_duration_since(conn.last_rx_at)
                    >= self.limits.unauth_idle_timeout;
                let lifetime_expired = now.saturating_duration_since(conn.accepted_at)
                    >= self.limits.unauth_idle_timeout.saturating_mul(2);
                if idle_expired || lifetime_expired {
                    reject_msgs.push((id, "unauthenticated connection timed out".to_string()));
                    drop_list.push((id, false));
                    continue;
                }
            }

            let mut buf = [0u8; READ_CHUNK_BYTES];
            let mut read_failed = false;
            let mut graceful_eof = false;
            loop {
                match conn.stream.read(&mut buf) {
                    Ok(0) => {
                        graceful_eof = true;
                        break;
                    }
                    Ok(read_n) => {
                        did_work = true;
                        conn.last_rx_at = Instant::now();
                        conn.read_buf.extend_from_slice(&buf[..read_n]);
                        // Cap buffer accumulation against unframed flooding while permitting coalesced frames.
                        if conn.read_buf.len()
                            > self
                                .config
                                .max_payload_bytes
                                .saturating_mul(4)
                                .saturating_add(256)
                        {
                            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                            reject_msgs.push((id, "frame buffer exceeded limit".to_string()));
                            read_failed = true;
                            break;
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_read_err) => {
                        read_failed = true;
                        break;
                    }
                }
            }

            if read_failed {
                drop_list.push((id, true));
                continue;
            }

            // Decode and validate all buffered EFNT frames for this connection before
            // enqueuing any of them, preventing pipelined pre-error frames from executing.
            let mut frame_error: Option<String> = None;
            let mut conn_incoming: Vec<(u64, u8, u64, WireMessage)> = Vec::new();
            let mut pending_last_seq = conn.last_client_seq;
            let mut pending_has_seq = conn.has_seen_client_seq;
            loop {
                match try_pop_frame(&mut conn.read_buf, self.config.max_payload_bytes) {
                    Ok(Some(frame)) => {
                        did_work = true;
                        if pending_has_seq && frame.header.seq <= pending_last_seq {
                            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                            frame_error = Some(format!(
                                "non-monotonic sequence number: got {}, expected > {pending_last_seq}",
                                frame.header.seq
                            ));
                            break;
                        }
                        pending_has_seq = true;
                        pending_last_seq = frame.header.seq;
                        conn_incoming.push((
                            id,
                            frame.header.seat_id,
                            frame.header.seq,
                            frame.message,
                        ));
                    }
                    Ok(None) => break,
                    Err(err) => {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        frame_error = Some(err.to_string());
                        break;
                    }
                }
            }

            if let Some(msg) = frame_error {
                reject_msgs.push((id, msg));
                drop_list.push((id, true));
                continue;
            }

            conn.has_seen_client_seq = pending_has_seq;
            conn.last_client_seq = pending_last_seq;
            incoming.extend(conn_incoming);

            if graceful_eof {
                drop_list.push((id, true));
            }
        }

        // Send fail-closed error frames before disconnecting bad peers.
        let max_bytes = self.config.max_payload_bytes;
        for (id, message) in reject_msgs {
            if let Some(conn) = self.conns.get_mut(&id) {
                conn.queue_message(&WireMessage::Error { message }, max_bytes);
                let _ = conn.flush();
            }
        }

        // Process decoded messages sequentially in arrival order.
        for (conn_id, header_seat, _seq, message) in incoming {
            if !self.conns.contains_key(&conn_id) {
                continue;
            }
            if let Some(close_reason) = self.handle_message(conn_id, header_seat, message) {
                if let Some(conn) = self.conns.get_mut(&conn_id) {
                    conn.queue_message(
                        &WireMessage::Error {
                            message: close_reason,
                        },
                        max_bytes,
                    );
                    let _ = conn.flush();
                }
                drop_list.push((conn_id, true));
            }
        }

        // Flush outbound buffers and collect closed connections.
        let remaining_ids: Vec<u64> = self.conns.keys().copied().collect();
        for id in remaining_ids {
            if let Some(conn) = self.conns.get_mut(&id) {
                if conn.force_drop {
                    drop_list.push((id, true));
                    continue;
                }
                match conn.flush() {
                    Ok(wrote) => {
                        did_work |= wrote;
                        if conn.close_after_flush && conn.write_buf.is_empty() {
                            drop_list.push((id, true));
                        }
                    }
                    Err(_write_err) => {
                        drop_list.push((id, true));
                    }
                }
            }
        }

        for (id, notify_peers) in drop_list {
            self.disconnect_conn(id, notify_peers);
        }

        did_work
    }

    fn handle_message(
        &mut self,
        conn_id: u64,
        header_seat: u8,
        message: WireMessage,
    ) -> Option<String> {
        let auth_seat = self.conns.get(&conn_id).and_then(|c| c.seat);

        // Enforce strict header seat matching on authenticated connections.
        if let Some(bound_seat) = auth_seat
            && header_seat != bound_seat
        {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some(format!(
                "seat header mismatch: authenticated as seat {bound_seat}, frame claimed {header_seat}"
            ));
        }

        match message {
            WireMessage::Join { name, deck_id } => {
                if auth_seat.is_some() {
                    return Some("connection already joined a seat".to_string());
                }
                self.handle_join(conn_id, header_seat, name, deck_id)
            }
            WireMessage::Reconnect { seat, token } => {
                if auth_seat.is_some() {
                    return Some("connection already bound to a seat".to_string());
                }
                self.handle_reconnect(conn_id, header_seat, seat, token)
            }
            WireMessage::SetReady { ready } => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before setting ready".to_string());
                };
                if self.handler.is_match_started() {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: "cannot change ready state after match has started".to_string(),
                        },
                    );
                    return None;
                }
                if let Some(seat_auth) = self.seats[usize::from(seat)].as_mut() {
                    seat_auth.ready = ready;
                }
                self.broadcast_lobby();
                None
            }
            WireMessage::StartMatch => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before starting match".to_string());
                };
                match self.handler.on_start_match(seat) {
                    Ok(()) => {
                        self.broadcast_lobby();
                        self.fanout_match_started();
                    }
                    Err(reason) => {
                        self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    }
                }
                None
            }
            WireMessage::RequestRematch => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before requesting rematch".to_string());
                };
                let host_seat = self.merged_lobby_snapshot().host_seat.unwrap_or(0);
                if seat != host_seat {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: format!(
                                "only host seat {host_seat} may request a rematch (requester {seat})"
                            ),
                        },
                    );
                    return None;
                }
                match self.handler.on_request_rematch(seat) {
                    Ok(()) => {
                        self.broadcast_lobby();
                        self.fanout_match_started();
                    }
                    Err(reason) => {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    }
                }
                None
            }
            WireMessage::UpdateLobbyRuleset { ruleset_json } => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before updating ruleset".to_string());
                };
                if self.handler.is_match_started() {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: "cannot modify ruleset after match has started".to_string(),
                        },
                    );
                    return None;
                }
                let admin_seat = self.merged_lobby_snapshot().host_seat.unwrap_or(0);
                if seat != admin_seat {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    let reason = format!(
                        "unauthorized ruleset update: only lobby admin seat {admin_seat} may modify Rule-0 (got seat {seat})"
                    );
                    self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    return None;
                }
                if let Err(err) =
                    validate_json_nesting_depth(ruleset_json.as_bytes(), MAX_JSON_NESTING_DEPTH)
                {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: format!("invalid ruleset json: {err}"),
                        },
                    );
                    return None;
                }
                match self.handler.on_update_ruleset(seat, &ruleset_json) {
                    Ok(effective_json) => {
                        self.broadcast_all(&WireMessage::RulesetUpdated {
                            ruleset_json: effective_json,
                        });
                        self.broadcast_lobby();
                    }
                    Err(reason) => {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    }
                }
                None
            }
            WireMessage::SubmitCustomDeck { deck_json } => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before submitting a deck".to_string());
                };
                if self.handler.is_match_started() {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: "cannot submit a custom deck after match has started"
                                .to_string(),
                        },
                    );
                    return None;
                }
                if let Err(err) =
                    validate_json_nesting_depth(deck_json.as_bytes(), MAX_JSON_NESTING_DEPTH)
                {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: format!("invalid deck json: {err}"),
                        },
                    );
                    return None;
                }
                match self.handler.on_submit_custom_deck(seat, &deck_json) {
                    Ok((deck_id, deck_name)) => {
                        self.broadcast_all(&WireMessage::CustomDeckAccepted {
                            seat,
                            deck_id,
                            deck_name,
                        });
                        self.broadcast_lobby();
                    }
                    Err(reason) => {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    }
                }
                None
            }
            WireMessage::Command { payload_json } => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("must join or reconnect before sending commands".to_string());
                };
                if let Err(err) =
                    validate_json_nesting_depth(payload_json.as_bytes(), MAX_JSON_NESTING_DEPTH)
                {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: format!("invalid command json: {err}"),
                        },
                    );
                    return None;
                }
                match self.handler.on_command(seat, &payload_json) {
                    Ok(()) => {
                        self.fanout_snapshots();
                    }
                    Err(reason) => {
                        self.send_to_conn(conn_id, &WireMessage::CommandRejected { reason });
                    }
                }
                None
            }
            WireMessage::PoliticsAction { payload_json } => {
                let Some(seat) = auth_seat else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some(
                        "must join or reconnect before sending politics action".to_string(),
                    );
                };
                if payload_json.len() > 2_048 || !payload_json.is_ascii() {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: "politics payload must be pure ASCII and <= 2048 bytes"
                                .to_string(),
                        },
                    );
                    return None;
                }
                if let Err(err) =
                    validate_json_nesting_depth(payload_json.as_bytes(), MAX_JSON_NESTING_DEPTH)
                {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: format!("invalid politics json: {err}"),
                        },
                    );
                    return None;
                }
                let parsed: Result<serde_json::Value, _> = serde_json::from_str(&payload_json);
                if !matches!(parsed, Ok(serde_json::Value::Object(_))) {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    self.send_to_conn(
                        conn_id,
                        &WireMessage::CommandRejected {
                            reason: "politics payload must be a valid JSON object".to_string(),
                        },
                    );
                    return None;
                }
                self.broadcast_all(&WireMessage::PoliticsBroadcast {
                    from_seat: seat,
                    payload_json,
                });
                None
            }
            WireMessage::Ping { nonce } => {
                self.send_to_conn(conn_id, &WireMessage::Pong { nonce });
                None
            }
            WireMessage::Leave => {
                self.disconnect_conn(conn_id, true);
                None
            }
            // Server-to-client variants are never valid inbound client messages.
            WireMessage::Welcome { .. }
            | WireMessage::Reconnected { .. }
            | WireMessage::LobbyUpdate { .. }
            | WireMessage::MatchStarted { .. }
            | WireMessage::Snapshot { .. }
            | WireMessage::CommandRejected { .. }
            | WireMessage::RulesetUpdated { .. }
            | WireMessage::CustomDeckAccepted { .. }
            | WireMessage::PeerDisconnected { .. }
            | WireMessage::PeerReconnected { .. }
            | WireMessage::PoliticsBroadcast { .. }
            | WireMessage::Pong { .. }
            | WireMessage::Error { .. }
            | WireMessage::ServerShuttingDown => {
                self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                Some("unexpected server-only message received from client".to_string())
            }
        }
    }

    fn handle_join(
        &mut self,
        conn_id: u64,
        header_seat: u8,
        name: String,
        deck_id: String,
    ) -> Option<String> {
        if header_seat != SERVER_SEAT_ID {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some("pre-join frame must use unassigned seat header 0xFF".to_string());
        }
        let trimmed_name = match validate_display_text(&name, "player name", MAX_FIELD_LEN) {
            Ok(valid) => valid,
            Err(reason) => {
                self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                return Some(reason);
            }
        };
        let trimmed_deck = match validate_display_text(&deck_id, "deck_id", MAX_FIELD_LEN) {
            Ok(valid) => valid,
            Err(reason) => {
                self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                return Some(reason);
            }
        };
        if self.handler.is_match_started() {
            return Some("match already started".to_string());
        }

        let max_seats = usize::from(self.config.max_seats);
        let Some(seat_idx) = (0..max_seats).find(|&idx| self.seats[idx].is_none()) else {
            return Some("pod is full".to_string());
        };
        let seat = seat_idx as u8;

        if let Err(err) =
            self.handler
                .on_join(seat, trimmed_name.to_string(), trimmed_deck.to_string())
        {
            return Some(err);
        }

        let token = self.generate_unique_token(seat);
        self.seats[seat_idx] = Some(SeatAuth {
            token: token.clone(),
            ready: false,
            connected: true,
            conn_id: Some(conn_id),
        });
        if let Some(conn) = self.conns.get_mut(&conn_id) {
            conn.seat = Some(seat);
        }
        self.update_connected_count();

        let lobby = self.merged_lobby_snapshot();
        self.send_to_conn(
            conn_id,
            &WireMessage::Welcome {
                seat,
                reconnect_token: token,
                lobby: lobby.clone(),
            },
        );
        if let Some(ruleset_json) = self.handler.ruleset_json() {
            self.send_to_conn(conn_id, &WireMessage::RulesetUpdated { ruleset_json });
        }
        self.broadcast_to_others(conn_id, &WireMessage::LobbyUpdate { lobby });
        None
    }

    fn handle_reconnect(
        &mut self,
        conn_id: u64,
        header_seat: u8,
        seat: u8,
        token: String,
    ) -> Option<String> {
        let seat_idx = usize::from(seat);
        if seat_idx >= usize::from(self.config.max_seats) {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some(format!("invalid reconnect seat: {seat}"));
        }
        if header_seat != seat && header_seat != SERVER_SEAT_ID {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some("reconnect header seat does not match requested seat".to_string());
        }

        if token.is_empty() || token.len() > MAX_FIELD_LEN {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some("invalid seat or reconnect token".to_string());
        }

        let Some(expected_token) = self.seats[seat_idx].as_ref().map(|s| s.token.clone()) else {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some("invalid seat or reconnect token".to_string());
        };
        if !constant_time_eq(expected_token.as_bytes(), token.as_bytes()) {
            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
            return Some("invalid seat or reconnect token".to_string());
        }

        // Evict any stale socket previously holding this seat without firing a bogus disconnect.
        let old_conn_id = self.seats[seat_idx].as_ref().and_then(|s| s.conn_id);
        if let Some(stale_id) = old_conn_id
            && stale_id != conn_id
        {
            self.conns.remove(&stale_id);
        }

        if let Some(seat_auth) = self.seats[seat_idx].as_mut() {
            seat_auth.connected = true;
            seat_auth.conn_id = Some(conn_id);
        }
        if let Some(conn) = self.conns.get_mut(&conn_id) {
            conn.seat = Some(seat);
        }
        self.update_connected_count();

        let match_started = self.handler.is_match_started();
        let snapshot_json = if match_started {
            Some(self.handler.snapshot_json_for_seat(seat))
        } else {
            None
        };
        let lobby = self.merged_lobby_snapshot();

        self.send_to_conn(
            conn_id,
            &WireMessage::Reconnected {
                seat,
                reconnect_token: expected_token,
                lobby: lobby.clone(),
                match_started,
                snapshot_json,
            },
        );
        if let Some(ruleset_json) = self.handler.ruleset_json() {
            self.send_to_conn(conn_id, &WireMessage::RulesetUpdated { ruleset_json });
        }
        self.broadcast_to_others(conn_id, &WireMessage::PeerReconnected { seat });
        self.broadcast_to_others(conn_id, &WireMessage::LobbyUpdate { lobby });
        None
    }

    fn disconnect_conn(&mut self, conn_id: u64, notify_peers: bool) {
        let Some(conn) = self.conns.remove(&conn_id) else {
            return;
        };
        if let Some(seat) = conn.seat {
            let seat_idx = usize::from(seat);
            let match_started = self.handler.is_match_started();
            let mut became_disconnected = false;
            if let Some(seat_auth) = self.seats[seat_idx].as_ref()
                && seat_auth.conn_id == Some(conn_id)
            {
                became_disconnected = true;
            }
            if became_disconnected {
                if match_started {
                    if let Some(seat_auth) = self.seats[seat_idx].as_mut() {
                        seat_auth.conn_id = None;
                        seat_auth.connected = false;
                    }
                } else {
                    // Pre-start leave/disconnect frees the seat slot and clears its reconnect token.
                    self.seats[seat_idx] = None;
                    self.handler.on_leave(seat);
                }
            }
            self.update_connected_count();
            if notify_peers && became_disconnected {
                self.broadcast_all(&WireMessage::PeerDisconnected { seat });
                self.broadcast_lobby();
            }
        }
    }

    fn maybe_step_bots(&mut self) -> bool {
        if !self.handler.is_match_started() {
            return false;
        }
        if self.last_bot_step.elapsed() < self.config.bot_step_interval {
            return false;
        }
        self.last_bot_step = Instant::now();
        let mut stepped = false;
        for _ in 0..self.config.max_bot_steps_per_tick {
            if self.handler.step_bots() {
                stepped = true;
            } else {
                break;
            }
        }
        if stepped {
            self.fanout_snapshots();
        }
        stepped
    }

    fn merged_lobby_snapshot(&self) -> LobbySnapshot {
        let mut lobby = self.handler.lobby_snapshot();
        lobby.max_seats = self.config.max_seats;
        if lobby.pod_id.is_empty() {
            lobby.pod_id = self.config.pod_id.clone();
        }
        let match_started = self.handler.is_match_started();
        for seat_view in &mut lobby.seats {
            let idx = usize::from(seat_view.seat);
            if idx < self.seats.len() {
                if let Some(auth) = &self.seats[idx] {
                    seat_view.connected = auth.connected;
                    seat_view.ready = auth.ready;
                } else if !match_started && !seat_view.is_bot {
                    seat_view.connected = false;
                    seat_view.ready = false;
                }
            }
        }
        if !match_started {
            let host_is_active = lobby
                .host_seat
                .is_some_and(|hs| self.seats.get(usize::from(hs)).is_some_and(Option::is_some));
            if !host_is_active {
                lobby.host_seat = self
                    .seats
                    .iter()
                    .enumerate()
                    .find_map(|(idx, entry)| entry.as_ref().map(|_| idx as u8));
            }
        }
        lobby
    }

    fn broadcast_lobby(&mut self) {
        let lobby = self.merged_lobby_snapshot();
        self.broadcast_all(&WireMessage::LobbyUpdate { lobby });
    }

    fn fanout_match_started(&mut self) {
        let max_bytes = self.config.max_payload_bytes;
        let targets: Vec<(u64, u8)> = self
            .conns
            .iter()
            .filter_map(|(&id, c)| c.seat.map(|seat| (id, seat)))
            .collect();
        for (conn_id, seat) in targets {
            let snapshot_json = self.handler.snapshot_json_for_seat(seat);
            if let Some(conn) = self.conns.get_mut(&conn_id) {
                conn.queue_message(&WireMessage::MatchStarted { snapshot_json }, max_bytes);
            }
        }
    }

    fn fanout_snapshots(&mut self) {
        self.server_seq = self.server_seq.saturating_add(1);
        let seq = self.server_seq;
        let max_bytes = self.config.max_payload_bytes;
        let targets: Vec<(u64, u8)> = self
            .conns
            .iter()
            .filter_map(|(&id, c)| c.seat.map(|seat| (id, seat)))
            .collect();
        for (conn_id, seat) in targets {
            let snapshot_json = self.handler.snapshot_json_for_seat(seat);
            if let Some(conn) = self.conns.get_mut(&conn_id) {
                conn.queue_message(&WireMessage::Snapshot { seq, snapshot_json }, max_bytes);
            }
        }
    }

    fn send_to_conn(&mut self, conn_id: u64, message: &WireMessage) {
        if let Some(conn) = self.conns.get_mut(&conn_id) {
            conn.queue_message(message, self.config.max_payload_bytes);
        }
    }

    fn broadcast_all(&mut self, message: &WireMessage) {
        let max_bytes = self.config.max_payload_bytes;
        for conn in self.conns.values_mut() {
            if conn.seat.is_some() {
                conn.queue_message(message, max_bytes);
            }
        }
    }

    fn broadcast_to_others(&mut self, excluded_conn_id: u64, message: &WireMessage) {
        let max_bytes = self.config.max_payload_bytes;
        for (&id, conn) in &mut self.conns {
            if id != excluded_conn_id && conn.seat.is_some() {
                conn.queue_message(message, max_bytes);
            }
        }
    }

    fn update_connected_count(&self) {
        let count = self
            .seats
            .iter()
            .filter(|entry| entry.as_ref().is_some_and(|s| s.connected))
            .count();
        self.shared.connected_seats.store(count, Ordering::Release);
    }

    fn generate_unique_token(&mut self, seat: u8) -> String {
        loop {
            self.token_nonce = self.token_nonce.saturating_add(1);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let mut h1 = RandomState::new().build_hasher();
            h1.write_u8(seat);
            h1.write_u64(self.token_nonce);
            h1.write_u128(nanos);
            let mut h2 = RandomState::new().build_hasher();
            h2.write_u64(h1.finish());
            h2.write_u64(self.next_conn_id);
            let token = format!("{:016x}{:016x}", h1.finish(), h2.finish());
            let exists = self
                .seats
                .iter()
                .any(|entry| entry.as_ref().is_some_and(|s| s.token == token));
            if !exists {
                return token;
            }
        }
    }
}

/// Constant-time equality comparison for reconnect tokens.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Authoritative multi-client `EFNT`-framed TCP server hosting a single Commander pod.
pub struct LiveTcpPodServer {
    local_addr: SocketAddr,
    shared: Arc<ServerShared>,
    worker: Option<JoinHandle<()>>,
}

impl LiveTcpPodServer {
    /// Binds a real `TcpListener` on `bind_addr` (supports `"127.0.0.1:0"` ephemeral ports)
    /// using default [`ServerConfig`].
    pub fn bind<H: PodCommandHandler + Send + 'static>(
        bind_addr: SocketAddr,
        handler: H,
    ) -> Result<Self, TcpNetError> {
        Self::bind_with_config(bind_addr, ServerConfig::default(), handler)
    }

    /// Binds a real `TcpListener` on `bind_addr` with custom [`ServerConfig`]
    /// and default [`ServerLimits`].
    pub fn bind_with_config<H: PodCommandHandler + Send + 'static>(
        bind_addr: SocketAddr,
        config: ServerConfig,
        handler: H,
    ) -> Result<Self, TcpNetError> {
        Self::bind_with_config_and_limits(bind_addr, config, ServerLimits::default(), handler)
    }

    /// Binds a real `TcpListener` on `bind_addr` with custom [`ServerConfig`] and [`ServerLimits`].
    pub fn bind_with_config_and_limits<H: PodCommandHandler + Send + 'static>(
        bind_addr: SocketAddr,
        config: ServerConfig,
        limits: ServerLimits,
        handler: H,
    ) -> Result<Self, TcpNetError> {
        if !(1..=4).contains(&config.max_seats) {
            return Err(TcpNetError::Protocol(format!(
                "max_seats must be 1..=4, got {}",
                config.max_seats
            )));
        }
        if config.max_payload_bytes == 0 {
            return Err(TcpNetError::Protocol(
                "max_payload_bytes must be greater than zero".to_string(),
            ));
        }
        if limits.max_concurrent_connections == 0 {
            return Err(TcpNetError::Protocol(
                "max_concurrent_connections must be greater than zero".to_string(),
            ));
        }

        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;

        let shared = Arc::new(ServerShared {
            shutdown: AtomicBool::new(false),
            running: AtomicBool::new(true),
            connected_seats: AtomicUsize::new(0),
            rejected_frames: AtomicU64::new(0),
        });

        let reactor = ReactorState {
            listener,
            config,
            limits,
            handler,
            shared: Arc::clone(&shared),
            conns: BTreeMap::new(),
            seats: [None, None, None, None],
            next_conn_id: 1,
            server_seq: 0,
            token_nonce: 0,
            last_bot_step: Instant::now(),
        };

        let worker = thread::Builder::new()
            .name("ef-commander-tcp-server".to_string())
            .spawn(move || reactor.run())?;

        Ok(Self {
            local_addr,
            shared,
            worker: Some(worker),
        })
    }

    /// Returns the actual bound socket address (resolves port `0` to the assigned port).
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns `true` while the server reactor thread is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    /// Returns the number of currently connected authenticated seats.
    #[must_use]
    pub fn connected_seat_count(&self) -> usize {
        self.shared.connected_seats.load(Ordering::Acquire)
    }

    /// Returns the cumulative count of frames rejected fail-closed by the server.
    #[must_use]
    pub fn rejected_frame_count(&self) -> u64 {
        self.shared.rejected_frames.load(Ordering::Acquire)
    }

    /// Signals the reactor loop to stop, notifies clients, and joins the server thread cleanly.
    pub fn shutdown(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.shared.running.store(false, Ordering::Release);
    }
}

impl Drop for LiveTcpPodServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
