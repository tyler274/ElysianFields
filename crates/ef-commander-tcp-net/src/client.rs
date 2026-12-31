//! Non-blocking background-IO `EFNT` TCP client designed for frame-loop polling.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::codec::{
    MAX_PAYLOAD_BYTES, SERVER_SEAT_ID, TcpNetError, WireMessage, encode_wire_frame, try_pop_frame,
};
use crate::types::ClientNetEvent;

const READ_CHUNK_BYTES: usize = 4096;
const CLIENT_POLL_INTERVAL: Duration = Duration::from_millis(2);
const UNASSIGNED_SEAT_SENTINEL: u8 = u8::MAX;

enum OutboundCommand {
    Send(WireMessage),
    Disconnect,
}

struct ClientShared {
    connected: AtomicBool,
    seat: AtomicU8,
}

/// Non-blocking TCP client backed by a dedicated IO thread.
///
/// Designed for integration with real-time game loops (such as Bevy `Update` systems):
/// call [`Self::poll_event`] or [`Self::drain_events`] each frame without ever blocking.
pub struct LiveTcpClient {
    cmd_tx: Sender<OutboundCommand>,
    event_rx: Receiver<ClientNetEvent>,
    shared: Arc<ClientShared>,
    worker: Option<JoinHandle<()>>,
}

impl LiveTcpClient {
    /// Connects to `addr` over TCP and spawns the background `EFNT` IO thread.
    pub fn connect(addr: impl ToSocketAddrs) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect(addr)?;
        Self::from_stream(stream, MAX_PAYLOAD_BYTES)
    }

    /// Connects to `addr` with an explicit connection timeout.
    pub fn connect_with_timeout(addr: SocketAddr, timeout: Duration) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        Self::from_stream(stream, MAX_PAYLOAD_BYTES)
    }

    /// Connects to `addr` with a custom maximum frame payload ceiling.
    pub fn connect_with_max_payload(
        addr: SocketAddr,
        timeout: Duration,
        max_payload_bytes: usize,
    ) -> Result<Self, TcpNetError> {
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        Self::from_stream(stream, max_payload_bytes)
    }

    fn from_stream(stream: TcpStream, max_payload_bytes: usize) -> Result<Self, TcpNetError> {
        if max_payload_bytes == 0 {
            return Err(TcpNetError::Protocol(
                "max_payload_bytes must be greater than zero".to_string(),
            ));
        }
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let shared = Arc::new(ClientShared {
            connected: AtomicBool::new(true),
            seat: AtomicU8::new(UNASSIGNED_SEAT_SENTINEL),
        });
        let worker_shared = Arc::clone(&shared);

        let worker = thread::Builder::new()
            .name("ef-commander-tcp-client".to_string())
            .spawn(move || {
                run_client_io(stream, max_payload_bytes, cmd_rx, event_tx, worker_shared);
            })?;

        Ok(Self {
            cmd_tx,
            event_rx,
            shared,
            worker: Some(worker),
        })
    }

    /// Pops the next queued [`ClientNetEvent`] without blocking.
    #[must_use]
    pub fn poll_event(&mut self) -> Option<ClientNetEvent> {
        self.event_rx.try_recv().ok()
    }

    /// Drains all currently queued [`ClientNetEvent`] values without blocking.
    #[must_use]
    pub fn drain_events(&mut self) -> Vec<ClientNetEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.event_rx.try_recv() {
            events.push(event);
        }
        events
    }

    /// Returns `true` while the background TCP connection remains active.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::Acquire)
    }

    /// Returns the assigned seat index once `Welcome` or `Reconnected` has been processed.
    #[must_use]
    pub fn seat(&self) -> Option<u8> {
        let val = self.shared.seat.load(Ordering::Acquire);
        (val != UNASSIGNED_SEAT_SENTINEL).then_some(val)
    }

    /// Queues a `Join` request for the pod lobby.
    pub fn send_join(
        &mut self,
        name: impl Into<String>,
        deck_id: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::Join {
            name: name.into(),
            deck_id: deck_id.into(),
        })
    }

    /// Queues a lobby readiness toggle.
    pub fn send_set_ready(&mut self, ready: bool) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::SetReady { ready })
    }

    /// Queues a request to start the match.
    pub fn send_start_match(&mut self) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::StartMatch)
    }

    /// Queues a request to restart a finished pod as a fresh rematch.
    pub fn send_request_rematch(&mut self) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::RequestRematch)
    }

    /// Queues a Politics deal/goad/crown action JSON object to broadcast to the pod.
    pub fn send_politics_action(
        &mut self,
        payload_json: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::PoliticsAction {
            payload_json: payload_json.into(),
        })
    }

    /// Queues a lobby admin format / Rule-0 ruleset override update.
    pub fn send_update_lobby_ruleset(
        &mut self,
        ruleset_json: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::UpdateLobbyRuleset {
            ruleset_json: ruleset_json.into(),
        })
    }

    /// Queues a custom decklist JSON submission for server-side format validation.
    pub fn send_submit_custom_deck(
        &mut self,
        deck_json: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::SubmitCustomDeck {
            deck_json: deck_json.into(),
        })
    }

    /// Queues a gameplay command JSON payload for authoritative execution.
    pub fn send_command_json(
        &mut self,
        payload_json: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::Command {
            payload_json: payload_json.into(),
        })
    }

    /// Queues a token-authenticated reconnect request for `seat`.
    pub fn send_reconnect(
        &mut self,
        seat: u8,
        token: impl Into<String>,
    ) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::Reconnect {
            seat,
            token: token.into(),
        })
    }

    /// Queues a keepalive `Ping` carrying `nonce`.
    pub fn send_ping(&mut self, nonce: u64) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::Ping { nonce })
    }

    /// Queues a graceful `Leave` notification.
    pub fn send_leave(&mut self) -> Result<(), TcpNetError> {
        self.send_message(WireMessage::Leave)
    }

    fn send_message(&mut self, message: WireMessage) -> Result<(), TcpNetError> {
        if !self.is_connected() {
            return Err(TcpNetError::NotConnected);
        }
        self.cmd_tx
            .send(OutboundCommand::Send(message))
            .map_err(|_send_err| TcpNetError::NotConnected)
    }

    /// Gracefully notifies the server, stops the background IO thread, and joins it cleanly.
    pub fn disconnect(&mut self) {
        let _ = self.cmd_tx.send(OutboundCommand::Disconnect);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.shared.connected.store(false, Ordering::Release);
    }
}

