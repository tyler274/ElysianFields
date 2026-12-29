#![forbid(unsafe_code)]
//! Bevy `0.20.1` + `bevy_replicon 0.45.11` browser WebSocket cross-play transport adapter plugin.
//!
//! Attaches a size-bounded [`WebSocketFrameTransport`] adapter (backed by
//! [`LoopbackWsServerTransport`] by default for headless tests and local gateway bridges) onto
//! [`TcpServerHandle`] so browser WebSocket peers and native TCP desktop peers share the exact
//! same `bevy_replicon` server authority, `SeatVisibilityFilter`, and `EFNT` framing protocol.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use ef_commander_dedicated_server::{DedicatedServerRepliconConfig, DedicatedServerRepliconPlugin};
use ef_replicon_transport::{
    LoopbackWsClientEndpoint, LoopbackWsServerTransport, TcpServerHandle, TransportError,
    WebSocketFrameTransport, WsConnId, WsInboundFrame,
};

use crate::gateway::DEFAULT_MAX_WS_CLIENTS;
use crate::ws::MAX_WS_FRAME_BYTES;

/// Configuration for [`WsGatewayRepliconPlugin`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsGatewayRepliconConfig {
    /// Maximum allowed binary WebSocket frame size forwarded into `EFNT` decoding.
    pub max_ws_frame_bytes: usize,
    /// Maximum concurrent WebSocket peers tracked by the adapter.
    pub max_ws_clients: usize,
    /// Optional dedicated server configuration when `DedicatedServerRepliconPlugin` is auto-added.
    pub attach_dedicated_server: bool,
    /// Label recorded in metrics.
    pub gateway_label: String,
}

impl Default for WsGatewayRepliconConfig {
    fn default() -> Self {
        Self {
            max_ws_frame_bytes: MAX_WS_FRAME_BYTES,
            max_ws_clients: DEFAULT_MAX_WS_CLIENTS,
            attach_dedicated_server: true,
            gateway_label: "ef-ws-gateway-replicon".to_owned(),
        }
    }
}

#[derive(Debug, Default)]
struct AdapterCounters {
    open_peers: BTreeSet<WsConnId>,
    inbound_frames_relayed: u64,
    outbound_frames_relayed: u64,
    oversized_frames_rejected: u64,
    connection_limit_rejects: u64,
    total_connections: u64,
}

/// Hardened [`WebSocketFrameTransport`] wrapper enforcing frame-size and concurrency caps before
/// forwarding binary `EFNT` frames into `EfRepliconTcpServerPlugin`.
pub struct BoundedWsGatewayTransport<T: WebSocketFrameTransport> {
    inner: T,
    max_ws_frame_bytes: usize,
    max_ws_clients: usize,
    counters: Arc<Mutex<AdapterCounters>>,
}

impl<T: WebSocketFrameTransport> BoundedWsGatewayTransport<T> {
    fn new(
        inner: T,
        max_ws_frame_bytes: usize,
        max_ws_clients: usize,
        counters: Arc<Mutex<AdapterCounters>>,
    ) -> Self {
        Self {
            inner,
            max_ws_frame_bytes,
            max_ws_clients,
            counters,
        }
    }
}

impl<T: WebSocketFrameTransport> WebSocketFrameTransport for BoundedWsGatewayTransport<T> {
    fn poll_inbound(&mut self) -> Result<Vec<WsInboundFrame>, TransportError> {
        let raw = self.inner.poll_inbound()?;
        let mut accepted = Vec::with_capacity(raw.len());
        let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        for frame in raw {
            match frame {
                WsInboundFrame::Connected { conn_id } => {
                    if c.open_peers.len() >= self.max_ws_clients {
                        c.connection_limit_rejects = c.connection_limit_rejects.saturating_add(1);
                        let _closed = self.inner.close_conn(conn_id, "max_ws_clients reached");
                        continue;
                    }
                    let _inserted = c.open_peers.insert(conn_id);
                    c.total_connections = c.total_connections.saturating_add(1);
                    accepted.push(WsInboundFrame::Connected { conn_id });
                }
                WsInboundFrame::Binary { conn_id, payload } => {
                    if payload.len() > self.max_ws_frame_bytes {
                        c.oversized_frames_rejected = c.oversized_frames_rejected.saturating_add(1);
                        let _removed = c.open_peers.remove(&conn_id);
                        let _closed = self
                            .inner
                            .close_conn(conn_id, "ws frame exceeded max_ws_frame_bytes");
                        accepted.push(WsInboundFrame::Disconnected {
                            conn_id,
                            reason: "ws frame exceeded max_ws_frame_bytes".to_owned(),
                        });
                        continue;
                    }
                    c.inbound_frames_relayed = c.inbound_frames_relayed.saturating_add(1);
                    accepted.push(WsInboundFrame::Binary { conn_id, payload });
                }
                WsInboundFrame::Disconnected { conn_id, reason } => {
                    let _removed = c.open_peers.remove(&conn_id);
                    accepted.push(WsInboundFrame::Disconnected { conn_id, reason });
                }
            }
        }
        Ok(accepted)
    }

    fn send_frame(&mut self, conn_id: WsConnId, payload: Vec<u8>) -> Result<(), TransportError> {
        if payload.len() > self.max_ws_frame_bytes {
            let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
            c.oversized_frames_rejected = c.oversized_frames_rejected.saturating_add(1);
            return Err(TransportError::InvalidConfig(format!(
                "outbound ws frame size {} exceeds max_ws_frame_bytes {}",
                payload.len(),
                self.max_ws_frame_bytes
            )));
        }
        let res = self.inner.send_frame(conn_id, payload);
        if res.is_ok() {
            let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
            c.outbound_frames_relayed = c.outbound_frames_relayed.saturating_add(1);
        }
        res
    }

