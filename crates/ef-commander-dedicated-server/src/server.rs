//! Hardened multi-room `std::net` `EFNT`-framed dedicated Commander TCP server.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{SERVER_SEAT_ID, TcpNetError};

use crate::protocol::{
    DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedServerMsg, RoomId, encode_server_frame,
    try_pop_client_frame,
};
use crate::room::RoomState;

/// Default maximum concurrent isolated rooms hosted by [`DedicatedCommanderServer`].
pub const DEFAULT_MAX_ROOMS: usize = 32;

/// Default maximum concurrent TCP connections accepted by [`DedicatedCommanderServer`].
pub const DEFAULT_MAX_CONNECTIONS: usize = 128;

/// Default idle timeout before unauthenticated/idle connections are reaped (slowloris defense).
pub const DEFAULT_UNAUTH_IDLE_TIMEOUT: Duration = Duration::from_secs(5);

const READ_CHUNK_BYTES: usize = 4096;
const MAX_OUTBOUND_BUF_MULTIPLIER: usize = 8;
const MAX_ACCEPTS_PER_TICK: usize = 16;

/// Configuration and hardening limits for [`DedicatedCommanderServer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedicatedServerConfig {
    /// Maximum number of concurrent isolated rooms.
    pub max_rooms: usize,
    /// Maximum concurrent TCP connections accepted by the listener.
    pub max_connections: usize,
    /// Maximum byte length permitted for a single `EFNT` frame payload.
    pub max_payload_bytes: usize,
    /// Idle timeout for connections that have not yet sent any valid frame.
    pub unauth_idle_timeout: Duration,
    /// Idle sleep interval for the non-blocking reactor loop.
    pub poll_interval: Duration,
    /// Interval between AI bot driver ticks.
    pub bot_step_interval: Duration,
    /// Maximum bot actions executed per room per tick.
    pub max_bot_steps_per_tick: usize,
    /// Interval between chess-clock and auto-yield ticks.
    pub clock_tick_interval: Duration,
}

impl Default for DedicatedServerConfig {
    fn default() -> Self {
        Self {
            max_rooms: DEFAULT_MAX_ROOMS,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_payload_bytes: DEFAULT_MAX_PAYLOAD_BYTES,
            unauth_idle_timeout: DEFAULT_UNAUTH_IDLE_TIMEOUT,
            poll_interval: Duration::from_millis(2),
            bot_step_interval: Duration::from_millis(25),
            max_bot_steps_per_tick: 12,
            clock_tick_interval: Duration::from_millis(50),
        }
    }
}

#[derive(Debug, Clone)]
enum ConnRole {
    LobbyBrowser,
    Player {
        room_id: RoomId,
        seat: u8,
    },
    Spectator {
        room_id: RoomId,
        spectator_id: String,
    },
}

