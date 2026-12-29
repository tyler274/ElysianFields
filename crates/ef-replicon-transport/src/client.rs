//! Bevy `0.20.1` client plugin bridging `bevy_replicon 0.45.11` over non-blocking
//! `EFNT`-framed `std::net` TCP.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_tcp_net::{SERVER_SEAT_ID, TcpNetError};

use crate::error::TransportError;
use crate::framing::{
    ControlMessage, DEFAULT_MAX_FRAME_BYTES, DEFAULT_MAX_INBOUND_BUFFER_BYTES, RepliconEnvelope,
    encode_control_frame, encode_data_frame, try_pop_envelope, validate_max_frame_bytes,
    validate_replicon_channel,
};
use crate::stats::TransportStats;

const READ_CHUNK_BYTES: usize = 8192;
const MAX_OUTBOUND_BUFFER_BYTES: usize = 1024 * 1024;
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const DIR_INBOUND: u8 = 0;
const DIR_OUTBOUND: u8 = 1;

/// Configuration for [`TcpClientHandle::connect`].
#[derive(Debug, Clone)]
pub struct TcpClientConfig {
    /// Target server TCP socket address.
    pub server_addr: SocketAddr,
    /// Maximum permitted payload bytes per `EFNT` envelope.
    pub max_frame_bytes: usize,
    /// Maximum unread bytes buffered before disconnecting fail-closed.
    pub max_inbound_buffer_bytes: usize,
    /// Timeout for the initial TCP socket connect syscall.
    pub connect_timeout: Duration,
}

impl TcpClientConfig {
    /// Creates a client config targeting `server_addr` with safe defaults.
    #[must_use]
    pub fn new(server_addr: SocketAddr) -> Self {
        Self {
            server_addr,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
            max_inbound_buffer_bytes: DEFAULT_MAX_INBOUND_BUFFER_BYTES,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
        }
    }

