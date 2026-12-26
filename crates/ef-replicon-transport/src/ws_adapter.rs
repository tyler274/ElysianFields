//! WebSocket frame transport trait and loopback adapter for browser cross-play
//! via `ef-ws-multiplayer-gateway`.

use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

use crate::error::TransportError;

/// Opaque identifier for a WebSocket peer connection managed by a [`WebSocketFrameTransport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WsConnId(pub u64);

/// Inbound event delivered from a WebSocket gateway adapter into the Bevy server transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsInboundFrame {
    /// A new WebSocket peer completed upgrade handshake.
    Connected {
        /// Assigned adapter connection identifier.
        conn_id: WsConnId,
    },
    /// A binary frame carrying one `EFNT` envelope payload.
    Binary {
        /// Source adapter connection identifier.
        conn_id: WsConnId,
        /// Raw `EFNT`-encoded binary bytes.
        payload: Vec<u8>,
    },
    /// A WebSocket peer disconnected or errored.
    Disconnected {
        /// Closed adapter connection identifier.
        conn_id: WsConnId,
        /// Human-readable close reason.
        reason: String,
    },
}

/// Server-side adapter trait bridging binary WebSocket frames (such as `ef-ws-multiplayer-gateway`)
/// into `EfRepliconTcpServerPlugin` using the identical `EFNT` envelope protocol as TCP peers.
pub trait WebSocketFrameTransport: Send + Sync + 'static {
    /// Non-blockingly drains all pending inbound WebSocket lifecycle and binary frame events.
    fn poll_inbound(&mut self) -> Result<Vec<WsInboundFrame>, TransportError>;

    /// Queues one binary `EFNT` envelope frame for delivery to `conn_id`.
    fn send_frame(&mut self, conn_id: WsConnId, payload: Vec<u8>) -> Result<(), TransportError>;

    /// Initiates closure of `conn_id` with a human-readable close reason.
    fn close_conn(&mut self, conn_id: WsConnId, reason: &str) -> Result<(), TransportError>;

    /// Returns `true` if `conn_id` is currently open.
    fn is_open(&self, conn_id: WsConnId) -> bool;
}

#[derive(Default)]
struct SharedWsQueues {
    next_conn_id: u64,
    open_conns: BTreeSet<WsConnId>,
    to_server: VecDeque<WsInboundFrame>,
    to_clients: VecDeque<(WsConnId, Vec<u8>)>,
    closed_reasons: VecDeque<(WsConnId, String)>,
}

/// In-memory loopback [`WebSocketFrameTransport`] endpoint used for tests and local gateway bridges.
#[derive(Clone, Default)]
pub struct LoopbackWsServerTransport {
    shared: Arc<Mutex<SharedWsQueues>>,
}

/// Client-side handle paired with [`LoopbackWsServerTransport`].
#[derive(Clone)]
pub struct LoopbackWsClientEndpoint {
    conn_id: WsConnId,
    shared: Arc<Mutex<SharedWsQueues>>,
}

impl LoopbackWsServerTransport {
    /// Creates a new empty loopback WebSocket transport.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Connects a simulated WebSocket client peer and enqueues [`WsInboundFrame::Connected`].
    #[must_use]
    pub fn connect_peer(&self) -> LoopbackWsClientEndpoint {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.next_conn_id = guard.next_conn_id.saturating_add(1);
        let conn_id = WsConnId(guard.next_conn_id);
        let _inserted = guard.open_conns.insert(conn_id);
        guard
            .to_server
            .push_back(WsInboundFrame::Connected { conn_id });
        LoopbackWsClientEndpoint {
            conn_id,
            shared: Arc::clone(&self.shared),
        }
    }
}

impl WebSocketFrameTransport for LoopbackWsServerTransport {
    fn poll_inbound(&mut self) -> Result<Vec<WsInboundFrame>, TransportError> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard.to_server.drain(..).collect())
    }

    fn send_frame(&mut self, conn_id: WsConnId, payload: Vec<u8>) -> Result<(), TransportError> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.open_conns.contains(&conn_id) {
            return Err(TransportError::WsConnectionUnavailable { conn_id: conn_id.0 });
        }
        guard.to_clients.push_back((conn_id, payload));
        Ok(())
    }

    fn close_conn(&mut self, conn_id: WsConnId, reason: &str) -> Result<(), TransportError> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let _removed = guard.open_conns.remove(&conn_id);
        guard.closed_reasons.push_back((conn_id, reason.to_owned()));
        Ok(())
    }

    fn is_open(&self, conn_id: WsConnId) -> bool {
        let guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.open_conns.contains(&conn_id)
    }
}

impl LoopbackWsClientEndpoint {
    /// Returns this peer's adapter connection identifier.
    #[must_use]
    pub const fn conn_id(&self) -> WsConnId {
        self.conn_id
    }

    /// Sends one binary `EFNT` envelope frame from the simulated browser client to the server.
    pub fn send_binary(&self, payload: Vec<u8>) -> Result<(), TransportError> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.open_conns.contains(&self.conn_id) {
            return Err(TransportError::WsConnectionUnavailable {
                conn_id: self.conn_id.0,
            });
        }
        guard.to_server.push_back(WsInboundFrame::Binary {
            conn_id: self.conn_id,
            payload,
        });
        Ok(())
    }

    /// Drains binary `EFNT` frames delivered from the server to this WebSocket peer.
    #[must_use]
    pub fn drain_inbound(&self) -> Vec<Vec<u8>> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        let mut remaining = VecDeque::with_capacity(guard.to_clients.len());
        while let Some((target, payload)) = guard.to_clients.pop_front() {
            if target == self.conn_id {
                mine.push(payload);
            } else {
                remaining.push_back((target, payload));
            }
        }
        guard.to_clients = remaining;
        mine
    }

    /// Drains any server-initiated close reasons targeting this peer.
    #[must_use]
    pub fn drain_close_reasons(&self) -> Vec<String> {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        let mut remaining = VecDeque::with_capacity(guard.closed_reasons.len());
        while let Some((target, reason)) = guard.closed_reasons.pop_front() {
            if target == self.conn_id {
                mine.push(reason);
            } else {
                remaining.push_back((target, reason));
            }
        }
        guard.closed_reasons = remaining;
        mine
    }

    /// Disconnects this simulated WebSocket peer and enqueues [`WsInboundFrame::Disconnected`].
    pub fn disconnect(&self, reason: &str) {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let _removed = guard.open_conns.remove(&self.conn_id);
        guard.to_server.push_back(WsInboundFrame::Disconnected {
            conn_id: self.conn_id,
            reason: reason.to_owned(),
        });
    }
}
