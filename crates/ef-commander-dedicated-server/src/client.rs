//! Non-blocking background-IO client for [`crate::DedicatedCommanderServer`].

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ef_commander_live_session::{ClientCommand, DeckId};
use ef_commander_tcp_net::{SERVER_SEAT_ID, TcpNetError};
use ef_format_ruleset_engine::LobbyRulesetOverride;
use ef_mtg_deckbuilder::DeckList;

use crate::protocol::{
    AutoYieldMode, CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg,
    DedicatedServerMsg, RoomId, encode_client_frame, try_pop_server_frame,
};

const READ_CHUNK_BYTES: usize = 4096;
const CLIENT_POLL_INTERVAL: Duration = Duration::from_millis(2);
const UNASSIGNED_SEAT: u8 = u8::MAX;

enum OutboundCmd {
    Send(Box<DedicatedClientMsg>),
    Disconnect,
}

struct ClientShared {
    connected: AtomicBool,
    seat: AtomicU8,
}

/// Non-blocking `EFNT` TCP client for communicating with [`crate::DedicatedCommanderServer`].
pub struct DedicatedServerClient {
    cmd_tx: Sender<OutboundCmd>,
    event_rx: Receiver<DedicatedServerMsg>,
    shared: Arc<ClientShared>,
    worker: Option<JoinHandle<()>>,
}