    /// Validates configuration bounds before connecting.
    pub fn validate(&self) -> Result<(), TransportError> {
        validate_max_frame_bytes(self.max_frame_bytes)?;
        if self.max_inbound_buffer_bytes < self.max_frame_bytes {
            return Err(TransportError::InvalidConfig(
                "max_inbound_buffer_bytes must be >= max_frame_bytes".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Lifecycle and diagnostic events emitted by [`EfRepliconTcpClientPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum ClientTransportEvent {
    /// Initial handshake accepted and seat assigned.
    Authenticated {
        /// Assigned seat index.
        seat: u8,
        /// Persistent Replicon `NetworkId`.
        network_id: u64,
        /// Issued secret reconnect token.
        reconnect_token: String,
    },
    /// Token-verified reconnect accepted.
    Reconnected {
        /// Reclaimed seat index.
        seat: u8,
        /// Persistent Replicon `NetworkId`.
        network_id: u64,
    },
    /// Server rejected handshake or reconnect attempt.
    AuthRejected {
        /// Human-readable reason.
        reason: String,
    },
    /// Echoed response to [`TcpClientHandle::send_ping`].
    Pong {
        /// Echoed caller nonce.
        nonce: u64,
    },
    /// Local transport disconnected from the server.
    Disconnected {
        /// Human-readable reason.
        reason: String,
    },
}

enum ClientSessionState {
    Disconnected,
    AwaitingAuth,
    Authenticated {
        seat: u8,
        network_id: u64,
        reconnect_token: String,
    },
}

/// Client transport handle stored as a Bevy resource.
#[derive(Resource)]
pub struct TcpClientHandle {
    stream: Option<TcpStream>,
    config: Option<TcpClientConfig>,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    write_offset: usize,
    session: ClientSessionState,
    last_reconnect_token: Option<String>,
    last_seat: Option<u8>,
    last_network_id: Option<u64>,
    next_seq: u64,
    last_recv_seq: u64,
    pending_state: Option<ClientState>,
    pending_disconnect_reason: Option<String>,
}

impl Default for TcpClientHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl TcpClientHandle {
    /// Creates an idle disconnected client handle.
    #[must_use]
    pub fn new() -> Self {
        Self {
            stream: None,
            config: None,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
            write_offset: 0,
            session: ClientSessionState::Disconnected,
            last_reconnect_token: None,
            last_seat: None,
            last_network_id: None,
            next_seq: 1,
            last_recv_seq: 0,
            pending_state: None,
            pending_disconnect_reason: None,
        }
    }

    /// Connects to `config.server_addr` and queues [`ControlMessage::AuthHello`].
    pub fn connect(
        &mut self,
        config: TcpClientConfig,
        token: impl Into<String>,
        requested_seat: Option<u8>,
        client_label: impl Into<String>,
    ) -> Result<(), TransportError> {
        self.open_stream(config)?;
        let msg = ControlMessage::AuthHello {
            token: token.into(),
            requested_seat,
            client_label: client_label.into(),
        };
        self.queue_control(SERVER_SEAT_ID, &msg)?;
        self.session = ClientSessionState::AwaitingAuth;
        self.pending_state = Some(ClientState::Connecting);
        Ok(())
    }

    /// Reconnects to `config.server_addr` using a previously issued `reconnect_token`.
    pub fn reconnect(
        &mut self,
        config: TcpClientConfig,
        reconnect_token: impl Into<String>,
    ) -> Result<(), TransportError> {
        self.open_stream(config)?;
        let msg = ControlMessage::Reconnect {
            reconnect_token: reconnect_token.into(),
        };
        self.queue_control(SERVER_SEAT_ID, &msg)?;
        self.session = ClientSessionState::AwaitingAuth;
        self.pending_state = Some(ClientState::Connecting);
        Ok(())
    }

    /// Gracefully disconnects from the server (preserving `last_reconnect_token`).
    pub fn disconnect(&mut self, reason: impl Into<String>) {
        let reason_str = reason.into();
        if self.stream.is_some() {
            let seat = self.assigned_seat().unwrap_or(SERVER_SEAT_ID);
            let _queued = self.queue_control(
                seat,
                &ControlMessage::Bye {
                    reason: reason_str.clone(),
                },
            );
            self.flush_writes();
        }
        self.teardown(reason_str);
    }

    /// Queues a keepalive ping frame carrying `nonce`.
    pub fn send_ping(&mut self, nonce: u64) -> Result<(), TransportError> {
        if self.stream.is_none() {
            return Err(TransportError::NotActive("client not connected".to_owned()));
        }
        let seat = self.assigned_seat().unwrap_or(SERVER_SEAT_ID);
        self.queue_control(seat, &ControlMessage::Ping { nonce })
    }

    /// Returns the assigned seat index while authenticated.
    #[must_use]
    pub const fn assigned_seat(&self) -> Option<u8> {
        match self.session {
            ClientSessionState::Authenticated { seat, .. } => Some(seat),
            ClientSessionState::Disconnected | ClientSessionState::AwaitingAuth => None,
        }
    }

    /// Returns the persistent `NetworkId` assigned during authentication.
    #[must_use]
    pub const fn assigned_network_id(&self) -> Option<u64> {
        match self.session {
            ClientSessionState::Authenticated { network_id, .. } => Some(network_id),
            ClientSessionState::Disconnected | ClientSessionState::AwaitingAuth => None,
        }
    }

    /// Returns the most recently issued reconnect token (retained after disconnect).
    #[must_use]
    pub fn reconnect_token(&self) -> Option<&str> {
        match &self.session {
            ClientSessionState::Authenticated {
                reconnect_token, ..
            } => Some(reconnect_token.as_str()),
            ClientSessionState::Disconnected | ClientSessionState::AwaitingAuth => {
                self.last_reconnect_token.as_deref()
            }
        }
    }

    /// Returns the last assigned seat index even after disconnect.
    #[must_use]
    pub const fn last_seat(&self) -> Option<u8> {
        self.last_seat
    }

    /// Returns the last assigned `NetworkId` even after disconnect.
    #[must_use]
    pub const fn last_network_id(&self) -> Option<u64> {
        self.last_network_id
    }

    /// Returns `true` if the TCP stream is currently open.
    #[must_use]
    pub const fn is_connected_socket(&self) -> bool {
        self.stream.is_some()
    }

    /// Returns `true` if the handshake has succeeded and the client is authenticated.
    #[must_use]
    pub const fn is_authenticated(&self) -> bool {
        matches!(self.session, ClientSessionState::Authenticated { .. })
    }

    fn open_stream(&mut self, config: TcpClientConfig) -> Result<(), TransportError> {
        config.validate()?;
        let stream = TcpStream::connect_timeout(&config.server_addr, config.connect_timeout)?;
        stream.set_nonblocking(true)?;
        let _nodelay = stream.set_nodelay(true);
        self.stream = Some(stream);
        self.config = Some(config);
        self.read_buf.clear();
        self.write_buf.clear();
        self.write_offset = 0;
        self.next_seq = 1;
        self.last_recv_seq = 0;
        self.pending_disconnect_reason = None;
        Ok(())
    }

    fn queue_control(&mut self, seat_id: u8, msg: &ControlMessage) -> Result<(), TransportError> {
        let max_frame_bytes = self
            .config
            .as_ref()
            .map(|c| c.max_frame_bytes)
            .unwrap_or(DEFAULT_MAX_FRAME_BYTES);
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let frame = encode_control_frame(seat_id, seq, self.last_recv_seq, msg, max_frame_bytes)?;
        let next_len = self.write_buf.len().saturating_add(frame.len());
        if next_len > MAX_OUTBOUND_BUFFER_BYTES {
            return Err(TransportError::BufferOverflow {
                actual: next_len,
                max: MAX_OUTBOUND_BUFFER_BYTES,
            });
        }
        self.write_buf.extend_from_slice(&frame);
        Ok(())
    }

    fn flush_writes(&mut self) {
        let Some(stream) = self.stream.as_mut() else {
            return;
        };
        let mut disconnect_reason = None;
        while self.write_offset < self.write_buf.len() {
            match stream.write(&self.write_buf[self.write_offset..]) {
                Ok(0) => {
                    disconnect_reason = Some("server closed during write".to_owned());
                    break;
                }
                Ok(n) => {
                    self.write_offset += n;
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) => {
                    disconnect_reason = Some(format!("write error: {err}"));
                    break;
                }
            }
        }
        if self.write_offset >= self.write_buf.len() {
            self.write_buf.clear();
            self.write_offset = 0;
        } else if self.write_offset > 0 && self.write_offset >= self.write_buf.len() / 2 {
            self.write_buf.drain(..self.write_offset);
            self.write_offset = 0;
        }
        if let Some(reason) = disconnect_reason {
            self.teardown(reason);
        }
    }

    fn teardown(&mut self, reason: String) {
        self.stream = None;
        self.read_buf.clear();
        self.write_buf.clear();
        self.write_offset = 0;
        self.session = ClientSessionState::Disconnected;
        self.pending_state = Some(ClientState::Disconnected);
        self.pending_disconnect_reason = Some(reason);
    }
}

/// Bevy plugin providing non-blocking `EFNT`-framed TCP transport for `bevy_replicon 0.45.11` clients.
#[derive(Default)]
pub struct EfRepliconTcpClientPlugin;

impl EfRepliconTcpClientPlugin {
    /// Creates a new client transport plugin instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Plugin for EfRepliconTcpClientPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TcpClientHandle>()
            .init_resource::<TransportStats>()
            .add_message::<ClientTransportEvent>()
            .add_systems(
                PreUpdate,
                client_receive_packets.in_set(ClientSystems::ReceivePackets),
            )
            .add_systems(
                PostUpdate,
                client_send_packets.in_set(ClientSystems::SendPackets),
            );
    }
}

fn client_receive_packets(
    mut handle: ResMut<TcpClientHandle>,
    mut stats: ResMut<TransportStats>,
    mut client_messages: ResMut<ClientMessages>,
    channels: Res<RepliconChannels>,
    mut next_state: ResMut<NextState<ClientState>>,
    mut events: MessageWriter<ClientTransportEvent>,
) {
    if let Some(state) = handle.pending_state.take() {
        next_state.set_if_different(state);
    }
    if let Some(reason) = handle.pending_disconnect_reason.take() {
        events.write(ClientTransportEvent::Disconnected { reason });
    }

    let Some(cfg) = handle.config.clone() else {
        return;
    };
    if handle.stream.is_none() {
        return;
    }

    // Flush any queued AuthHello/Reconnect immediately before reading.
    handle.flush_writes();
    if handle.stream.is_none() {
        if let Some(state) = handle.pending_state.take() {
            next_state.set_if_different(state);
        }
        if let Some(reason) = handle.pending_disconnect_reason.take() {
            events.write(ClientTransportEvent::Disconnected { reason });
        }
        return;
    }

    let peer_closed = match read_client_bytes(&mut handle, cfg.max_inbound_buffer_bytes) {
        Ok(eof) => eof,
        Err(err) => {
            record_client_reject_stats(&mut stats, &err);
            handle.teardown(err.to_string());
            if let Some(state) = handle.pending_state.take() {
                next_state.set_if_different(state);
            }
            if let Some(reason) = handle.pending_disconnect_reason.take() {
                events.write(ClientTransportEvent::Disconnected { reason });
            }
            return;
        }
    };

    let max_server_channels = channels.server_channels().len();
    loop {
        if handle.stream.is_none() {
            break;
        }
        match try_pop_envelope(
            &mut handle.read_buf,
            cfg.max_frame_bytes,
            max_server_channels,
        ) {
            Ok(Some(decoded)) => {
                if decoded.header.seat_id != SERVER_SEAT_ID {
                    stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
                    handle.teardown(format!(
                        "spoofed server origin seat_id {}",
                        decoded.header.seat_id
                    ));
                    break;
                }
                let frame_len =
                    ef_commander_tcp_net::HEADER_LEN + decoded.header.payload_len as usize;
                stats.frames_received = stats.frames_received.saturating_add(1);
                stats.bytes_received = stats.bytes_received.saturating_add(frame_len as u64);
                stats.record_frame_digest(
                    DIR_INBOUND,
                    decoded.header.seat_id,
                    decoded.header.channel_id,
                    decoded.header.seq,
                    decoded.header.payload_len as usize,
                );
                handle.last_recv_seq = decoded.header.seq;
                handle_client_envelope(
                    &mut handle,
                    &mut stats,
                    &mut client_messages,
                    &mut events,
                    decoded.envelope,
                    max_server_channels,
                );
            }
            Ok(None) => break,
            Err(err) => {
                record_client_reject_stats(&mut stats, &err);
                handle.teardown(err.to_string());
                break;
            }
        }
    }

    if peer_closed && handle.stream.is_some() {
        handle.teardown("server closed connection".to_owned());
    }

    if let Some(state) = handle.pending_state.take() {
        next_state.set_if_different(state);
    }
    if let Some(reason) = handle.pending_disconnect_reason.take() {
        events.write(ClientTransportEvent::Disconnected { reason });
    }
}

fn read_client_bytes(
    handle: &mut TcpClientHandle,
    max_inbound_buffer_bytes: usize,
) -> Result<bool, TransportError> {
    let Some(stream) = handle.stream.as_mut() else {
        return Ok(false);
    };
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let mut peer_closed = false;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                peer_closed = true;
                break;
            }
            Ok(n) => {
                let next_len = handle.read_buf.len().saturating_add(n);
                if next_len > max_inbound_buffer_bytes {
                    return Err(TransportError::BufferOverflow {
                        actual: next_len,
                        max: max_inbound_buffer_bytes,
                    });
                }
                handle.read_buf.extend_from_slice(&chunk[..n]);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(TransportError::Io(err)),
        }
    }
    Ok(peer_closed)
}

fn handle_client_envelope(
    handle: &mut TcpClientHandle,
    stats: &mut TransportStats,
    client_messages: &mut ClientMessages,
    events: &mut MessageWriter<ClientTransportEvent>,
    envelope: RepliconEnvelope,
    max_server_channels: usize,
) {
    match envelope {
        RepliconEnvelope::Control(ControlMessage::AuthAccepted {
            network_id,
            seat,
            reconnect_token,
            ..
        }) => {
            handle.last_seat = Some(seat);
            handle.last_network_id = Some(network_id);
            handle.last_reconnect_token = Some(reconnect_token.clone());
            handle.session = ClientSessionState::Authenticated {
                seat,
                network_id,
                reconnect_token: reconnect_token.clone(),
            };
            handle.pending_state = Some(ClientState::Connected);
            stats.auth_accepts = stats.auth_accepts.saturating_add(1);
            stats.active_clients = 1;
            events.write(ClientTransportEvent::Authenticated {
                seat,
                network_id,
                reconnect_token,
            });
        }
        RepliconEnvelope::Control(ControlMessage::Reconnected {
            network_id,
            seat,
            reconnect_token,
            ..
        }) => {
            handle.last_seat = Some(seat);
            handle.last_network_id = Some(network_id);
            handle.last_reconnect_token = Some(reconnect_token.clone());
            handle.session = ClientSessionState::Authenticated {
                seat,
                network_id,
                reconnect_token: reconnect_token.clone(),
            };
            handle.pending_state = Some(ClientState::Connected);
            stats.reconnects = stats.reconnects.saturating_add(1);
            stats.active_clients = 1;
            events.write(ClientTransportEvent::Reconnected { seat, network_id });
        }
        RepliconEnvelope::Control(ControlMessage::AuthRejected { reason }) => {
            stats.auth_rejects = stats.auth_rejects.saturating_add(1);
            events.write(ClientTransportEvent::AuthRejected {
                reason: reason.clone(),
            });
            handle.teardown(reason);
        }
        RepliconEnvelope::Control(ControlMessage::Pong { nonce }) => {
            events.write(ClientTransportEvent::Pong { nonce });
        }
        RepliconEnvelope::Control(ControlMessage::Bye { reason }) => {
            stats.disconnects = stats.disconnects.saturating_add(1);
            stats.active_clients = 0;
            handle.teardown(reason);
        }
        RepliconEnvelope::Control(_) => {
            stats.malformed_frames_rejected = stats.malformed_frames_rejected.saturating_add(1);
        }
        RepliconEnvelope::Data {
            replicon_channel,
            bytes,
        } => {
            if !handle.is_authenticated() {
                stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
                return;
            }
            if validate_replicon_channel(replicon_channel, max_server_channels).is_err() {
                stats.channel_oob_rejected = stats.channel_oob_rejected.saturating_add(1);
                return;
            }
            client_messages.insert_received(replicon_channel, bytes);
            stats.replicon_messages_received = stats.replicon_messages_received.saturating_add(1);
        }
    }
}

fn client_send_packets(
    mut handle: ResMut<TcpClientHandle>,
    mut stats: ResMut<TransportStats>,
    mut client_messages: ResMut<ClientMessages>,
    channels: Res<RepliconChannels>,
) {
    let Some(cfg) = handle.config.clone() else {
        return;
    };
    if handle.stream.is_none() {
        return;
    }

    let outbound: Vec<(usize, bevy_replicon::bytes::Bytes)> =
        client_messages.drain_sent().collect();
    if let Some(seat) = handle.assigned_seat() {
        let max_client_channels = channels.client_channels().len();
        for (channel_id, payload) in outbound {
            if validate_replicon_channel(channel_id, max_client_channels).is_err() {
                stats.channel_oob_rejected = stats.channel_oob_rejected.saturating_add(1);
                continue;
            }
            let seq = handle.next_seq;
            handle.next_seq = handle.next_seq.saturating_add(1);
            match encode_data_frame(
                seat,
                seq,
                handle.last_recv_seq,
                channel_id,
                &payload,
                cfg.max_frame_bytes,
            ) {
                Ok(frame) => {
                    let next_len = handle.write_buf.len().saturating_add(frame.len());
                    if next_len > MAX_OUTBOUND_BUFFER_BYTES {
                        let err = TransportError::BufferOverflow {
                            actual: next_len,
                            max: MAX_OUTBOUND_BUFFER_BYTES,
                        };
                        record_client_reject_stats(&mut stats, &err);
                        handle.teardown(err.to_string());
                        return;
                    }
                    stats.frames_sent = stats.frames_sent.saturating_add(1);
                    stats.bytes_sent = stats.bytes_sent.saturating_add(frame.len() as u64);
                    stats.replicon_messages_sent = stats.replicon_messages_sent.saturating_add(1);
                    stats.record_frame_digest(
                        DIR_OUTBOUND,
                        seat,
                        ef_commander_tcp_net::CHANNEL_SYNC,
                        seq,
                        payload.len() + crate::framing::DATA_CHANNEL_PREFIX_LEN,
                    );
                    handle.write_buf.extend_from_slice(&frame);
                }
                Err(err) => {
                    record_client_reject_stats(&mut stats, &err);
                }
            }
        }
    }

    handle.flush_writes();
}

fn record_client_reject_stats(stats: &mut TransportStats, err: &TransportError) {
    match err {
        TransportError::FrameTooLarge { .. }
        | TransportError::BufferOverflow { .. }
        | TransportError::Efnt(TcpNetError::PayloadTooLarge { .. }) => {
            stats.oversized_frames_rejected = stats.oversized_frames_rejected.saturating_add(1);
        }
        TransportError::ChannelOutOfBounds { .. } => {
            stats.channel_oob_rejected = stats.channel_oob_rejected.saturating_add(1);
        }
        TransportError::SpoofedSeat { .. } => {
            stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
        }
        TransportError::Efnt(_)
        | TransportError::Json(_)
        | TransportError::DataEnvelopeTooShort { .. } => {
            stats.malformed_frames_rejected = stats.malformed_frames_rejected.saturating_add(1);
        }
        TransportError::Auth(_)
        | TransportError::Io(_)
        | TransportError::InvalidConfig(_)
        | TransportError::NotActive(_)
        | TransportError::WsConnectionUnavailable { .. } => {}
    }
}
