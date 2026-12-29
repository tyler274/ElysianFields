//! Bevy `0.20.1` server plugin bridging `bevy_replicon 0.45.11` over non-blocking
//! `EFNT`-framed `std::net` TCP and optional [`WebSocketFrameTransport`] adapters.

use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_tcp_net::{POD_SEAT_COUNT, SERVER_SEAT_ID, TcpNetError};

use crate::auth::{AuthPolicy, AuthTable};
use crate::error::TransportError;
use crate::framing::{
    ControlMessage, DEFAULT_MAX_FRAME_BYTES, DEFAULT_MAX_INBOUND_BUFFER_BYTES, RepliconEnvelope,
    encode_control_frame, encode_data_frame, try_pop_envelope, validate_max_frame_bytes,
    validate_max_seats, validate_replicon_channel,
};
use crate::stats::TransportStats;
use crate::ws_adapter::{WebSocketFrameTransport, WsConnId, WsInboundFrame};

const DEFAULT_REPLICON_MTU: usize = 1200;
const READ_CHUNK_BYTES: usize = 8192;
const MAX_OUTBOUND_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_ACCEPTS_PER_TICK_CEILING: usize = 64;
const DIR_INBOUND: u8 = 0;
const DIR_OUTBOUND: u8 = 1;

/// Configuration for [`EfRepliconTcpServerPlugin`] and [`TcpServerHandle::bind`].
#[derive(Debug, Clone)]
pub struct TcpServerConfig {
    /// Local TCP bind address (supports `127.0.0.1:0` ephemeral port).
    pub bind_addr: SocketAddr,
    /// Maximum concurrent authenticated seats (`1..=4`).
    pub max_seats: u8,
    /// Maximum concurrent sockets/WS peers including unauthenticated handshakes.
    pub max_connections: usize,
    /// Maximum permitted payload bytes per `EFNT` envelope.
    pub max_frame_bytes: usize,
    /// Maximum unread bytes buffered per connection before closing fail-closed.
    pub max_inbound_buffer_bytes: usize,
    /// Idle timeout before unauthenticated connections are reaped.
    pub unauth_idle_timeout: Duration,
    /// MTU hint passed to `bevy_replicon`'s `ConnectedClient::max_size`.
    pub replicon_mtu: usize,
    /// Server-authoritative handshake token acceptance policy.
    pub auth_policy: AuthPolicy,
}

impl TcpServerConfig {
    /// Creates a config binding to `bind_addr` with safe defaults.
    #[must_use]
    pub fn new(bind_addr: SocketAddr) -> Self {
        Self {
            bind_addr,
            max_seats: POD_SEAT_COUNT as u8,
            max_connections: 16,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
            max_inbound_buffer_bytes: DEFAULT_MAX_INBOUND_BUFFER_BYTES,
            unauth_idle_timeout: Duration::from_secs(5),
            replicon_mtu: DEFAULT_REPLICON_MTU,
            auth_policy: AuthPolicy::OpenUnique,
        }
    }