struct ClientConn {
    stream: TcpStream,
    role: ConnRole,
    has_authenticated_activity: bool,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    next_seq: u64,
    last_client_seq: Option<u64>,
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
            role: ConnRole::LobbyBrowser,
            has_authenticated_activity: false,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
            next_seq: 1,
            last_client_seq: None,
            accepted_at: now,
            last_rx_at: now,
            close_after_flush: false,
            force_drop: false,
        }
    }

    fn bound_seat(&self) -> Option<u8> {
        match self.role {
            ConnRole::Player { seat, .. } => Some(seat),
            ConnRole::LobbyBrowser | ConnRole::Spectator { .. } => None,
        }
    }

    fn queue_message(&mut self, msg: &DedicatedServerMsg, max_payload_bytes: usize) {
        let max_write_buf = max_payload_bytes.saturating_mul(MAX_OUTBOUND_BUF_MULTIPLIER);
        let seq = self.next_seq;
        let ack = self.last_client_seq.unwrap_or(0);
        match encode_server_frame(seq, ack, msg, max_payload_bytes) {
            Ok(bytes) => {
                if self.write_buf.len().saturating_add(bytes.len()) > max_write_buf {
                    self.force_drop = true;
                    return;
                }
                self.next_seq = self.next_seq.saturating_add(1);
                self.write_buf.extend_from_slice(&bytes);
            }
            Err(encode_err) => {
                if !matches!(msg, DedicatedServerMsg::Error { .. }) {
                    let err_msg = DedicatedServerMsg::Error {
                        message: format!("outbound frame encoding failed: {encode_err}"),
                    };
                    if let Ok(err_bytes) =
                        encode_server_frame(seq, ack, &err_msg, max_payload_bytes)
                        && self.write_buf.len().saturating_add(err_bytes.len()) <= max_write_buf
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
                    let _ = self.write_buf.drain(..written);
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
    room_count: AtomicUsize,
    connection_count: AtomicUsize,
    rejected_frames: AtomicU64,
}

struct ReactorState {
    listener: TcpListener,
    config: DedicatedServerConfig,
    shared: Arc<ServerShared>,
    conns: BTreeMap<u64, ClientConn>,
    rooms: BTreeMap<RoomId, RoomState>,
    next_conn_id: u64,
    next_room_num: u64,
    seed_counter: u64,
    last_bot_step: Instant,
    last_clock_tick: Instant,
}

impl ReactorState {
    fn run(mut self) {
        while !self.shared.shutdown.load(Ordering::Acquire) {
            let mut did_work = false;
            did_work |= self.accept_pending();
            did_work |= self.service_clients();
            did_work |= self.tick_rooms();

            if !did_work {
                thread::sleep(self.config.poll_interval);
            }
        }

        let max_bytes = self.config.max_payload_bytes;
        for conn in self.conns.values_mut() {
            conn.queue_message(&DedicatedServerMsg::ServerShuttingDown, max_bytes);
            let _ = conn.flush();
        }
        self.conns.clear();
        self.update_counters();
        self.shared.running.store(false, Ordering::Release);
    }

    fn accept_pending(&mut self) -> bool {
        let mut accepted = false;
        let mut attempts = 0usize;
        while attempts < MAX_ACCEPTS_PER_TICK {
            match self.listener.accept() {
                Ok((stream, _peer)) => {
                    attempts = attempts.saturating_add(1);
                    if self.conns.len() >= self.config.max_connections {
                        let _ = stream;
                        continue;
                    }
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    let id = self.next_conn_id;
                    self.next_conn_id = self.next_conn_id.saturating_add(1);
                    let _ = self.conns.insert(id, ClientConn::new(stream));
                    self.update_counters();
                    accepted = true;
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_err) => break,
            }
        }
        accepted
    }

    fn service_clients(&mut self) -> bool {
        let mut did_work = false;
        let conn_ids: Vec<u64> = self.conns.keys().copied().collect();
        let mut drop_list: Vec<(u64, bool)> = Vec::new();
        let mut incoming: Vec<(u64, u8, DedicatedClientMsg)> = Vec::new();
        let mut reject_msgs: Vec<(u64, String)> = Vec::new();
        let max_bytes = self.config.max_payload_bytes;
        let read_buf_cap = max_bytes.saturating_mul(4).saturating_add(256);

        let now = Instant::now();
        for id in conn_ids {
            let Some(conn) = self.conns.get_mut(&id) else {
                continue;
            };

            // Slowloris / idle defense on connections with no valid frame yet.
            if !conn.has_authenticated_activity && !self.config.unauth_idle_timeout.is_zero() {
                let idle_expired = now.saturating_duration_since(conn.last_rx_at)
                    >= self.config.unauth_idle_timeout;
                let lifetime_expired = now.saturating_duration_since(conn.accepted_at)
                    >= self.config.unauth_idle_timeout.saturating_mul(2);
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
                    Ok(n) => {
                        did_work = true;
                        conn.last_rx_at = Instant::now();
                        conn.read_buf.extend_from_slice(&buf[..n]);
                        if conn.read_buf.len() > read_buf_cap {
                            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                            reject_msgs.push((id, "frame buffer exceeded limit".to_string()));
                            read_failed = true;
                            break;
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_err) => {
                        read_failed = true;
                        break;
                    }
                }
            }

            if read_failed {
                drop_list.push((id, true));
                continue;
            }

            let mut frame_error: Option<String> = None;
            let mut conn_incoming: Vec<(u64, u8, DedicatedClientMsg)> = Vec::new();
            let mut pending_last_seq = conn.last_client_seq;
            loop {
                match try_pop_client_frame(&mut conn.read_buf, max_bytes) {
                    Ok(Some(frame)) => {
                        did_work = true;
                        if let Some(last_seq) = pending_last_seq
                            && frame.header.seq <= last_seq
                        {
                            self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                            frame_error = Some(format!(
                                "non-monotonic sequence number: got {}, expected > {last_seq}",
                                frame.header.seq
                            ));
                            break;
                        }
                        pending_last_seq = Some(frame.header.seq);
                        conn_incoming.push((id, frame.header.seat_id, frame.message));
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

            conn.last_client_seq = pending_last_seq;
            incoming.extend(conn_incoming);

            if graceful_eof {
                drop_list.push((id, true));
            }
        }

        for (id, message) in reject_msgs {
            if let Some(conn) = self.conns.get_mut(&id) {
                conn.queue_message(&DedicatedServerMsg::Error { message }, max_bytes);
                let _ = conn.flush();
            }
        }

        for (conn_id, header_seat, message) in incoming {
            if !self.conns.contains_key(&conn_id) {
                continue;
            }
            if let Some(close_reason) = self.handle_message(conn_id, header_seat, message) {
                if let Some(conn) = self.conns.get_mut(&conn_id) {
                    conn.queue_message(
                        &DedicatedServerMsg::Error {
                            message: close_reason,
                        },
                        max_bytes,
                    );
                    let _ = conn.flush();
                }
                drop_list.push((conn_id, true));
            }
        }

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
                    Err(_err) => drop_list.push((id, true)),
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
        msg: DedicatedClientMsg,
    ) -> Option<String> {
        let bound_seat = self.conns.get(&conn_id).and_then(ClientConn::bound_seat);
        match bound_seat {
            Some(seat)
                if header_seat != seat
                    && !matches!(msg, DedicatedClientMsg::ReconnectRoom { .. }) =>
            {
                self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                return Some(format!(
                    "seat header mismatch: authenticated as seat {seat}, frame claimed {header_seat}"
                ));
            }
            None if header_seat != SERVER_SEAT_ID
                && !matches!(msg, DedicatedClientMsg::ReconnectRoom { .. }) =>
            {
                self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                return Some(format!(
                    "unseated frame must use unassigned seat header 0xFF, got {header_seat}"
                ));
            }
            _ => {}
        }

        match msg {
            DedicatedClientMsg::ListRooms => {
                let rooms = self.rooms.values().map(RoomState::summary).collect();
                self.send_to(conn_id, &DedicatedServerMsg::RoomList { rooms });
                None
            }
            DedicatedClientMsg::CreateRoom(req) => {
                if !matches!(
                    self.conns.get(&conn_id).map(|c| &c.role),
                    Some(ConnRole::LobbyBrowser)
                ) {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "leave current room before creating a new one".to_string(),
                        },
                    );
                    return None;
                }
                if self.rooms.len() >= self.config.max_rooms {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: format!("max rooms limit ({}) reached", self.config.max_rooms),
                        },
                    );
                    return None;
                }
                let room_id = RoomId::new(format!("room-{}", self.next_room_num));
                self.next_room_num = self.next_room_num.saturating_add(1);
                let fallback_seed = 0x51a7_c0de_u64.wrapping_add(self.seed_counter);
                self.seed_counter = self.seed_counter.saturating_add(1);

                match RoomState::new(room_id.clone(), req, conn_id, fallback_seed) {
                    Ok((room, token)) => {
                        let lobby = room.lobby_snapshot_for_viewer(Some(0));
                        let _ = self.rooms.insert(room_id.clone(), room);
                        if let Some(conn) = self.conns.get_mut(&conn_id) {
                            conn.role = ConnRole::Player {
                                room_id: room_id.clone(),
                                seat: 0,
                            };
                            conn.has_authenticated_activity = true;
                        }
                        self.update_counters();
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::RoomCreated {
                                room_id,
                                seat: 0,
                                reconnect_token: token,
                                lobby,
                            },
                        );
                    }
                    Err(message) => {
                        self.send_to(conn_id, &DedicatedServerMsg::Error { message });
                    }
                }
                None
            }
            DedicatedClientMsg::JoinRoom {
                room_id,
                player_name,
                password,
                deck_id,
                submitted_deck,
            } => {
                if !matches!(
                    self.conns.get(&conn_id).map(|c| &c.role),
                    Some(ConnRole::LobbyBrowser)
                ) {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "leave current room before joining another".to_string(),
                        },
                    );
                    return None;
                }
                let Some(room) = self.rooms.get_mut(&room_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: format!("room '{room_id}' not found"),
                        },
                    );
                    return None;
                };
                match room.join_player(
                    conn_id,
                    player_name,
                    password.as_deref(),
                    deck_id,
                    submitted_deck,
                ) {
                    Ok((seat, token)) => {
                        let lobby = room.lobby_snapshot_for_viewer(Some(seat));
                        if let Some(conn) = self.conns.get_mut(&conn_id) {
                            conn.role = ConnRole::Player {
                                room_id: room_id.clone(),
                                seat,
                            };
                            conn.has_authenticated_activity = true;
                        }
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::JoinedRoom {
                                room_id: room_id.clone(),
                                seat,
                                reconnect_token: token,
                                lobby,
                            },
                        );
                        self.broadcast_lobby_except(&room_id, conn_id);
                    }
                    Err(message) => {
                        self.send_to(conn_id, &DedicatedServerMsg::Error { message });
                    }
                }
                None
            }
            DedicatedClientMsg::SpectateRoom {
                room_id,
                spectator_name,
            } => {
                if !matches!(
                    self.conns.get(&conn_id).map(|c| &c.role),
                    Some(ConnRole::LobbyBrowser)
                ) {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "leave current room before spectating another".to_string(),
                        },
                    );
                    return None;
                }
                let Some(room) = self.rooms.get_mut(&room_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: format!("room '{room_id}' not found"),
                        },
                    );
                    return None;
                };
                match room.join_spectator(conn_id, spectator_name) {
                    Ok(spectator_id) => {
                        let lobby = room.lobby_snapshot_for_viewer(None);
                        let match_started = room.is_match_started();
                        let snapshot = room.spectator_snapshot();
                        if let Some(conn) = self.conns.get_mut(&conn_id) {
                            conn.role = ConnRole::Spectator {
                                room_id: room_id.clone(),
                                spectator_id: spectator_id.clone(),
                            };
                            conn.has_authenticated_activity = true;
                        }
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::SpectatingRoom {
                                room_id: room_id.clone(),
                                spectator_id,
                                lobby,
                                match_started,
                                snapshot,
                            },
                        );
                        self.broadcast_lobby_except(&room_id, conn_id);
                    }
                    Err(message) => {
                        self.send_to(conn_id, &DedicatedServerMsg::Error { message });
                    }
                }
                None
            }
            DedicatedClientMsg::ReconnectRoom {
                room_id,
                seat,
                token,
            } => {
                if header_seat != seat && header_seat != SERVER_SEAT_ID {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("reconnect header seat does not match requested seat".to_string());
                }
                if !matches!(
                    self.conns.get(&conn_id).map(|c| &c.role),
                    Some(ConnRole::LobbyBrowser)
                ) {
                    return Some("connection already bound to a room".to_string());
                }
                if token.is_empty() || token.len() > 128 {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some("invalid seat or reconnect token".to_string());
                }
                let Some(room) = self.rooms.get_mut(&room_id) else {
                    self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                    return Some(format!("room '{room_id}' not found"));
                };
                match room.reconnect_player(conn_id, seat, &token) {
                    Ok((old_conn_id, active_token, missed_log)) => {
                        if let Some(stale) = old_conn_id {
                            let _ = self.conns.remove(&stale);
                        }
                        if let Some(conn) = self.conns.get_mut(&conn_id) {
                            conn.role = ConnRole::Player {
                                room_id: room_id.clone(),
                                seat,
                            };
                            conn.has_authenticated_activity = true;
                        }
                        let lobby = room.lobby_snapshot_for_viewer(Some(seat));
                        let match_started = room.is_match_started();
                        let snapshot = room.snapshot_for_seat_and_mark_seen(seat);
                        let last_seq = room.seq;
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::ReconnectedRoom {
                                room_id: room_id.clone(),
                                seat,
                                reconnect_token: active_token,
                                lobby,
                                match_started,
                                snapshot,
                                missed_log,
                                last_seq,
                            },
                        );
                        self.broadcast_room_except(
                            &room_id,
                            conn_id,
                            &DedicatedServerMsg::PeerReconnected {
                                room_id: room_id.clone(),
                                seat,
                            },
                        );
                        self.broadcast_lobby_except(&room_id, conn_id);
                        self.update_counters();
                        None
                    }
                    Err(reason) => {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        Some(reason)
                    }
                }
            }
            DedicatedClientMsg::LeaveRoom => {
                self.leave_current_room(conn_id, true);
                None
            }
            DedicatedClientMsg::SetReady { ready } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "must be seated in a room to set ready".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.set_ready(seat, ready) {
                        Ok(()) => self.broadcast_lobby(&room_id),
                        Err(message) => {
                            self.send_to(conn_id, &DedicatedServerMsg::Error { message });
                        }
                    }
                }
                None
            }
            DedicatedClientMsg::SelectDeck {
                deck_id,
                submitted_deck,
            } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "must be seated in a room to select a deck".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.select_deck(seat, deck_id, submitted_deck) {
                        Ok(()) => self.broadcast_lobby(&room_id),
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                        }
                    }
                }
                None
            }
            DedicatedClientMsg::KickSeat { seat: target } => {
                let Some((room_id, actor)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::AdminActionRejected {
                            reason: "must be seated as Lobby Admin".to_string(),
                        },
                    );
                    return None;
                };
                let kicked_conn = {
                    let room = self.rooms.get_mut(&room_id)?;
                    match room.kick_seat(actor, target) {
                        Ok(conn) => conn,
                        Err(reason) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::AdminActionRejected { reason },
                            );
                            return None;
                        }
                    }
                };
                if let Some(kc) = kicked_conn {
                    if let Some(conn) = self.conns.get_mut(&kc) {
                        conn.role = ConnRole::LobbyBrowser;
                        conn.has_authenticated_activity = false;
                        conn.accepted_at = Instant::now();
                        conn.last_rx_at = Instant::now();
                    }
                    self.send_to(
                        kc,
                        &DedicatedServerMsg::Kicked {
                            room_id: room_id.clone(),
                            reason: "removed by Lobby Admin".to_string(),
                        },
                    );
                }
                self.broadcast_lobby(&room_id);
                None
            }
            DedicatedClientMsg::SwapSeats { seat_a, seat_b } => {
                let Some((room_id, actor)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::AdminActionRejected {
                            reason: "must be seated as Lobby Admin".to_string(),
                        },
                    );
                    return None;
                };
                let swapped = {
                    let room = self.rooms.get_mut(&room_id)?;
                    match room.swap_seats(actor, seat_a, seat_b) {
                        Ok(pair) => pair,
                        Err(reason) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::AdminActionRejected { reason },
                            );
                            return None;
                        }
                    }
                };
                if seat_a != seat_b {
                    if let Some(ca) = swapped.0 {
                        if let Some(conn) = self.conns.get_mut(&ca) {
                            conn.role = ConnRole::Player {
                                room_id: room_id.clone(),
                                seat: seat_a,
                            };
                        }
                        self.send_to(
                            ca,
                            &DedicatedServerMsg::SeatChanged {
                                room_id: room_id.clone(),
                                seat: seat_a,
                            },
                        );
                    }
                    if let Some(cb) = swapped.1 {
                        if let Some(conn) = self.conns.get_mut(&cb) {
                            conn.role = ConnRole::Player {
                                room_id: room_id.clone(),
                                seat: seat_b,
                            };
                        }
                        self.send_to(
                            cb,
                            &DedicatedServerMsg::SeatChanged {
                                room_id: room_id.clone(),
                                seat: seat_b,
                            },
                        );
                    }
                }
                self.broadcast_lobby(&room_id);
                None
            }
            DedicatedClientMsg::SetBotSeat {
                seat: target,
                is_bot,
                name,
                deck_id,
            } => {
                let Some((room_id, actor)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::AdminActionRejected {
                            reason: "must be seated as Lobby Admin".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.set_bot_seat(actor, target, is_bot, name, deck_id) {
                        Ok(()) => self.broadcast_lobby(&room_id),
                        Err(reason) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::AdminActionRejected { reason },
                            );
                        }
                    }
                }
                None
            }
            DedicatedClientMsg::UpdateRule0Override { override_cfg } => {
                let Some((room_id, actor)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::AdminActionRejected {
                            reason: "must be seated as Lobby Admin".to_string(),
                        },
                    );
                    return None;
                };
                let updated = {
                    let room = self.rooms.get_mut(&room_id)?;
                    match room.update_rule0_override(actor, override_cfg) {
                        Ok(eff) => eff,
                        Err(reason) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::AdminActionRejected { reason },
                            );
                            return None;
                        }
                    }
                };
                let msg = DedicatedServerMsg::Rule0Updated {
                    room_id: room_id.clone(),
                    effective_ruleset_hash: updated.effective_ruleset_hash,
                    rule0_diffs: updated.rule0_diffs.clone(),
                    effective_ruleset: updated,
                };
                self.broadcast_room(&room_id, &msg);
                self.broadcast_lobby(&room_id);
                None
            }
            DedicatedClientMsg::StartMatch => {
                let Some((room_id, actor)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::AdminActionRejected {
                            reason: "must be seated as Lobby Admin".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    let ante_enabled = room.effective_ruleset.is_ante_enabled();
                    match room.start_match(actor) {
                        Ok(()) => {
                            self.broadcast_lobby(&room_id);
                            if ante_enabled && let Some(r) = self.rooms.get(&room_id) {
                                let msg = r.ante_status_message();
                                self.broadcast_room(&room_id, &msg);
                            }
                            self.fanout_match_started(&room_id);
                        }
                        Err(reason) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::AdminActionRejected { reason },
                            );
                        }
                    }
                }
                None
            }
            DedicatedClientMsg::SubmitCommand { command } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::CommandRejected {
                            reason: "spectators and lobby browsers cannot submit game commands"
                                .to_string(),
                        },
                    );
                    return None;
                };
                let pending = if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.submit_command(seat, command) {
                        Ok(()) => Some(room.tick(Instant::now(), false, 0)),
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                            None
                        }
                    }
                } else {
                    None
                };
                if let Some(ev) = pending {
                    self.emit_tick_events(&room_id, ev);
                    self.fanout_snapshots(&room_id);
                }
                None
            }
            DedicatedClientMsg::SetAutoYield { mode } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::CommandRejected {
                            reason: "must be seated in a room to configure auto-yield".to_string(),
                        },
                    );
                    return None;
                };
                let pending = if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.set_auto_yield(seat, mode) {
                        Ok(()) => {
                            let ev = room.tick(Instant::now(), false, 0);
                            Some(ev)
                        }
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                            None
                        }
                    }
                } else {
                    None
                };
                if let Some(ev) = pending {
                    self.emit_tick_events(&room_id, ev);
                    self.broadcast_lobby(&room_id);
                    if self
                        .rooms
                        .get(&room_id)
                        .is_some_and(RoomState::is_match_started)
                    {
                        self.fanout_snapshots(&room_id);
                    }
                }
                None
            }
            DedicatedClientMsg::SetAutoPassNoMoves { enabled } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::CommandRejected {
                            reason: "must be seated in a room to configure auto-pass".to_string(),
                        },
                    );
                    return None;
                };
                let pending = if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.set_auto_pass_no_moves(seat, enabled) {
                        Ok(()) => Some(room.tick(Instant::now(), false, 0)),
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                            None
                        }
                    }
                } else {
                    None
                };
                if let Some(ev) = pending {
                    self.emit_tick_events(&room_id, ev);
                    self.broadcast_lobby(&room_id);
                    if self
                        .rooms
                        .get(&room_id)
                        .is_some_and(RoomState::is_match_started)
                    {
                        self.fanout_snapshots(&room_id);
                    }
                }
                None
            }
            DedicatedClientMsg::RequestReplay => {
                let is_spectator = matches!(
                    self.conns.get(&conn_id).map(|c| &c.role),
                    Some(ConnRole::Spectator { .. })
                );
                let Some(room_id) = self.room_id_of(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "must be in a room to export replay".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get(&room_id) {
                    if is_spectator && room.status() != crate::protocol::RoomStatus::GameOver {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::Error {
                                message: "spectators cannot export replays while the match is in progress"
                                    .to_string(),
                            },
                        );
                        return None;
                    }
                    match room.export_replay_jsonl() {
                        Ok((jsonl, record_count, final_digest)) => {
                            self.send_to(
                                conn_id,
                                &DedicatedServerMsg::ReplayExport {
                                    room_id,
                                    jsonl,
                                    record_count,
                                    final_digest,
                                },
                            );
                        }
                        Err(message) => {
                            self.send_to(conn_id, &DedicatedServerMsg::Error { message });
                        }
                    }
                }
                None
            }
            DedicatedClientMsg::RequestSeatDecklists => {
                let role_info = match self.conns.get(&conn_id).map(|c| &c.role) {
                    Some(ConnRole::Player { room_id, seat }) => {
                        Some((room_id.clone(), Some(*seat), false))
                    }
                    Some(ConnRole::Spectator { room_id, .. }) => {
                        Some((room_id.clone(), None, true))
                    }
                    Some(ConnRole::LobbyBrowser) | None => None,
                };
                let Some((room_id, viewer_seat, is_spectator)) = role_info else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::Error {
                            message: "must be in a room to request seat decklists".to_string(),
                        },
                    );
                    return None;
                };
                if let Some(room) = self.rooms.get(&room_id) {
                    if is_spectator && !room.allow_spectators {
                        self.shared.rejected_frames.fetch_add(1, Ordering::Relaxed);
                        self.send_to(
                            conn_id,
                            &DedicatedServerMsg::Error {
                                message: "spectators are disabled for this room".to_string(),
                            },
                        );
                        return None;
                    }
                    let (visibility, entries) = room.seat_decklists_for_viewer(viewer_seat);
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::SeatDecklists {
                            visibility,
                            entries,
                        },
                    );
                }
                None
            }
            DedicatedClientMsg::SetAnteConsent { opted_in } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::CommandRejected {
                            reason: "must be seated in a room to update ante consent".to_string(),
                        },
                    );
                    return None;
                };
                let status_msg = if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.set_ante_consent(seat, opted_in) {
                        Ok(()) => Some(room.ante_status_message()),
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                            None
                        }
                    }
                } else {
                    None
                };
                if let Some(msg) = status_msg {
                    self.broadcast_room(&room_id, &msg);
                }
                None
            }
            DedicatedClientMsg::SubmitAnteStake {
                cards,
                legal_starter_deck_count,
            } => {
                let Some((room_id, seat)) = self.player_role(conn_id) else {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::CommandRejected {
                            reason: "must be seated in a room to submit an ante stake".to_string(),
                        },
                    );
                    return None;
                };
                let status_msg = if let Some(room) = self.rooms.get_mut(&room_id) {
                    match room.submit_ante_stake(seat, cards, legal_starter_deck_count) {
                        Ok(()) => Some(room.ante_status_message()),
                        Err(reason) => {
                            self.send_to(conn_id, &DedicatedServerMsg::CommandRejected { reason });
                            None
                        }
                    }
                } else {
                    None
                };
                if let Some(msg) = status_msg {
                    self.broadcast_room(&room_id, &msg);
                }
                None
            }
            DedicatedClientMsg::Ping { nonce } => {
                self.send_to(conn_id, &DedicatedServerMsg::Pong { nonce });
                None
            }
        }
    }

    fn tick_rooms(&mut self) -> bool {
        let now = Instant::now();
        let do_bots =
            now.saturating_duration_since(self.last_bot_step) >= self.config.bot_step_interval;
        let do_clock =
            now.saturating_duration_since(self.last_clock_tick) >= self.config.clock_tick_interval;
        if !do_bots && !do_clock {
            return false;
        }
        if do_bots {
            self.last_bot_step = now;
        }
        if do_clock {
            self.last_clock_tick = now;
        }

        let room_ids: Vec<RoomId> = self.rooms.keys().cloned().collect();
        let mut any_work = false;
        for room_id in room_ids {
            let max_bot_steps = self.config.max_bot_steps_per_tick;
            let events = if let Some(room) = self.rooms.get_mut(&room_id) {
                room.tick(now, do_bots, max_bot_steps)
            } else {
                continue;
            };
            if events.state_changed
                || !events.clock_expired_seats.is_empty()
                || !events.auto_yields.is_empty()
                || !events.auto_pass_applied.is_empty()
                || events.ante_settled
            {
                any_work = true;
                self.emit_tick_events(&room_id, events);
                self.fanout_snapshots(&room_id);
            }
        }
        any_work
    }

    fn emit_tick_events(&mut self, room_id: &RoomId, events: crate::room::RoomTickEvents) {
        for seat in events.clock_expired_seats {
            self.broadcast_room(
                room_id,
                &DedicatedServerMsg::SeatClockExpired {
                    room_id: room_id.clone(),
                    seat,
                },
            );
        }
        for (seat, mode, passes) in events.auto_yields {
            self.broadcast_room(
                room_id,
                &DedicatedServerMsg::AutoYieldApplied {
                    room_id: room_id.clone(),
                    seat,
                    mode,
                    passes,
                },
            );
        }
        for (seat, passes) in events.auto_pass_applied {
            self.broadcast_room(
                room_id,
                &DedicatedServerMsg::AutoPassNoMovesApplied {
                    room_id: room_id.clone(),
                    seat,
                    passes,
                },
            );
        }
        if events.ante_settled
            && let Some(room) = self.rooms.get(room_id)
        {
            let msg = room.ante_status_message();
            self.broadcast_room(room_id, &msg);
        }
    }

    fn leave_current_room(&mut self, conn_id: u64, send_ack: bool) {
        let role = match self.conns.get_mut(&conn_id) {
            Some(conn) => {
                conn.has_authenticated_activity = false;
                conn.accepted_at = Instant::now();
                conn.last_rx_at = Instant::now();
                std::mem::replace(&mut conn.role, ConnRole::LobbyBrowser)
            }
            None => return,
        };
        match role {
            ConnRole::LobbyBrowser => {}
            ConnRole::Player { room_id, seat } => {
                let mut remove_empty_room = false;
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    let changed = room.disconnect_seat(seat, conn_id, true);
                    if changed {
                        let any_human_left = room.seats.iter().flatten().any(|s| !s.is_bot);
                        if !any_human_left && !room.is_match_started() && room.spectators.is_empty()
                        {
                            remove_empty_room = true;
                        }
                    }
                }
                if send_ack {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::LeftRoom {
                            room_id: room_id.clone(),
                        },
                    );
                }
                if remove_empty_room {
                    let _ = self.rooms.remove(&room_id);
                    self.update_counters();
                } else {
                    self.broadcast_room(
                        &room_id,
                        &DedicatedServerMsg::PeerDisconnected {
                            room_id: room_id.clone(),
                            seat,
                        },
                    );
                    self.broadcast_lobby(&room_id);
                }
            }
            ConnRole::Spectator {
                room_id,
                spectator_id,
            } => {
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    let _ = room.remove_spectator(&spectator_id);
                }
                if send_ack {
                    self.send_to(
                        conn_id,
                        &DedicatedServerMsg::LeftRoom {
                            room_id: room_id.clone(),
                        },
                    );
                }
                self.broadcast_lobby(&room_id);
            }
        }
    }

    fn disconnect_conn(&mut self, conn_id: u64, notify_peers: bool) {
        let Some(conn) = self.conns.remove(&conn_id) else {
            return;
        };
        match conn.role {
            ConnRole::LobbyBrowser => {}
            ConnRole::Player { room_id, seat } => {
                let mut remove_empty_room = false;
                let mut disconnected = false;
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    disconnected = room.disconnect_seat(seat, conn_id, false);
                    let any_human_left = room.seats.iter().flatten().any(|s| !s.is_bot);
                    if disconnected
                        && !any_human_left
                        && !room.is_match_started()
                        && room.spectators.is_empty()
                    {
                        remove_empty_room = true;
                    }
                }
                if remove_empty_room {
                    let _ = self.rooms.remove(&room_id);
                    self.update_counters();
                } else if notify_peers && disconnected {
                    self.broadcast_room(
                        &room_id,
                        &DedicatedServerMsg::PeerDisconnected {
                            room_id: room_id.clone(),
                            seat,
                        },
                    );
                    self.broadcast_lobby(&room_id);
                }
            }
            ConnRole::Spectator {
                room_id,
                spectator_id,
            } => {
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    let _ = room.remove_spectator(&spectator_id);
                }
                if notify_peers {
                    self.broadcast_lobby(&room_id);
                }
            }
        }
        self.update_counters();
    }

    fn player_role(&self, conn_id: u64) -> Option<(RoomId, u8)> {
        match &self.conns.get(&conn_id)?.role {
            ConnRole::Player { room_id, seat } => Some((room_id.clone(), *seat)),
            ConnRole::LobbyBrowser | ConnRole::Spectator { .. } => None,
        }
    }

    fn room_id_of(&self, conn_id: u64) -> Option<RoomId> {
        match &self.conns.get(&conn_id)?.role {
            ConnRole::Player { room_id, .. } | ConnRole::Spectator { room_id, .. } => {
                Some(room_id.clone())
            }
            ConnRole::LobbyBrowser => None,
        }
    }

    fn broadcast_lobby(&mut self, room_id: &RoomId) {
        self.broadcast_lobby_inner(room_id, None);
    }

    fn broadcast_lobby_except(&mut self, room_id: &RoomId, excluded_conn_id: u64) {
        self.broadcast_lobby_inner(room_id, Some(excluded_conn_id));
    }

    fn broadcast_lobby_inner(&mut self, room_id: &RoomId, excluded_conn_id: Option<u64>) {
        let Some(room) = self.rooms.get(room_id) else {
            return;
        };
        let targets: Vec<(u64, Option<u8>)> = self
            .conns
            .iter()
            .filter_map(|(&id, conn)| {
                if excluded_conn_id == Some(id) {
                    return None;
                }
                match &conn.role {
                    ConnRole::Player { room_id: r, seat } if r == room_id => {
                        Some((id, Some(*seat)))
                    }
                    ConnRole::Spectator { room_id: r, .. } if r == room_id => Some((id, None)),
                    _ => None,
                }
            })
            .collect();

        let max_bytes = self.config.max_payload_bytes;
        for (cid, viewer_seat) in targets {
            let lobby = room.lobby_snapshot_for_viewer(viewer_seat);
            if let Some(conn) = self.conns.get_mut(&cid) {
                conn.queue_message(&DedicatedServerMsg::LobbyUpdated { lobby }, max_bytes);
            }
        }
    }

    fn fanout_match_started(&mut self, room_id: &RoomId) {
        let (player_targets, spectator_targets): (Vec<(u64, u8)>, Vec<u64>) = self
            .conns
            .iter()
            .fold((Vec::new(), Vec::new()), |(mut ps, mut ss), (&id, c)| {
                match &c.role {
                    ConnRole::Player { room_id: r, seat } if r == room_id => ps.push((id, *seat)),
                    ConnRole::Spectator { room_id: r, .. } if r == room_id => ss.push(id),
                    _ => {}
                }
                (ps, ss)
            });

        let Some(room) = self.rooms.get_mut(room_id) else {
            return;
        };
        let seq = room.seq;
        let max_bytes = self.config.max_payload_bytes;

        for (cid, seat) in player_targets {
            if let Some(snapshot) = room.snapshot_for_seat_and_mark_seen(seat)
                && let Some(conn) = self.conns.get_mut(&cid)
            {
                conn.queue_message(
                    &DedicatedServerMsg::MatchStarted {
                        room_id: room_id.clone(),
                        seat,
                        seq,
                        snapshot,
                    },
                    max_bytes,
                );
            }
        }
        if let Some(spectator_snapshot) = room.spectator_snapshot() {
            let msg = DedicatedServerMsg::SpectatorMatchStarted {
                room_id: room_id.clone(),
                seq,
                snapshot: spectator_snapshot,
            };
            for cid in spectator_targets {
                if let Some(conn) = self.conns.get_mut(&cid) {
                    conn.queue_message(&msg, max_bytes);
                }
            }
        }
    }

    fn fanout_snapshots(&mut self, room_id: &RoomId) {
        let (player_targets, spectator_targets): (Vec<(u64, u8)>, Vec<u64>) = self
            .conns
            .iter()
            .fold((Vec::new(), Vec::new()), |(mut ps, mut ss), (&id, c)| {
                match &c.role {
                    ConnRole::Player { room_id: r, seat } if r == room_id => ps.push((id, *seat)),
                    ConnRole::Spectator { room_id: r, .. } if r == room_id => ss.push(id),
                    _ => {}
                }
                (ps, ss)
            });

        let Some(room) = self.rooms.get_mut(room_id) else {
            return;
        };
        let seq = room.seq;
        let clocks_ms = room.clocks_ms();
        let auto_yields = room.auto_yields();
        let auto_pass_no_moves = room.auto_pass_no_moves();
        let max_bytes = self.config.max_payload_bytes;

        for (cid, seat) in player_targets {
            if let Some(snapshot) = room.snapshot_for_seat_and_mark_seen(seat)
                && let Some(conn) = self.conns.get_mut(&cid)
            {
                conn.queue_message(
                    &DedicatedServerMsg::PlayerSnapshot {
                        room_id: room_id.clone(),
                        seq,
                        snapshot,
                        clocks_ms: clocks_ms.clone(),
                        auto_yields: auto_yields.clone(),
                        auto_pass_no_moves: auto_pass_no_moves.clone(),
                    },
                    max_bytes,
                );
            }
        }
        if let Some(spectator_snapshot) = room.spectator_snapshot() {
            let msg = DedicatedServerMsg::SpectatorSnapshot {
                room_id: room_id.clone(),
                seq,
                snapshot: spectator_snapshot,
                clocks_ms,
                auto_yields,
                auto_pass_no_moves,
            };
            for cid in spectator_targets {
                if let Some(conn) = self.conns.get_mut(&cid) {
                    conn.queue_message(&msg, max_bytes);
                }
            }
        }
    }

    fn send_to(&mut self, conn_id: u64, msg: &DedicatedServerMsg) {
        if let Some(conn) = self.conns.get_mut(&conn_id) {
            conn.queue_message(msg, self.config.max_payload_bytes);
        }
    }

    fn broadcast_room(&mut self, room_id: &RoomId, msg: &DedicatedServerMsg) {
        let max_bytes = self.config.max_payload_bytes;
        for conn in self.conns.values_mut() {
            let in_room = matches!(
                &conn.role,
                ConnRole::Player { room_id: r, .. } | ConnRole::Spectator { room_id: r, .. }
                if r == room_id
            );
            if in_room {
                conn.queue_message(msg, max_bytes);
            }
        }
    }

    fn broadcast_room_except(
        &mut self,
        room_id: &RoomId,
        excluded_conn_id: u64,
        msg: &DedicatedServerMsg,
    ) {
        let max_bytes = self.config.max_payload_bytes;
        for (&id, conn) in &mut self.conns {
            if id == excluded_conn_id {
                continue;
            }
            let in_room = matches!(
                &conn.role,
                ConnRole::Player { room_id: r, .. } | ConnRole::Spectator { room_id: r, .. }
                if r == room_id
            );
            if in_room {
                conn.queue_message(msg, max_bytes);
            }
        }
    }

    fn update_counters(&self) {
        self.shared
            .room_count
            .store(self.rooms.len(), Ordering::Release);
        self.shared
            .connection_count
            .store(self.conns.len(), Ordering::Release);
    }
}