impl DedicatedServerClient {
    /// Connects to `addr` using default payload limits.
    pub fn connect(addr: impl ToSocketAddrs) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect(addr)?;
        Self::from_stream(stream, DEFAULT_MAX_PAYLOAD_BYTES)
    }

    /// Connects to `addr` with an explicit connection timeout.
    pub fn connect_with_timeout(addr: SocketAddr, timeout: Duration) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        Self::from_stream(stream, DEFAULT_MAX_PAYLOAD_BYTES)
    }

    /// Connects to `addr` with an explicit connection timeout and max payload ceiling.
    pub fn connect_with_max_payload(
        addr: SocketAddr,
        timeout: Duration,
        max_payload_bytes: usize,
    ) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        Self::from_stream(stream, max_payload_bytes)
    }

    fn from_stream(stream: TcpStream, max_payload_bytes: usize) -> Result<Self, TcpNetError> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let shared = Arc::new(ClientShared {
            connected: AtomicBool::new(true),
            seat: AtomicU8::new(UNASSIGNED_SEAT),
        });
        let worker_shared = Arc::clone(&shared);

        let worker = thread::Builder::new()
            .name("ef-dedicated-client".to_string())
            .spawn(move || run_io(stream, max_payload_bytes, cmd_rx, event_tx, worker_shared))?;

        Ok(Self {
            cmd_tx,
            event_rx,
            shared,
            worker: Some(worker),
        })
    }

    /// Pops the next queued server message without blocking.
    #[must_use]
    pub fn poll_event(&mut self) -> Option<DedicatedServerMsg> {
        self.event_rx.try_recv().ok()
    }

    /// Waits up to `timeout` for the next server message.
    #[must_use]
    pub fn recv_timeout(&mut self, timeout: Duration) -> Option<DedicatedServerMsg> {
        self.event_rx.recv_timeout(timeout).ok()
    }

    /// Drains all currently queued server messages without blocking.
    #[must_use]
    pub fn drain_events(&mut self) -> Vec<DedicatedServerMsg> {
        let mut out = Vec::new();
        while let Ok(msg) = self.event_rx.try_recv() {
            out.push(msg);
        }
        out
    }

    /// Returns `true` while the background TCP connection remains active.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::Acquire)
    }

    /// Returns the currently bound seat index, if seated in a room.
    #[must_use]
    pub fn seat(&self) -> Option<u8> {
        let s = self.shared.seat.load(Ordering::Acquire);
        (s != UNASSIGNED_SEAT).then_some(s)
    }

    /// Sends a typed [`DedicatedClientMsg`] to the server.
    pub fn send(&mut self, msg: DedicatedClientMsg) -> Result<(), TcpNetError> {
        if !self.is_connected() {
            return Err(TcpNetError::NotConnected);
        }
        self.cmd_tx
            .send(OutboundCmd::Send(Box::new(msg)))
            .map_err(|_err| TcpNetError::NotConnected)
    }

    /// Requests the current room browser listing.
    pub fn list_rooms(&mut self) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::ListRooms)
    }

    /// Creates a new isolated room; caller becomes seat `0` / Lobby Admin.
    pub fn create_room(&mut self, req: CreateRoomRequest) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::CreateRoom(req))
    }

    /// Joins an existing room as a seated player.
    pub fn join_room(
        &mut self,
        room_id: RoomId,
        player_name: impl Into<String>,
        password: Option<String>,
        deck_id: DeckId,
        submitted_deck: Option<DeckList>,
    ) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::JoinRoom {
            room_id,
            player_name: player_name.into(),
            password,
            deck_id,
            submitted_deck,
        })
    }

    /// Joins an existing room as a spectator (receives strictly redacted public updates).
    pub fn spectate_room(
        &mut self,
        room_id: RoomId,
        spectator_name: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SpectateRoom {
            room_id,
            spectator_name: spectator_name.into(),
        })
    }

    /// Reconnects to a room seat mid-game using the secret reconnect token.
    pub fn reconnect_room(
        &mut self,
        room_id: RoomId,
        seat: u8,
        token: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::ReconnectRoom {
            room_id,
            seat,
            token: token.into(),
        })
    }

    /// Leaves the current room.
    pub fn leave_room(&mut self) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::LeaveRoom)
    }

    /// Toggles readiness state for the caller's seat.
    pub fn set_ready(&mut self, ready: bool) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SetReady { ready })
    }

    /// Selects a deck blueprint (and optional custom decklist) validated against Rule-0.
    pub fn select_deck(
        &mut self,
        deck_id: DeckId,
        submitted_deck: Option<DeckList>,
    ) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SelectDeck {
            deck_id,
            submitted_deck,
        })
    }

    /// Lobby Admin: kicks `seat` pre-start.
    pub fn kick_seat(&mut self, seat: u8) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::KickSeat { seat })
    }

    /// Lobby Admin: swaps two seat slots pre-start.
    pub fn swap_seats(&mut self, seat_a: u8, seat_b: u8) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SwapSeats { seat_a, seat_b })
    }

    /// Lobby Admin: configures or clears an AI bot seat pre-start.
    pub fn set_bot_seat(
        &mut self,
        seat: u8,
        is_bot: bool,
        name: Option<String>,
        deck_id: Option<DeckId>,
    ) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SetBotSeat {
            seat,
            is_bot,
            name,
            deck_id,
        })
    }

    /// Lobby Admin: applies and broadcasts new Rule-0 overrides.
    pub fn update_rule0(&mut self, override_cfg: LobbyRulesetOverride) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::UpdateRule0Override { override_cfg })
    }

    /// Lobby Admin: starts the match.
    pub fn start_match(&mut self) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::StartMatch)
    }

    /// Submits an authoritative gameplay command.
    pub fn submit_command(&mut self, command: ClientCommand) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SubmitCommand { command })
    }

    /// Configures server-side priority auto-yield behavior (`None`, F6, F2).
    pub fn set_auto_yield(&mut self, mode: AutoYieldMode) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SetAutoYield { mode })
    }

    /// Configures per-seat smart auto-pass when zero meaningful non-pass moves exist.
    pub fn set_auto_pass_no_moves(&mut self, enabled: bool) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::SetAutoPassNoMoves { enabled })
    }

    /// Requests the deterministic `.efreplay` JSONL recording for the current room.
    pub fn request_replay(&mut self) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::RequestReplay)
    }

    /// Requests per-viewer projected decklists for all occupied seats in the current room.
    pub fn request_seat_decklists(&mut self) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::RequestSeatDecklists)
    }

    /// Sends a keepalive ping.
    pub fn ping(&mut self, nonce: u64) -> Result<(), TcpNetError> {
        self.send(DedicatedClientMsg::Ping { nonce })
    }

    /// Stops the background IO thread and closes the TCP connection cleanly.
    pub fn disconnect(&mut self) {
        let _ = self.cmd_tx.send(OutboundCmd::Disconnect);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.shared.connected.store(false, Ordering::Release);
    }
}