    /// Validates configuration bounds before binding a listener.
    pub fn validate(&self) -> Result<(), TransportError> {
        validate_max_seats(self.max_seats)?;
        validate_max_frame_bytes(self.max_frame_bytes)?;
        if self.max_connections == 0 {
            return Err(TransportError::InvalidConfig(
                "max_connections must be at least 1".to_owned(),
            ));
        }
        if self.max_inbound_buffer_bytes < self.max_frame_bytes {
            return Err(TransportError::InvalidConfig(
                "max_inbound_buffer_bytes must be >= max_frame_bytes".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Lifecycle and security events emitted by [`EfRepliconTcpServerPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum ServerTransportEvent {
    /// Server listener transitioned to running.
    Started {
        /// Bound socket address.
        addr: SocketAddr,
    },
    /// Server listener stopped.
    Stopped,
    /// A client authenticated into a fresh seat binding.
    ClientAuthenticated {
        /// Assigned seat index.
        seat: u8,
        /// Persistent Replicon `NetworkId`.
        network_id: u64,
        /// Spawned ECS client entity.
        entity: Entity,
    },
    /// A previously disconnected client reclaimed its seat binding.
    ClientReconnected {
        /// Reclaimed seat index.
        seat: u8,
        /// Persistent Replicon `NetworkId`.
        network_id: u64,
        /// Newly spawned ECS client entity.
        entity: Entity,
    },
    /// An authenticated client disconnected.
    ClientDisconnected {
        /// Seat index that disconnected.
        seat: u8,
        /// Despawned ECS client entity.
        entity: Entity,
        /// Human-readable reason.
        reason: String,
    },
    /// A connection or frame was rejected fail-closed.
    FrameRejected {
        /// Human-readable reason.
        reason: String,
    },
}

enum ConnTransport {
    Tcp {
        stream: TcpStream,
        write_buf: Vec<u8>,
        write_offset: usize,
    },
    Ws {
        ws_id: WsConnId,
    },
}

struct ServerConn {
    transport: ConnTransport,
    read_buf: Vec<u8>,
    bound_seat: Option<u8>,
    bound_entity: Option<Entity>,
    next_seq: u64,
    last_recv_seq: u64,
    connected_at: Instant,
    closing: bool,
    close_reason: Option<String>,
}

/// Server transport handle stored as a Bevy resource.
#[derive(Resource)]
pub struct TcpServerHandle {
    listener: Option<TcpListener>,
    local_addr: Option<SocketAddr>,
    config: Option<TcpServerConfig>,
    ws_transport: Option<Box<dyn WebSocketFrameTransport>>,
    conns: HashMap<u64, ServerConn>,
    ws_to_conn: HashMap<WsConnId, u64>,
    entity_to_conn: HashMap<Entity, u64>,
    pending_disconnect_entities: HashSet<Entity>,
    next_conn_id: u64,
    pending_start: bool,
    pending_stop: bool,
    last_bind_error: Option<String>,
}

impl Default for TcpServerHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl TcpServerHandle {
    /// Creates an idle server handle ready for [`Self::bind`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            listener: None,
            local_addr: None,
            config: None,
            ws_transport: None,
            conns: HashMap::new(),
            ws_to_conn: HashMap::new(),
            entity_to_conn: HashMap::new(),
            pending_disconnect_entities: HashSet::new(),
            next_conn_id: 1,
            pending_start: false,
            pending_stop: false,
            last_bind_error: None,
        }
    }

    /// Returns the error from the initial plugin startup bind attempt, if any.
    #[must_use]
    pub fn last_bind_error(&self) -> Option<&str> {
        self.last_bind_error.as_deref()
    }

    /// Binds a non-blocking TCP listener with `config` and queues transition to [`ServerState::Running`].
    pub fn bind(&mut self, config: TcpServerConfig) -> Result<SocketAddr, TransportError> {
        config.validate()?;
        let listener = TcpListener::bind(config.bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        self.listener = Some(listener);
        self.local_addr = Some(addr);
        self.config = Some(config);
        self.pending_start = true;
        self.pending_stop = false;
        Ok(addr)
    }

    /// Attaches a [`WebSocketFrameTransport`] adapter for browser cross-play peers.
    pub fn attach_ws_transport(&mut self, transport: Box<dyn WebSocketFrameTransport>) {
        self.ws_transport = Some(transport);
    }

    /// Returns the bound listener address, if running.
    #[must_use]
    pub const fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    /// Returns `true` when the listener is bound and accepting connections.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.listener.is_some()
    }

    /// Stops the server listener and marks all active connections for teardown on the next tick.
    pub fn stop(&mut self) {
        self.listener = None;
        self.local_addr = None;
        self.pending_stop = true;
        self.pending_start = false;
        for conn in self.conns.values_mut() {
            conn.closing = true;
            conn.close_reason = Some("server stopping".to_owned());
        }
    }

    fn alloc_conn_id(&mut self) -> u64 {
        let id = self.next_conn_id;
        self.next_conn_id = self.next_conn_id.saturating_add(1);
        id
    }

    fn enqueue_frame(&mut self, conn_id: u64, bytes: Vec<u8>) {
        let Some(conn) = self.conns.get_mut(&conn_id) else {
            return;
        };
        match &mut conn.transport {
            ConnTransport::Tcp { write_buf, .. } => {
                if write_buf.len().saturating_add(bytes.len()) > MAX_OUTBOUND_BUFFER_BYTES {
                    conn.closing = true;
                    conn.close_reason = Some("outbound buffer overflow".to_owned());
                    return;
                }
                write_buf.extend_from_slice(&bytes);
            }
            ConnTransport::Ws { ws_id } => {
                if let Some(ws) = self.ws_transport.as_mut() {
                    let _sent = ws.send_frame(*ws_id, bytes);
                }
            }
        }
    }

    fn flush_tcp_conn(&mut self, conn_id: u64) {
        let Some(conn) = self.conns.get_mut(&conn_id) else {
            return;
        };
        if let ConnTransport::Tcp {
            stream,
            write_buf,
            write_offset,
        } = &mut conn.transport
        {
            while *write_offset < write_buf.len() {
                match stream.write(&write_buf[*write_offset..]) {
                    Ok(0) => {
                        conn.closing = true;
                        conn.close_reason = Some("peer closed during write".to_owned());
                        break;
                    }
                    Ok(n) => {
                        *write_offset += n;
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        break;
                    }
                    Err(err) => {
                        conn.closing = true;
                        conn.close_reason = Some(format!("write error: {err}"));
                        break;
                    }
                }
            }
            if *write_offset >= write_buf.len() {
                write_buf.clear();
                *write_offset = 0;
            } else if *write_offset > 0 && *write_offset >= write_buf.len() / 2 {
                write_buf.drain(..*write_offset);
                *write_offset = 0;
            }
        }
    }
}

/// Bevy plugin providing non-blocking `EFNT`-framed TCP (and optional WebSocket adapter)
/// transport for `bevy_replicon 0.45.11` servers.
#[derive(Default)]
pub struct EfRepliconTcpServerPlugin {
    /// Optional startup configuration automatically bound during [`Plugin::build`].
    pub initial_config: Option<TcpServerConfig>,
}

impl EfRepliconTcpServerPlugin {
    /// Creates a plugin with no startup listener (bind later via [`TcpServerHandle::bind`]).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            initial_config: None,
        }
    }

    /// Creates a plugin that binds `config` immediately during [`Plugin::build`].
    #[must_use]
    pub fn with_config(config: TcpServerConfig) -> Self {
        Self {
            initial_config: Some(config),
        }
    }
}

impl Plugin for EfRepliconTcpServerPlugin {
    fn build(&self, app: &mut App) {
        let mut handle = TcpServerHandle::new();
        let initial_policy = self
            .initial_config
            .as_ref()
            .map(|c| (c.max_seats, c.auth_policy.clone()))
            .unwrap_or_else(|| (POD_SEAT_COUNT as u8, AuthPolicy::OpenUnique));

        if let Some(config) = self.initial_config.clone()
            && let Err(err) = handle.bind(config)
        {
            handle.last_bind_error = Some(err.to_string());
        }

        app.insert_resource(handle)
            .insert_resource(AuthTable::new(initial_policy.0, initial_policy.1))
            .init_resource::<TransportStats>()
            .add_message::<ServerTransportEvent>()
            .add_systems(
                PreUpdate,
                server_receive_packets.in_set(ServerSystems::ReceivePackets),
            )
            .add_systems(
                PostUpdate,
                server_send_packets.in_set(ServerSystems::SendPackets),
            );
    }
}

#[allow(clippy::too_many_arguments)]
fn server_receive_packets(
    mut commands: Commands,
    mut handle: ResMut<TcpServerHandle>,
    mut auth: ResMut<AuthTable>,
    mut stats: ResMut<TransportStats>,
    mut server_messages: ResMut<ServerMessages>,
    channels: Res<RepliconChannels>,
    mut next_state: ResMut<NextState<ServerState>>,
    mut disconnect_requests: MessageReader<DisconnectRequest>,
    mut events: MessageWriter<ServerTransportEvent>,
    server_tick: Res<bevy_replicon::server::server_tick::ServerTick>,
) {
    if handle.pending_start {
        handle.pending_start = false;
        if let Some(cfg) = handle.config.clone() {
            *auth = AuthTable::new(cfg.max_seats, cfg.auth_policy);
        }
        next_state.set_if_different(ServerState::Running);
        if let Some(addr) = handle.local_addr {
            events.write(ServerTransportEvent::Started { addr });
        }
    }

    for req in disconnect_requests.read() {
        let _inserted = handle.pending_disconnect_entities.insert(req.client);
    }

    let Some(cfg) = handle.config.clone() else {
        if handle.pending_stop {
            handle.pending_stop = false;
            next_state.set_if_different(ServerState::Stopped);
            events.write(ServerTransportEvent::Stopped);
        }
        return;
    };

    accept_tcp_peers(&mut handle, &cfg, &mut stats, &mut events);
    poll_ws_peers(&mut handle, &cfg, &mut stats, &mut events);

    let max_client_channels = channels.client_channels().len();
    let now = Instant::now();
    let conn_ids: Vec<u64> = handle.conns.keys().copied().collect();

    for conn_id in conn_ids {
        // Read non-blocking TCP bytes if this is a TCP peer.
        let peer_eof =
            match read_tcp_into_buffer(&mut handle, conn_id, cfg.max_inbound_buffer_bytes) {
                Ok(eof) => eof,
                Err(err) => {
                    record_reject_stats(&mut stats, &err);
                    events.write(ServerTransportEvent::FrameRejected {
                        reason: err.to_string(),
                    });
                    if let Some(conn) = handle.conns.get_mut(&conn_id) {
                        conn.closing = true;
                        conn.close_reason = Some(err.to_string());
                    }
                    continue;
                }
            };

        // Enforce unauthenticated idle timeout.
        if let Some(conn) = handle.conns.get_mut(&conn_id)
            && conn.bound_seat.is_none()
            && !conn.closing
            && now.duration_since(conn.connected_at) >= cfg.unauth_idle_timeout
        {
            conn.closing = true;
            conn.close_reason = Some("unauthenticated idle timeout".to_owned());
            continue;
        }

        // Drain all complete EFNT envelopes in this connection's read buffer.
        loop {
            let pop_res = {
                let Some(conn) = handle.conns.get_mut(&conn_id) else {
                    break;
                };
                if conn.closing {
                    break;
                }
                try_pop_envelope(&mut conn.read_buf, cfg.max_frame_bytes, max_client_channels)
            };

            match pop_res {
                Ok(Some(decoded)) => {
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
                    handle_server_envelope(
                        &mut commands,
                        &mut handle,
                        &mut auth,
                        &mut stats,
                        &mut server_messages,
                        &mut events,
                        conn_id,
                        decoded.header.seat_id,
                        decoded.header.seq,
                        decoded.envelope,
                        &cfg,
                        server_tick.get(),
                        max_client_channels,
                    );
                }
                Ok(None) => break,
                Err(err) => {
                    record_reject_stats(&mut stats, &err);
                    events.write(ServerTransportEvent::FrameRejected {
                        reason: err.to_string(),
                    });
                    send_control_and_close(
                        &mut handle,
                        &mut stats,
                        conn_id,
                        ControlMessage::Bye {
                            reason: err.to_string(),
                        },
                        cfg.max_frame_bytes,
                    );
                    break;
                }
            }
        }

        if peer_eof
            && let Some(conn) = handle.conns.get_mut(&conn_id)
            && !conn.closing
        {
            conn.closing = true;
            if conn.close_reason.is_none() {
                conn.close_reason = Some("peer disconnected".to_owned());
            }
        }
    }

    reap_closed_conns(
        &mut commands,
        &mut handle,
        &mut auth,
        &mut stats,
        &mut events,
    );

    if handle.pending_stop {
        handle.pending_stop = false;
        next_state.set_if_different(ServerState::Stopped);
        events.write(ServerTransportEvent::Stopped);
    }
}

fn accept_tcp_peers(
    handle: &mut TcpServerHandle,
    cfg: &TcpServerConfig,
    stats: &mut TransportStats,
    events: &mut MessageWriter<ServerTransportEvent>,
) {
    let Some(listener) = handle.listener.as_ref() else {
        return;
    };
    let max_accepts = cfg
        .max_connections
        .saturating_mul(2)
        .clamp(1, MAX_ACCEPTS_PER_TICK_CEILING);
    let mut accepted = Vec::new();
    while accepted.len() < max_accepts {
        match listener.accept() {
            Ok((stream, _addr)) => accepted.push(stream),
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => {
                events.write(ServerTransportEvent::FrameRejected {
                    reason: format!("accept error: {err}"),
                });
                break;
            }
        }
    }

    for stream in accepted {
        if handle.conns.len() >= cfg.max_connections {
            stats.auth_rejects = stats.auth_rejects.saturating_add(1);
            events.write(ServerTransportEvent::FrameRejected {
                reason: "max_connections reached".to_owned(),
            });
            let _rejected = stream;
            continue;
        }
        if let Err(err) = stream.set_nonblocking(true) {
            events.write(ServerTransportEvent::FrameRejected {
                reason: format!("failed to set nonblocking: {err}"),
            });
            continue;
        }
        let _nodelay = stream.set_nodelay(true);
        let id = handle.alloc_conn_id();
        let _old = handle.conns.insert(
            id,
            ServerConn {
                transport: ConnTransport::Tcp {
                    stream,
                    write_buf: Vec::new(),
                    write_offset: 0,
                },
                read_buf: Vec::new(),
                bound_seat: None,
                bound_entity: None,
                next_seq: 1,
                last_recv_seq: 0,
                connected_at: Instant::now(),
                closing: false,
                close_reason: None,
            },
        );
    }
}

fn poll_ws_peers(
    handle: &mut TcpServerHandle,
    cfg: &TcpServerConfig,
    stats: &mut TransportStats,
    events: &mut MessageWriter<ServerTransportEvent>,
) {
    let inbound = {
        let Some(ws) = handle.ws_transport.as_mut() else {
            return;
        };
        match ws.poll_inbound() {
            Ok(frames) => frames,
            Err(err) => {
                events.write(ServerTransportEvent::FrameRejected {
                    reason: format!("ws poll error: {err}"),
                });
                return;
            }
        }
    };

    for item in inbound {
        match item {
            WsInboundFrame::Connected { conn_id: ws_id } => {
                if handle.ws_to_conn.contains_key(&ws_id) {
                    continue;
                }
                if handle.conns.len() >= cfg.max_connections {
                    stats.auth_rejects = stats.auth_rejects.saturating_add(1);
                    if let Some(ws) = handle.ws_transport.as_mut() {
                        let _closed = ws.close_conn(ws_id, "max_connections reached");
                    }
                    continue;
                }
                let id = handle.alloc_conn_id();
                let _old_ws = handle.ws_to_conn.insert(ws_id, id);
                let _old_conn = handle.conns.insert(
                    id,
                    ServerConn {
                        transport: ConnTransport::Ws { ws_id },
                        read_buf: Vec::new(),
                        bound_seat: None,
                        bound_entity: None,
                        next_seq: 1,
                        last_recv_seq: 0,
                        connected_at: Instant::now(),
                        closing: false,
                        close_reason: None,
                    },
                );
            }
            WsInboundFrame::Binary {
                conn_id: ws_id,
                payload,
            } => {
                let Some(&id) = handle.ws_to_conn.get(&ws_id) else {
                    continue;
                };
                if let Some(conn) = handle.conns.get_mut(&id) {
                    if conn.read_buf.len().saturating_add(payload.len())
                        > cfg.max_inbound_buffer_bytes
                    {
                        stats.oversized_frames_rejected =
                            stats.oversized_frames_rejected.saturating_add(1);
                        conn.closing = true;
                        conn.close_reason = Some("ws inbound buffer overflow".to_owned());
                    } else {
                        conn.read_buf.extend_from_slice(&payload);
                    }
                }
            }
            WsInboundFrame::Disconnected {
                conn_id: ws_id,
                reason,
            } => {
                if let Some(&id) = handle.ws_to_conn.get(&ws_id)
                    && let Some(conn) = handle.conns.get_mut(&id)
                {
                    conn.closing = true;
                    conn.close_reason = Some(reason);
                }
            }
        }
    }
}

fn read_tcp_into_buffer(
    handle: &mut TcpServerHandle,
    conn_id: u64,
    max_inbound_buffer_bytes: usize,
) -> Result<bool, TransportError> {
    let Some(conn) = handle.conns.get_mut(&conn_id) else {
        return Ok(false);
    };
    let ConnTransport::Tcp { stream, .. } = &mut conn.transport else {
        return Ok(false);
    };
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let mut peer_eof = false;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                peer_eof = true;
                break;
            }
            Ok(n) => {
                let next_len = conn.read_buf.len().saturating_add(n);
                if next_len > max_inbound_buffer_bytes {
                    return Err(TransportError::BufferOverflow {
                        actual: next_len,
                        max: max_inbound_buffer_bytes,
                    });
                }
                conn.read_buf.extend_from_slice(&chunk[..n]);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(TransportError::Io(err)),
        }
    }
    Ok(peer_eof)
}

#[allow(clippy::too_many_arguments)]
fn handle_server_envelope(
    commands: &mut Commands,
    handle: &mut TcpServerHandle,
    auth: &mut AuthTable,
    stats: &mut TransportStats,
    server_messages: &mut ServerMessages,
    events: &mut MessageWriter<ServerTransportEvent>,
    conn_id: u64,
    claimed_seat: u8,
    seq: u64,
    envelope: RepliconEnvelope,
    cfg: &TcpServerConfig,
    server_tick: u32,
    max_client_channels: usize,
) {
    let bound = handle
        .conns
        .get(&conn_id)
        .map(|c| (c.bound_seat, c.bound_entity));
    let Some((bound_seat, bound_entity)) = bound else {
        return;
    };

    if let Some(conn) = handle.conns.get_mut(&conn_id) {
        conn.last_recv_seq = seq;
    }

    match envelope {
        RepliconEnvelope::Control(ControlMessage::AuthHello {
            token,
            requested_seat,
            client_label,
        }) => {
            if bound_seat.is_some() {
                stats.auth_rejects = stats.auth_rejects.saturating_add(1);
                send_control_and_close(
                    handle,
                    stats,
                    conn_id,
                    ControlMessage::AuthRejected {
                        reason: "already authenticated".to_owned(),
                    },
                    cfg.max_frame_bytes,
                );
                return;
            }
            let tentative_entity = commands
                .spawn(ConnectedClient {
                    max_size: cfg.replicon_mtu,
                })
                .id();
            match auth.bind_client(&token, requested_seat, client_label, tentative_entity) {
                Ok(binding) => {
                    commands.entity(tentative_entity).insert(binding.network_id);
                    if let Some(conn) = handle.conns.get_mut(&conn_id) {
                        conn.bound_seat = Some(binding.seat);
                        conn.bound_entity = Some(tentative_entity);
                    }
                    let _old = handle.entity_to_conn.insert(tentative_entity, conn_id);
                    stats.auth_accepts = stats.auth_accepts.saturating_add(1);
                    stats.active_clients = auth.active_count() as u64;
                    events.write(ServerTransportEvent::ClientAuthenticated {
                        seat: binding.seat,
                        network_id: binding.network_id.get(),
                        entity: tentative_entity,
                    });
                    send_control(
                        handle,
                        stats,
                        conn_id,
                        ControlMessage::AuthAccepted {
                            network_id: binding.network_id.get(),
                            seat: binding.seat,
                            reconnect_token: binding.reconnect_token.into_inner(),
                            server_tick,
                        },
                        cfg.max_frame_bytes,
                    );
                }
                Err(err) => {
                    commands.entity(tentative_entity).despawn();
                    stats.auth_rejects = stats.auth_rejects.saturating_add(1);
                    events.write(ServerTransportEvent::FrameRejected {
                        reason: err.to_string(),
                    });
                    send_control_and_close(
                        handle,
                        stats,
                        conn_id,
                        ControlMessage::AuthRejected {
                            reason: err.to_string(),
                        },
                        cfg.max_frame_bytes,
                    );
                }
            }
        }
        RepliconEnvelope::Control(ControlMessage::Reconnect { reconnect_token }) => {
            if bound_seat.is_some() {
                stats.auth_rejects = stats.auth_rejects.saturating_add(1);
                send_control_and_close(
                    handle,
                    stats,
                    conn_id,
                    ControlMessage::AuthRejected {
                        reason: "already authenticated".to_owned(),
                    },
                    cfg.max_frame_bytes,
                );
                return;
            }
            let new_entity = commands
                .spawn(ConnectedClient {
                    max_size: cfg.replicon_mtu,
                })
                .id();
            match auth.reconnect_client(&reconnect_token, new_entity) {
                Ok(binding) => {
                    commands.entity(new_entity).insert(binding.network_id);
                    if let Some(conn) = handle.conns.get_mut(&conn_id) {
                        conn.bound_seat = Some(binding.seat);
                        conn.bound_entity = Some(new_entity);
                    }
                    let _old = handle.entity_to_conn.insert(new_entity, conn_id);
                    stats.reconnects = stats.reconnects.saturating_add(1);
                    stats.active_clients = auth.active_count() as u64;
                    events.write(ServerTransportEvent::ClientReconnected {
                        seat: binding.seat,
                        network_id: binding.network_id.get(),
                        entity: new_entity,
                    });
                    send_control(
                        handle,
                        stats,
                        conn_id,
                        ControlMessage::Reconnected {
                            network_id: binding.network_id.get(),
                            seat: binding.seat,
                            reconnect_token: binding.reconnect_token.into_inner(),
                            server_tick,
                        },
                        cfg.max_frame_bytes,
                    );
                }
                Err(err) => {
                    commands.entity(new_entity).despawn();
                    stats.auth_rejects = stats.auth_rejects.saturating_add(1);
                    events.write(ServerTransportEvent::FrameRejected {
                        reason: err.to_string(),
                    });
                    send_control_and_close(
                        handle,
                        stats,
                        conn_id,
                        ControlMessage::AuthRejected {
                            reason: err.to_string(),
                        },
                        cfg.max_frame_bytes,
                    );
                }
            }
        }
        RepliconEnvelope::Control(ControlMessage::Ping { nonce }) => {
            send_control(
                handle,
                stats,
                conn_id,
                ControlMessage::Pong { nonce },
                cfg.max_frame_bytes,
            );
        }
        RepliconEnvelope::Control(ControlMessage::Bye { reason }) => {
            if let Some(conn) = handle.conns.get_mut(&conn_id) {
                conn.closing = true;
                conn.close_reason = Some(reason);
            }
        }
        RepliconEnvelope::Control(other) => {
            stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
            events.write(ServerTransportEvent::FrameRejected {
                reason: format!("unexpected client control message: {other:?}"),
            });
            send_control_and_close(
                handle,
                stats,
                conn_id,
                ControlMessage::Bye {
                    reason: "unexpected control message".to_owned(),
                },
                cfg.max_frame_bytes,
            );
        }
        RepliconEnvelope::Data {
            replicon_channel,
            bytes,
        } => {
            let (Some(seat), Some(entity)) = (bound_seat, bound_entity) else {
                stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
                events.write(ServerTransportEvent::FrameRejected {
                    reason: "unauthenticated data frame rejected".to_owned(),
                });
                send_control_and_close(
                    handle,
                    stats,
                    conn_id,
                    ControlMessage::AuthRejected {
                        reason: "authentication required before sending data".to_owned(),
                    },
                    cfg.max_frame_bytes,
                );
                return;
            };
            if auth.verify_sender_seat(entity, claimed_seat).is_none() || claimed_seat != seat {
                let err = TransportError::SpoofedSeat {
                    expected: seat,
                    claimed: claimed_seat,
                };
                stats.spoofed_frames_rejected = stats.spoofed_frames_rejected.saturating_add(1);
                events.write(ServerTransportEvent::FrameRejected {
                    reason: err.to_string(),
                });
                send_control_and_close(
                    handle,
                    stats,
                    conn_id,
                    ControlMessage::Bye {
                        reason: err.to_string(),
                    },
                    cfg.max_frame_bytes,
                );
                return;
            }
            if let Err(err) = validate_replicon_channel(replicon_channel, max_client_channels) {
                stats.channel_oob_rejected = stats.channel_oob_rejected.saturating_add(1);
                events.write(ServerTransportEvent::FrameRejected {
                    reason: err.to_string(),
                });
                return;
            }
            server_messages.insert_received(entity, replicon_channel, bytes);
            stats.replicon_messages_received = stats.replicon_messages_received.saturating_add(1);
        }
    }
}

fn server_send_packets(
    mut commands: Commands,
    mut handle: ResMut<TcpServerHandle>,
    mut auth: ResMut<AuthTable>,
    mut stats: ResMut<TransportStats>,
    mut server_messages: ResMut<ServerMessages>,
    channels: Res<RepliconChannels>,
    mut events: MessageWriter<ServerTransportEvent>,
) {
    let Some(cfg) = handle.config.clone() else {
        return;
    };
    let max_server_channels = channels.server_channels().len();
    let outbound: Vec<(Entity, usize, bevy_replicon::bytes::Bytes)> =
        server_messages.drain_sent().collect();

    for (client_entity, channel_id, payload) in outbound {
        if let Err(err) = validate_replicon_channel(channel_id, max_server_channels) {
            stats.channel_oob_rejected = stats.channel_oob_rejected.saturating_add(1);
            events.write(ServerTransportEvent::FrameRejected {
                reason: err.to_string(),
            });
            continue;
        }
        let Some(&conn_id) = handle.entity_to_conn.get(&client_entity) else {
            continue;
        };
        let (seq, ack) = match handle.conns.get_mut(&conn_id) {
            Some(conn) => {
                let s = conn.next_seq;
                conn.next_seq = conn.next_seq.saturating_add(1);
                (s, conn.last_recv_seq)
            }
            None => continue,
        };
        match encode_data_frame(
            SERVER_SEAT_ID,
            seq,
            ack,
            channel_id,
            &payload,
            cfg.max_frame_bytes,
        ) {
            Ok(frame) => {
                stats.frames_sent = stats.frames_sent.saturating_add(1);
                stats.bytes_sent = stats.bytes_sent.saturating_add(frame.len() as u64);
                stats.replicon_messages_sent = stats.replicon_messages_sent.saturating_add(1);
                stats.record_frame_digest(
                    DIR_OUTBOUND,
                    SERVER_SEAT_ID,
                    ef_commander_tcp_net::CHANNEL_SYNC,
                    seq,
                    payload.len() + crate::framing::DATA_CHANNEL_PREFIX_LEN,
                );
                handle.enqueue_frame(conn_id, frame);
            }
            Err(err) => {
                record_reject_stats(&mut stats, &err);
                events.write(ServerTransportEvent::FrameRejected {
                    reason: err.to_string(),
                });
            }
        }
    }

    let conn_ids: Vec<u64> = handle.conns.keys().copied().collect();
    for conn_id in conn_ids {
        handle.flush_tcp_conn(conn_id);
    }

    let pending_disconnects: Vec<Entity> = handle.pending_disconnect_entities.drain().collect();
    for entity in pending_disconnects {
        if let Some(&conn_id) = handle.entity_to_conn.get(&entity)
            && let Some(conn) = handle.conns.get_mut(&conn_id)
        {
            conn.closing = true;
            conn.close_reason = Some("server requested disconnect".to_owned());
        }
    }

    reap_closed_conns(
        &mut commands,
        &mut handle,
        &mut auth,
        &mut stats,
        &mut events,
    );
}

fn send_control(
    handle: &mut TcpServerHandle,
    stats: &mut TransportStats,
    conn_id: u64,
    msg: ControlMessage,
    max_frame_bytes: usize,
) {
    let (seq, ack) = match handle.conns.get_mut(&conn_id) {
        Some(conn) => {
            let s = conn.next_seq;
            conn.next_seq = conn.next_seq.saturating_add(1);
            (s, conn.last_recv_seq)
        }
        None => return,
    };
    if let Ok(frame) = encode_control_frame(SERVER_SEAT_ID, seq, ack, &msg, max_frame_bytes) {
        stats.frames_sent = stats.frames_sent.saturating_add(1);
        stats.bytes_sent = stats.bytes_sent.saturating_add(frame.len() as u64);
        stats.record_frame_digest(
            DIR_OUTBOUND,
            SERVER_SEAT_ID,
            ef_commander_tcp_net::CHANNEL_CONTROL,
            seq,
            frame.len().saturating_sub(ef_commander_tcp_net::HEADER_LEN),
        );
        handle.enqueue_frame(conn_id, frame);
        handle.flush_tcp_conn(conn_id);
    }
}

fn send_control_and_close(
    handle: &mut TcpServerHandle,
    stats: &mut TransportStats,
    conn_id: u64,
    msg: ControlMessage,
    max_frame_bytes: usize,
) {
    let reason = match &msg {
        ControlMessage::AuthRejected { reason } | ControlMessage::Bye { reason } => reason.clone(),
        _ => "closed by server".to_owned(),
    };
    send_control(handle, stats, conn_id, msg, max_frame_bytes);
    if let Some(conn) = handle.conns.get_mut(&conn_id) {
        conn.closing = true;
        conn.close_reason = Some(reason);
    }
}

fn reap_closed_conns(
    commands: &mut Commands,
    handle: &mut TcpServerHandle,
    auth: &mut AuthTable,
    stats: &mut TransportStats,
    events: &mut MessageWriter<ServerTransportEvent>,
) {
    let mut to_remove = HashSet::new();
    for (&id, conn) in &handle.conns {
        if conn.closing {
            let _ins = to_remove.insert(id);
        }
    }
    for id in to_remove {
        let Some(conn) = handle.conns.remove(&id) else {
            continue;
        };
        match conn.transport {
            ConnTransport::Tcp {
                stream: _closed, ..
            } => {}
            ConnTransport::Ws { ws_id } => {
                let _removed = handle.ws_to_conn.remove(&ws_id);
                if let Some(ws) = handle.ws_transport.as_mut() {
                    let reason = conn.close_reason.as_deref().unwrap_or("closed");
                    let _closed = ws.close_conn(ws_id, reason);
                }
            }
        }
        if let Some(entity) = conn.bound_entity {
            let _removed = handle.entity_to_conn.remove(&entity);
            let disconnected = auth.disconnect_entity(entity);
            commands.entity(entity).despawn();
            stats.disconnects = stats.disconnects.saturating_add(1);
            stats.active_clients = auth.active_count() as u64;
            let seat = disconnected
                .map(|b| b.seat)
                .or(conn.bound_seat)
                .unwrap_or(SERVER_SEAT_ID);
            events.write(ServerTransportEvent::ClientDisconnected {
                seat,
                entity,
                reason: conn
                    .close_reason
                    .unwrap_or_else(|| "disconnected".to_owned()),
            });
        }
    }
}

fn record_reject_stats(stats: &mut TransportStats, err: &TransportError) {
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
        TransportError::Auth(_) => {
            stats.auth_rejects = stats.auth_rejects.saturating_add(1);
        }
        TransportError::Io(_)
        | TransportError::InvalidConfig(_)
        | TransportError::NotActive(_)
        | TransportError::WsConnectionUnavailable { .. } => {}
    }
}