impl Drop for LiveTcpClient {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn run_client_io(
    mut stream: TcpStream,
    max_payload_bytes: usize,
    cmd_rx: Receiver<OutboundCommand>,
    event_tx: Sender<ClientNetEvent>,
    shared: Arc<ClientShared>,
) {
    let mut read_buf: Vec<u8> = Vec::new();
    let mut write_buf: Vec<u8> = Vec::new();
    let max_read_buf = max_payload_bytes.saturating_mul(4).saturating_add(256);
    let mut next_seq: u64 = 1;
    let mut last_server_seq: u64 = 0;
    let mut has_seen_server_seq = false;
    let mut disconnect_reason: Option<String> = None;

    while disconnect_reason.is_none() {
        let mut did_work = false;

        // Drain outbound commands from the caller thread.
        loop {
            match cmd_rx.try_recv() {
                Ok(OutboundCommand::Send(msg)) => {
                    did_work = true;
                    let header_seat = match &msg {
                        WireMessage::Join { .. } => SERVER_SEAT_ID,
                        WireMessage::Reconnect { seat, .. } => *seat,
                        _ => {
                            let s = shared.seat.load(Ordering::Acquire);
                            if s == UNASSIGNED_SEAT_SENTINEL {
                                SERVER_SEAT_ID
                            } else {
                                s
                            }
                        }
                    };
                    match encode_wire_frame(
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
                            let _ = event_tx.send(ClientNetEvent::Error {
                                message: err.to_string(),
                            });
                        }
                    }
                }
                Ok(OutboundCommand::Disconnect) => {
                    let leave_seat = {
                        let s = shared.seat.load(Ordering::Acquire);
                        if s == UNASSIGNED_SEAT_SENTINEL {
                            SERVER_SEAT_ID
                        } else {
                            s
                        }
                    };
                    if let Ok(bytes) = encode_wire_frame(
                        leave_seat,
                        next_seq,
                        last_server_seq,
                        &WireMessage::Leave,
                        max_payload_bytes,
                    ) {
                        write_buf.extend_from_slice(&bytes);
                        let _ = flush_write_buf(&mut stream, &mut write_buf);
                    }
                    disconnect_reason = Some("client disconnected".to_string());
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnect_reason = Some("client handle dropped".to_string());
                    break;
                }
            }
        }

        if disconnect_reason.is_some() {
            break;
        }

        // Flush pending outbound bytes.
        match flush_write_buf(&mut stream, &mut write_buf) {
            Ok(wrote) => did_work |= wrote,
            Err(err) => {
                disconnect_reason = Some(format!("write failed: {err}"));
                break;
            }
        }

        // Read inbound bytes from the server.
        let mut chunk = [0u8; READ_CHUNK_BYTES];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => {
                    disconnect_reason = Some("server closed connection".to_string());
                    break;
                }
                Ok(read_n) => {
                    did_work = true;
                    read_buf.extend_from_slice(&chunk[..read_n]);
                    if read_buf.len() > max_read_buf {
                        let msg = "server frame buffer exceeded limit".to_string();
                        let _ = event_tx.send(ClientNetEvent::Error {
                            message: msg.clone(),
                        });
                        disconnect_reason = Some(msg);
                        break;
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => {
                    disconnect_reason = Some(format!("read failed: {err}"));
                    break;
                }
            }
        }

        // Decode buffered EFNT frames.
        loop {
            match try_pop_frame(&mut read_buf, max_payload_bytes) {
                Ok(Some(frame)) => {
                    did_work = true;
                    if has_seen_server_seq && frame.header.seq <= last_server_seq {
                        let msg = format!(
                            "non-monotonic server sequence number: got {}, expected > {last_server_seq}",
                            frame.header.seq
                        );
                        let _ = event_tx.send(ClientNetEvent::Error {
                            message: msg.clone(),
                        });
                        disconnect_reason = Some(msg);
                        break;
                    }
                    has_seen_server_seq = true;
                    last_server_seq = frame.header.seq;
                    match map_server_message(frame.message, &shared) {
                        MappedMessage::Event(ev) => {
                            let _ = event_tx.send(ev);
                        }
                        MappedMessage::ShuttingDown => {
                            disconnect_reason = Some("server shutting down".to_string());
                            break;
                        }
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = event_tx.send(ClientNetEvent::Error {
                        message: err.to_string(),
                    });
                    disconnect_reason = Some(format!("invalid server frame: {err}"));
                    break;
                }
            }
        }

        if !did_work && disconnect_reason.is_none() {
            thread::sleep(CLIENT_POLL_INTERVAL);
        }
    }

    shared.connected.store(false, Ordering::Release);
    let reason = disconnect_reason.unwrap_or_else(|| "connection closed".to_string());
    let _ = event_tx.send(ClientNetEvent::Disconnected { reason });
}

fn flush_write_buf(
    stream: &mut TcpStream,
    write_buf: &mut Vec<u8>,
) -> Result<bool, std::io::Error> {
    let mut wrote_any = false;
    while !write_buf.is_empty() {
        match stream.write(write_buf) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::WriteZero,
                    "socket closed during write",
                ));
            }
            Ok(written) => {
                wrote_any = true;
                write_buf.drain(..written);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(wrote_any)
}