/// Multi-room dedicated Commander TCP server hosting isolated pods, spectators, and replays.
pub struct DedicatedCommanderServer {
    local_addr: SocketAddr,
    shared: Arc<ServerShared>,
    worker: Option<JoinHandle<()>>,
}

impl DedicatedCommanderServer {
    /// Binds a listener on `bind_addr` (supports `"127.0.0.1:0"`) with default config.
    pub fn bind(bind_addr: SocketAddr) -> Result<Self, TcpNetError> {
        Self::bind_with_config(bind_addr, DedicatedServerConfig::default())
    }

    /// Binds a listener on `bind_addr` with custom [`DedicatedServerConfig`].
    pub fn bind_with_config(
        bind_addr: SocketAddr,
        config: DedicatedServerConfig,
    ) -> Result<Self, TcpNetError> {
        if config.max_rooms == 0 {
            return Err(TcpNetError::Protocol(
                "max_rooms must be greater than zero".to_string(),
            ));
        }
        if config.max_connections == 0 {
            return Err(TcpNetError::Protocol(
                "max_connections must be greater than zero".to_string(),
            ));
        }
        if config.max_payload_bytes == 0 {
            return Err(TcpNetError::Protocol(
                "max_payload_bytes must be greater than zero".to_string(),
            ));
        }

        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;

        let shared = Arc::new(ServerShared {
            shutdown: AtomicBool::new(false),
            running: AtomicBool::new(true),
            room_count: AtomicUsize::new(0),
            connection_count: AtomicUsize::new(0),
            rejected_frames: AtomicU64::new(0),
        });

        let now = Instant::now();
        let reactor = ReactorState {
            listener,
            config,
            shared: Arc::clone(&shared),
            conns: BTreeMap::new(),
            rooms: BTreeMap::new(),
            next_conn_id: 1,
            next_room_num: 1,
            seed_counter: 1,
            last_bot_step: now,
            last_clock_tick: now,
        };

        let worker = thread::Builder::new()
            .name("ef-dedicated-server".to_string())
            .spawn(move || reactor.run())?;

        Ok(Self {
            local_addr,
            shared,
            worker: Some(worker),
        })
    }

    /// Returns the actual bound socket address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns `true` while the server reactor thread is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    /// Returns the number of active isolated rooms.
    #[must_use]
    pub fn room_count(&self) -> usize {
        self.shared.room_count.load(Ordering::Acquire)
    }

    /// Returns the number of currently active TCP connections.
    #[must_use]
    pub fn connection_count(&self) -> usize {
        self.shared.connection_count.load(Ordering::Acquire)
    }

    /// Returns the cumulative count of fail-closed rejected frames.
    #[must_use]
    pub fn rejected_frame_count(&self) -> u64 {
        self.shared.rejected_frames.load(Ordering::Acquire)
    }

    /// Gracefully stops the reactor thread, notifies all clients, and joins cleanly.
    pub fn shutdown(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.shared.running.store(false, Ordering::Release);
    }
}

impl Drop for DedicatedCommanderServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