impl Drop for DedicatedServerClient {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn run_io(
    mut stream: TcpStream,
    max_payload_bytes: usize,
    cmd_rx: Receiver<OutboundCmd>,
    event_tx: Sender<DedicatedServerMsg>,
    shared: Arc<ClientShared>,
) {
    let mut read_buf = Vec::new();
    let mut write_buf = Vec::new();
    let max_read_buf = max_payload_bytes.saturating_mul(4).saturating_add(256);
    let mut next_seq: u64 = 1;
    let mut last_server_seq: u64 = 0;
    let mut has_seen_server_seq = false;
    let mut closed = false;

    while !closed {
        let mut did_work = false;

        loop {
            match cmd_rx.try_recv() {
                Ok(OutboundCmd::Send(msg)) => {
                    did_work = true;
                    let header_seat = match &*msg {
                        DedicatedClientMsg::ReconnectRoom { seat, .. } => *seat,
                        DedicatedClientMsg::CreateRoom(_)
                        | DedicatedClientMsg::JoinRoom { .. }
                        | DedicatedClientMsg::SpectateRoom { .. }
                        | DedicatedClientMsg::ListRooms => SERVER_SEAT_ID,
                        _ => {
                            let s = shared.seat.load(Ordering::Acquire);
                            if s == UNASSIGNED_SEAT {
                                SERVER_SEAT_ID
                            } else {
                                s
                            }
                        }
                    };
                    match encode_client_frame(
                        header_seat,
                        next_seq,
                        last_server_seq,
                        &msg,
                        max_payload_bytes,
                    ) {
                        Ok(bytes) => {
                            next_seq = next_seq.saturating_add(1);
                            write_buf.extend_from_slice(&bytes);
                        }
                        Err(err) => {
                            let _ = event_tx.send(DedicatedServerMsg::Error {
                                message: err.to_string(),
                            });
                        }
                    }
                }
                Ok(OutboundCmd::Disconnect) => {
                    let _ = flush_buf(&mut stream, &mut write_buf);
                    closed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    closed = true;
                    break;
                }
            }
        }

        if closed {
            break;
        }

        match flush_buf(&mut stream, &mut write_buf) {
            Ok(wrote) => did_work |= wrote,
            Err(_err) => break,
        }

        let mut chunk = [0u8; READ_CHUNK_BYTES];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => {
                    closed = true;
                    break;
                }
                Ok(n) => {
                    did_work = true;
                    read_buf.extend_from_slice(&chunk[..n]);
                    if read_buf.len() > max_read_buf {
                        let _ = event_tx.send(DedicatedServerMsg::Error {
                            message: "server frame buffer exceeded limit".to_string(),
                        });
                        closed = true;
                        break;
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_err) => {
                    closed = true;
                    break;
                }
            }
        }

        loop {
            match try_pop_server_frame(&mut read_buf, max_payload_bytes) {
                Ok(Some(frame)) => {
                    did_work = true;
                    if has_seen_server_seq && frame.header.seq <= last_server_seq {
                        let _ = event_tx.send(DedicatedServerMsg::Error {
                            message: format!(
                                "non-monotonic server sequence number: got {}, expected > {last_server_seq}",
                                frame.header.seq
                            ),
                        });
                        closed = true;
                        break;
                    }
                    has_seen_server_seq = true;
                    last_server_seq = frame.header.seq;
                    update_bound_seat(&frame.message, &shared);
                    let shutting_down =
                        matches!(frame.message, DedicatedServerMsg::ServerShuttingDown);
                    let _ = event_tx.send(frame.message);
                    if shutting_down {
                        closed = true;
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = event_tx.send(DedicatedServerMsg::Error {
                        message: err.to_string(),
                    });
                    closed = true;
                    break;
                }
            }
        }

        if !did_work && !closed {
            thread::sleep(CLIENT_POLL_INTERVAL);
        }
    }

    shared.connected.store(false, Ordering::Release);
}

fn update_bound_seat(msg: &DedicatedServerMsg, shared: &ClientShared) {
    match msg {
        DedicatedServerMsg::RoomCreated { seat, .. }
        | DedicatedServerMsg::JoinedRoom { seat, .. }
        | DedicatedServerMsg::ReconnectedRoom { seat, .. }
        | DedicatedServerMsg::SeatChanged { seat, .. } => {
            shared.seat.store(*seat, Ordering::Release);
        }
        DedicatedServerMsg::LeftRoom { .. } | DedicatedServerMsg::Kicked { .. } => {
            shared.seat.store(UNASSIGNED_SEAT, Ordering::Release);
        }
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            // Keep bound seat synchronized if an admin swapped seats.
            let _ = lobby;
        }
        _ => {}
    }
}

fn flush_buf(stream: &mut TcpStream, write_buf: &mut Vec<u8>) -> Result<bool, std::io::Error> {
    let mut wrote_any = false;
    while !write_buf.is_empty() {
        match stream.write(write_buf) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::WriteZero,
                    "socket closed during write",
                ));
            }
            Ok(n) => {
                wrote_any = true;
                let _ = write_buf.drain(..n);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(wrote_any)
}