enum MappedMessage {
    Event(ClientNetEvent),
    ShuttingDown,
}

fn map_server_message(message: WireMessage, shared: &ClientShared) -> MappedMessage {
    match message {
        WireMessage::Welcome {
            seat,
            reconnect_token,
            lobby,
        } => {
            shared.seat.store(seat, Ordering::Release);
            MappedMessage::Event(ClientNetEvent::Connected {
                seat,
                reconnect_token,
                lobby,
            })
        }
        WireMessage::Reconnected {
            seat,
            reconnect_token,
            lobby,
            match_started,
            snapshot_json,
        } => {
            shared.seat.store(seat, Ordering::Release);
            MappedMessage::Event(ClientNetEvent::Reconnected {
                seat,
                reconnect_token,
                lobby,
                match_started,
                snapshot_json,
            })
        }
        WireMessage::LobbyUpdate { lobby } => {
            MappedMessage::Event(ClientNetEvent::LobbyUpdated(lobby))
        }
        WireMessage::MatchStarted { snapshot_json } => {
            MappedMessage::Event(ClientNetEvent::MatchStarted { snapshot_json })
        }
        WireMessage::Snapshot { seq, snapshot_json } => {
            MappedMessage::Event(ClientNetEvent::Snapshot { seq, snapshot_json })
        }
        WireMessage::CommandRejected { reason } => {
            MappedMessage::Event(ClientNetEvent::CommandRejected { reason })
        }
        WireMessage::RulesetUpdated { ruleset_json } => {
            MappedMessage::Event(ClientNetEvent::RulesetUpdated { ruleset_json })
        }
        WireMessage::CustomDeckAccepted {
            seat,
            deck_id,
            deck_name,
        } => MappedMessage::Event(ClientNetEvent::CustomDeckAccepted {
            seat,
            deck_id,
            deck_name,
        }),
        WireMessage::PeerDisconnected { seat } => {
            MappedMessage::Event(ClientNetEvent::PeerDisconnected { seat })
        }
        WireMessage::PeerReconnected { seat } => {
            MappedMessage::Event(ClientNetEvent::PeerReconnected { seat })
        }
        WireMessage::PoliticsBroadcast {
            from_seat,
            payload_json,
        } => MappedMessage::Event(ClientNetEvent::PoliticsBroadcast {
            from_seat,
            payload_json,
        }),
        WireMessage::Pong { nonce } => MappedMessage::Event(ClientNetEvent::Pong { nonce }),
        WireMessage::Error { message } => MappedMessage::Event(ClientNetEvent::Error { message }),
        WireMessage::ServerShuttingDown => MappedMessage::ShuttingDown,
        other => MappedMessage::Event(ClientNetEvent::Error {
            message: format!("unexpected inbound client message variant: {other:?}"),
        }),
    }
}