    fn close_conn(&mut self, conn_id: WsConnId, reason: &str) -> Result<(), TransportError> {
        let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        let _removed = c.open_peers.remove(&conn_id);
        drop(c);
        self.inner.close_conn(conn_id, reason)
    }

    fn is_open(&self, conn_id: WsConnId) -> bool {
        self.inner.is_open(conn_id)
    }
}

/// Resource exposing the loopback WebSocket endpoint factory and live adapter stats.
#[derive(Resource, Clone)]
pub struct WsGatewayRepliconAdapter {
    loopback: LoopbackWsServerTransport,
    counters: Arc<Mutex<AdapterCounters>>,
    /// Configured maximum binary frame size.
    pub max_ws_frame_bytes: usize,
    /// Configured maximum concurrent WebSocket peers.
    pub max_ws_clients: usize,
}

impl WsGatewayRepliconAdapter {
    /// Connects a browser-side loopback WebSocket endpoint speaking binary `EFNT` frames.
    #[must_use]
    pub fn connect_loopback_peer(&self) -> LoopbackWsClientEndpoint {
        self.loopback.connect_peer()
    }

    /// Returns a snapshot of live adapter counters.
    #[must_use]
    pub fn snapshot_metrics(&self) -> WsGatewayRepliconMetrics {
        let c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        WsGatewayRepliconMetrics {
            open_peer_count: c.open_peers.len(),
            total_connections: c.total_connections,
            inbound_frames_relayed: c.inbound_frames_relayed,
            outbound_frames_relayed: c.outbound_frames_relayed,
            oversized_frames_rejected: c.oversized_frames_rejected,
            connection_limit_rejects: c.connection_limit_rejects,
            sync_ticks: 0,
        }
    }
}

/// Live Bevy resource summarizing WebSocket cross-play relay metrics.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct WsGatewayRepliconMetrics {
    /// Currently open WebSocket peer count.
    pub open_peer_count: usize,
    /// Cumulative WebSocket connections accepted.
    pub total_connections: u64,
    /// Total inbound binary `EFNT` frames forwarded to the Bevy server.
    pub inbound_frames_relayed: u64,
    /// Total outbound binary `EFNT` frames forwarded to browser peers.
    pub outbound_frames_relayed: u64,
    /// Total frames rejected fail-closed for exceeding `max_ws_frame_bytes`.
    pub oversized_frames_rejected: u64,
    /// Total connections rejected fail-closed for exceeding `max_ws_clients`.
    pub connection_limit_rejects: u64,
    /// Monotonic Bevy update ticks elapsed.
    pub sync_ticks: u64,
}

/// Browser WebSocket `bevy_replicon` cross-play transport adapter plugin.
#[derive(Debug, Clone, Default)]
pub struct WsGatewayRepliconPlugin {
    /// Gateway adapter configuration.
    pub config: WsGatewayRepliconConfig,
}

impl WsGatewayRepliconPlugin {
    /// Creates a plugin with default limits attached to a headless dedicated server.
    #[must_use]
    pub fn new(config: WsGatewayRepliconConfig) -> Self {
        Self { config }
    }
}

impl Plugin for WsGatewayRepliconPlugin {
    fn build(&self, app: &mut App) {
        if self.config.attach_dedicated_server
            && !app.is_plugin_added::<DedicatedServerRepliconPlugin>()
        {
            app.add_plugins(DedicatedServerRepliconPlugin::new(
                DedicatedServerRepliconConfig::headless(),
            ));
        }

        let loopback = LoopbackWsServerTransport::new();
        let counters = Arc::new(Mutex::new(AdapterCounters::default()));
        let bounded = BoundedWsGatewayTransport::new(
            loopback.clone(),
            self.config.max_ws_frame_bytes.clamp(1, MAX_WS_FRAME_BYTES),
            self.config.max_ws_clients.max(1),
            Arc::clone(&counters),
        );

        if let Some(mut handle) = app.world_mut().get_resource_mut::<TcpServerHandle>() {
            handle.attach_ws_transport(Box::new(bounded));
        }

        app.insert_resource(WsGatewayRepliconAdapter {
            loopback,
            counters,
            max_ws_frame_bytes: self.config.max_ws_frame_bytes.clamp(1, MAX_WS_FRAME_BYTES),
            max_ws_clients: self.config.max_ws_clients.max(1),
        })
        .init_resource::<WsGatewayRepliconMetrics>()
        .add_systems(
            PreUpdate,
            sync_ws_gateway_metrics.after(ServerSystems::ReceivePackets),
        );
    }
}

/// Refreshes [`WsGatewayRepliconMetrics`] from the live WebSocket transport adapter counters.
pub fn sync_ws_gateway_metrics(
    adapter: Res<WsGatewayRepliconAdapter>,
    mut metrics: ResMut<WsGatewayRepliconMetrics>,
) {
    let snap = adapter.snapshot_metrics();
    metrics.open_peer_count = snap.open_peer_count;
    metrics.total_connections = snap.total_connections;
    metrics.inbound_frames_relayed = snap.inbound_frames_relayed;
    metrics.outbound_frames_relayed = snap.outbound_frames_relayed;
    metrics.oversized_frames_rejected = snap.oversized_frames_rejected;
    metrics.connection_limit_rejects = snap.connection_limit_rejects;
    metrics.sync_ticks = metrics.sync_ticks.saturating_add(1);
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` server app with
/// [`WsGatewayRepliconPlugin`] and [`DedicatedServerRepliconPlugin`] ready for cross-play peers.
pub fn build_ws_gateway_replicon_app(config: WsGatewayRepliconConfig) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        WsGatewayRepliconPlugin::new(config),
    ));
    app.finish();
    app
}
