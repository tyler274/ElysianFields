//! Hardened `std::net` HTTP/1.1 static WASM server and RFC 6455 WebSocket-to-`EFNT`-TCP
//! multiplayer gateway bridging browser and native desktop Commander players.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedServerMsg, encode_client_frame,
    encode_server_frame, try_pop_client_frame, try_pop_server_frame,
};
use ef_commander_tcp_net::{FRAME_MAGIC, SERVER_SEAT_ID};

use crate::error::GatewayError;
use crate::http::{
    HttpRequest, HttpResponse, MAX_HTTP_HEADER_BYTES, StaticResolveError, build_health_json,
    parse_http_request, resolve_static_file,
};
use crate::ws::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_GOING_AWAY, WS_CLOSE_NORMAL, WS_CLOSE_PROTOCOL_ERROR, WsOpcode,
    WsOriginPolicy, encode_close_payload, encode_ws_frame, try_pop_ws_frame,
    validate_ws_upgrade_with_policy,
};

/// Default maximum concurrent WebSocket client connections.
pub const DEFAULT_MAX_WS_CLIENTS: usize = 128;

/// Default socket read/write timeout for initial HTTP request parsing and upstream connect.
pub const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Default non-blocking poll sleep interval for listener and bridge loops.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(2);

const READ_CHUNK_BYTES: usize = 4096;
const MAX_OUTBOUND_BUF_MULTIPLIER: usize = 8;

/// Configuration for [`WsMultiplayerGateway`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsGatewayConfig {
    /// Local address to bind HTTP + WebSocket listener on (supports `127.0.0.1:0`).
    pub bind_addr: SocketAddr,
    /// Upstream `DedicatedCommanderServer` TCP address.
    pub upstream_tcp_addr: SocketAddr,
    /// Optional directory containing built WASM web client assets (`index.html`, `.js`, `.wasm`).
    pub web_root: Option<PathBuf>,
    /// Maximum allowed single WebSocket frame or reassembled message size (`<= 1 MiB`).
    pub max_ws_frame_bytes: usize,
    /// Maximum concurrent active WebSocket bridge clients.
    pub max_ws_clients: usize,
    /// Maximum allowed `EFNT` payload bytes on upstream TCP frames.
    pub max_efnt_payload_bytes: usize,
    /// Timeout for HTTP request arrival and upstream TCP connection.
    pub io_timeout: Duration,
    /// Sleep interval when non-blocking sockets have no ready I/O.
    pub poll_interval: Duration,
    /// Origin allowlist policy enforced on WebSocket upgrades (`/ws`).
    pub origin_policy: WsOriginPolicy,
}

impl WsGatewayConfig {
    /// Creates a config binding `bind_addr` and relaying `/ws` to `upstream_tcp_addr`.
    #[must_use]
    pub fn new(bind_addr: SocketAddr, upstream_tcp_addr: SocketAddr) -> Self {
        Self {
            bind_addr,
            upstream_tcp_addr,
            web_root: None,
            max_ws_frame_bytes: MAX_WS_FRAME_BYTES,
            max_ws_clients: DEFAULT_MAX_WS_CLIENTS,
            max_efnt_payload_bytes: DEFAULT_MAX_PAYLOAD_BYTES,
            io_timeout: DEFAULT_IO_TIMEOUT,
            poll_interval: DEFAULT_POLL_INTERVAL,
            origin_policy: WsOriginPolicy::default(),
        }
    }

    /// Configures an explicit allowlist of browser `Origin` values for `/ws` upgrades.
    #[must_use]
    pub fn with_allowed_origins<I, S>(mut self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.origin_policy.allowed_origins = WsOriginPolicy::from_origins(origins).allowed_origins;
        self
    }

    /// Controls whether `/ws` upgrades without an `Origin` header are allowed.
    #[must_use]
    pub const fn with_allow_missing_origin(mut self, allow: bool) -> Self {
        self.origin_policy.allow_missing_origin = allow;
        self
    }

    /// Replaces the WebSocket [`WsOriginPolicy`].
    #[must_use]
    pub fn with_origin_policy(mut self, policy: WsOriginPolicy) -> Self {
        self.origin_policy = policy;
        self
    }

    /// Sets the static web bundle directory served on HTTP paths.
    #[must_use]
    pub fn with_web_root(mut self, web_root: impl Into<PathBuf>) -> Self {
        self.web_root = Some(web_root.into());
        self
    }

    /// Sets the maximum WebSocket frame payload limit (validated `1..=1 MiB`).
    #[must_use]
    pub const fn with_max_ws_frame_bytes(mut self, max_bytes: usize) -> Self {
        self.max_ws_frame_bytes = max_bytes;
        self
    }

    /// Validates configuration invariants before binding sockets.
    pub fn validate(&self) -> Result<(), GatewayError> {
        if self.max_ws_frame_bytes == 0 || self.max_ws_frame_bytes > MAX_WS_FRAME_BYTES {
            return Err(GatewayError::InvalidConfig(format!(
                "max_ws_frame_bytes must be in 1..={MAX_WS_FRAME_BYTES}, got {}",
                self.max_ws_frame_bytes
            )));
        }
        if self.max_ws_clients == 0 {
            return Err(GatewayError::InvalidConfig(
                "max_ws_clients must be greater than zero".to_string(),
            ));
        }
        if self.max_efnt_payload_bytes == 0 {
            return Err(GatewayError::InvalidConfig(
                "max_efnt_payload_bytes must be greater than zero".to_string(),
            ));
        }
        self.origin_policy
            .validate()
            .map_err(GatewayError::InvalidConfig)?;
        Ok(())
    }
}

struct GatewayShared {
    config: WsGatewayConfig,
    shutdown: AtomicBool,
    running: AtomicBool,
    active_ws_clients: AtomicUsize,
    total_ws_connections: AtomicU64,
}

struct ActiveClientGuard {
    shared: Arc<GatewayShared>,
}

impl ActiveClientGuard {
    fn try_acquire(shared: Arc<GatewayShared>) -> Option<Self> {
        let mut current = shared.active_ws_clients.load(Ordering::Acquire);
        loop {
            if current >= shared.config.max_ws_clients {
                return None;
            }
            match shared.active_ws_clients.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    let _ = shared.total_ws_connections.fetch_add(1, Ordering::Relaxed);
                    return Some(Self { shared });
                }
                Err(observed) => current = observed,
            }
        }
    }
}

impl Drop for ActiveClientGuard {
    fn drop(&mut self) {
        let _ = self.shared.active_ws_clients.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Pure-Rust HTTP/1.1 static WASM server + RFC 6455 WebSocket-to-TCP multiplayer relay.
pub struct WsMultiplayerGateway {
    local_addr: SocketAddr,
    shared: Arc<GatewayShared>,
    accept_thread: Option<JoinHandle<()>>,
}

impl WsMultiplayerGateway {
    /// Binds and starts the gateway listener thread using `config`.
    pub fn bind(config: WsGatewayConfig) -> Result<Self, GatewayError> {
        config.validate()?;

        let listener = TcpListener::bind(config.bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;

        let shared = Arc::new(GatewayShared {
            config,
            shutdown: AtomicBool::new(false),
            running: AtomicBool::new(true),
            active_ws_clients: AtomicUsize::new(0),
            total_ws_connections: AtomicU64::new(0),
        });
        let worker_shared = Arc::clone(&shared);

        let accept_thread = thread::Builder::new()
            .name("ef-ws-gw-accept".to_string())
            .spawn(move || accept_loop(listener, worker_shared))?;

        Ok(Self {
            local_addr,
            shared,
            accept_thread: Some(accept_thread),
        })
    }

    /// Returns the actual bound HTTP/WebSocket address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the upstream `DedicatedCommanderServer` TCP address.
    #[must_use]
    pub fn upstream_tcp_addr(&self) -> SocketAddr {
        self.shared.config.upstream_tcp_addr
    }

    /// Returns `true` while the accept thread is active.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    /// Returns the number of currently active WebSocket bridge clients.
    #[must_use]
    pub fn active_ws_clients(&self) -> usize {
        self.shared.active_ws_clients.load(Ordering::Acquire)
    }

    /// Returns the cumulative count of upgraded WebSocket sessions.
    #[must_use]
    pub fn total_ws_connections(&self) -> u64 {
        self.shared.total_ws_connections.load(Ordering::Acquire)
    }

    /// Signals all active connections and the accept loop to terminate gracefully.
    pub fn shutdown(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        self.shared.running.store(false, Ordering::Release);
    }
}

impl Drop for WsMultiplayerGateway {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<GatewayShared>) {
    let poll = shared.config.poll_interval;
    while !shared.shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let conn_shared = Arc::clone(&shared);
                let _ = thread::Builder::new()
                    .name("ef-ws-gw-conn".to_string())
                    .spawn(move || handle_connection(stream, conn_shared));
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                thread::sleep(poll);
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_err) => break,
        }
    }
    shared.running.store(false, Ordering::Release);
}

fn handle_connection(mut stream: TcpStream, shared: Arc<GatewayShared>) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(shared.config.io_timeout));
    let _ = stream.set_write_timeout(Some(shared.config.io_timeout));

    let mut read_buf = Vec::with_capacity(1024);
    let mut temp = [0u8; READ_CHUNK_BYTES];
    let deadline = Instant::now() + shared.config.io_timeout;

    let (req, leftover) = loop {
        if shared.shutdown.load(Ordering::Acquire) || Instant::now() >= deadline {
            return;
        }
        match stream.read(&mut temp) {
            Ok(0) => return,
            Ok(n) => {
                read_buf.extend_from_slice(&temp[..n]);
                match parse_http_request(&mut read_buf, MAX_HTTP_HEADER_BYTES) {
                    Ok(Some(parsed)) => break parsed,
                    Ok(None) => continue,
                    Err(msg) => {
                        let resp = HttpResponse::with_security_headers(
                            400,
                            "Bad Request",
                            "text/plain; charset=utf-8",
                            msg.as_bytes().to_vec(),
                        );
                        let _ = stream.write_all(&resp.to_bytes(false));
                        let _ = stream.flush();
                        return;
                    }
                }
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_err) => return,
        }
    };

    let path = req.path_without_query();
    if path == "/ws" {
        handle_ws_upgrade(stream, &req, leftover, shared);
        return;
    }

    let head_only = req.method == "HEAD";
    let response = route_http_request(&req, &shared);
    let _ = stream.write_all(&response.to_bytes(head_only));
    let _ = stream.flush();
}

fn route_http_request(req: &HttpRequest, shared: &GatewayShared) -> HttpResponse {
    if req.method != "GET" && req.method != "HEAD" {
        return HttpResponse::with_security_headers(
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"method not allowed".to_vec(),
        );
    }

    let path = req.path_without_query();
    if path == "/healthz" {
        let json = build_health_json(
            shared.config.upstream_tcp_addr,
            shared.active_ws_clients.load(Ordering::Acquire),
        );
        let mut resp = HttpResponse::with_security_headers(
            200,
            "OK",
            "application/json; charset=utf-8",
            json.into_bytes(),
        );
        resp.headers
            .push(("Cache-Control".to_string(), "no-store".to_string()));
        return resp;
    }

    if path == "/readyz" {
        let json = crate::http::build_ready_json(
            shared.config.upstream_tcp_addr,
            shared.active_ws_clients.load(Ordering::Acquire),
        );
        let mut resp = HttpResponse::with_security_headers(
            200,
            "OK",
            "application/json; charset=utf-8",
            json.into_bytes(),
        );
        resp.headers
            .push(("Cache-Control".to_string(), "no-store".to_string()));
        return resp;
    }

    if path == "/api/downloads/manifest.json" {
        let base_override = std::env::var("EF_DOWNLOADS_BASE_URL").ok();
        let json = crate::http::build_downloads_manifest_json(base_override.as_deref());
        let mut resp = HttpResponse::with_security_headers(
            200,
            "OK",
            "application/json; charset=utf-8",
            json.into_bytes(),
        );
        resp.headers
            .push(("Cache-Control".to_string(), "no-store".to_string()));
        return resp;
    }

    if path == "/downloads" || path == "/downloads/" {
        let base_override = std::env::var("EF_DOWNLOADS_BASE_URL").ok();
        let wants_json = req
            .header("accept")
            .is_some_and(|a| a.to_ascii_lowercase().contains("application/json"));
        let (ctype, body) = if wants_json {
            (
                "application/json; charset=utf-8",
                crate::http::build_downloads_manifest_json(base_override.as_deref()).into_bytes(),
            )
        } else {
            (
                "text/html; charset=utf-8",
                crate::http::build_downloads_html(base_override.as_deref()).into_bytes(),
            )
        };
        let mut resp = HttpResponse::with_security_headers(200, "OK", ctype, body);
        resp.headers
            .push(("Cache-Control".to_string(), "no-store".to_string()));
        return resp;
    }

    let Some(web_root) = shared.config.web_root.as_deref() else {
        return HttpResponse::with_security_headers(
            404,
            "Not Found",
            "text/plain; charset=utf-8",
            b"static web root not configured".to_vec(),
        );
    };

    match resolve_static_file(web_root, path) {
        Ok(file) => match fs::read(&file.path) {
            Ok(bytes) => HttpResponse::with_security_headers(200, "OK", file.content_type, bytes),
            Err(_err) => HttpResponse::with_security_headers(
                500,
                "Internal Server Error",
                "text/plain; charset=utf-8",
                b"failed to read static asset".to_vec(),
            ),
        },
        Err(StaticResolveError::Forbidden) => HttpResponse::with_security_headers(
            403,
            "Forbidden",
            "text/plain; charset=utf-8",
            b"forbidden path".to_vec(),
        ),
        Err(StaticResolveError::NotFound) => HttpResponse::with_security_headers(
            404,
            "Not Found",
            "text/plain; charset=utf-8",
            b"not found".to_vec(),
        ),
    }
}

fn handle_ws_upgrade(
    mut ws_stream: TcpStream,
    req: &HttpRequest,
    leftover: Vec<u8>,
    shared: Arc<GatewayShared>,
) {
    let accept_key = match validate_ws_upgrade_with_policy(req, &shared.config.origin_policy) {
        Ok(key) => key,
        Err(err) => {
            let (code, reason) = err.http_status();
            let resp = HttpResponse::with_security_headers(
                code,
                reason,
                "text/plain; charset=utf-8",
                err.to_string().into_bytes(),
            );
            let _ = ws_stream.write_all(&resp.to_bytes(false));
            let _ = ws_stream.flush();
            return;
        }
    };

    let Some(_guard) = ActiveClientGuard::try_acquire(Arc::clone(&shared)) else {
        let resp = HttpResponse::with_security_headers(
            503,
            "Service Unavailable",
            "text/plain; charset=utf-8",
            b"max websocket clients reached".to_vec(),
        );
        let _ = ws_stream.write_all(&resp.to_bytes(false));
        let _ = ws_stream.flush();
        return;
    };

    let upstream = match TcpStream::connect_timeout(
        &shared.config.upstream_tcp_addr,
        shared.config.io_timeout,
    ) {
        Ok(sock) => sock,
        Err(err) => {
            let resp = HttpResponse::with_security_headers(
                502,
                "Bad Gateway",
                "text/plain; charset=utf-8",
                format!("upstream tcp unavailable: {err}").into_bytes(),
            );
            let _ = ws_stream.write_all(&resp.to_bytes(false));
            let _ = ws_stream.flush();
            return;
        }
    };

    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept_key}\r\n\
         X-Content-Type-Options: nosniff\r\n\
         \r\n"
    );
    if ws_stream.write_all(handshake.as_bytes()).is_err() || ws_stream.flush().is_err() {
        return;
    }

    if ws_stream.set_nonblocking(true).is_err() || upstream.set_nonblocking(true).is_err() {
        return;
    }
    let _ = upstream.set_nodelay(true);

    run_bridge(ws_stream, upstream, leftover, shared);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClientWireMode {
    JsonText,
    BinaryJson,
    BinaryEfnt,
}

struct BridgeState {
    ws_stream: TcpStream,
    tcp_stream: TcpStream,
    ws_read_buf: Vec<u8>,
    ws_write_buf: Vec<u8>,
    tcp_read_buf: Vec<u8>,
    tcp_write_buf: Vec<u8>,
    frag_opcode: Option<WsOpcode>,
    frag_buf: Vec<u8>,
    client_seq: u64,
    last_server_seq: u64,
    bound_seat: u8,
    wire_mode: ClientWireMode,
    max_ws_frame_bytes: usize,
    max_efnt_payload_bytes: usize,
    closed: bool,
}

impl BridgeState {
    fn queue_ws_frame(&mut self, opcode: WsOpcode, payload: &[u8]) {
        let cap = self
            .max_ws_frame_bytes
            .saturating_mul(MAX_OUTBOUND_BUF_MULTIPLIER);
        let encoded = encode_ws_frame(opcode, payload, None);
        if self.ws_write_buf.len().saturating_add(encoded.len()) > cap {
            self.closed = true;
            return;
        }
        self.ws_write_buf.extend_from_slice(&encoded);
    }

    fn queue_server_msg(&mut self, seq: u64, ack: u64, msg: &DedicatedServerMsg) {
        match self.wire_mode {
            ClientWireMode::JsonText => {
                if let Ok(json) = serde_json::to_vec(msg) {
                    self.queue_ws_frame(WsOpcode::Text, &json);
                }
            }
            ClientWireMode::BinaryJson => {
                if let Ok(json) = serde_json::to_vec(msg) {
                    self.queue_ws_frame(WsOpcode::Binary, &json);
                }
            }
            ClientWireMode::BinaryEfnt => {
                if let Ok(frame) = encode_server_frame(seq, ack, msg, self.max_efnt_payload_bytes) {
                    self.queue_ws_frame(WsOpcode::Binary, &frame);
                }
            }
        }
    }

    fn queue_client_msg(&mut self, msg: &DedicatedClientMsg) {
        let header_seat = match msg {
            DedicatedClientMsg::ReconnectRoom { seat, .. } => *seat,
            DedicatedClientMsg::CreateRoom(_)
            | DedicatedClientMsg::JoinRoom { .. }
            | DedicatedClientMsg::SpectateRoom { .. }
            | DedicatedClientMsg::ListRooms => SERVER_SEAT_ID,
            _ => self.bound_seat,
        };
        match encode_client_frame(
            header_seat,
            self.client_seq,
            self.last_server_seq,
            msg,
            self.max_efnt_payload_bytes,
        ) {
            Ok(bytes) => {
                let cap = self
                    .max_efnt_payload_bytes
                    .saturating_mul(MAX_OUTBOUND_BUF_MULTIPLIER);
                if self.tcp_write_buf.len().saturating_add(bytes.len()) > cap {
                    self.closed = true;
                    return;
                }
                self.client_seq = self.client_seq.saturating_add(1);
                self.tcp_write_buf.extend_from_slice(&bytes);
            }
            Err(err) => {
                let err_msg = DedicatedServerMsg::Error {
                    message: format!("failed to encode upstream frame: {err}"),
                };
                self.queue_server_msg(self.last_server_seq, self.client_seq, &err_msg);
            }
        }
    }

    fn send_close_and_flush(&mut self, code: u16, reason: &str) {
        let payload = encode_close_payload(code, reason);
        let encoded = encode_ws_frame(WsOpcode::Close, &payload, None);
        self.ws_write_buf.extend_from_slice(&encoded);
        let _ = flush_socket(&mut self.ws_stream, &mut self.ws_write_buf);
        self.closed = true;
    }

    fn handle_ws_message(&mut self, opcode: WsOpcode, payload: Vec<u8>) {
        match opcode {
            WsOpcode::Text => {
                self.wire_mode = ClientWireMode::JsonText;
                let Ok(text) = std::str::from_utf8(&payload) else {
                    self.send_close_and_flush(WS_CLOSE_PROTOCOL_ERROR, "invalid utf-8");
                    return;
                };
                match serde_json::from_str::<DedicatedClientMsg>(text) {
                    Ok(msg) => self.queue_client_msg(&msg),
                    Err(err) => {
                        let err_msg = DedicatedServerMsg::Error {
                            message: format!("invalid client command json: {err}"),
                        };
                        self.queue_server_msg(self.last_server_seq, self.client_seq, &err_msg);
                    }
                }
            }
            WsOpcode::Binary => {
                if payload.len() >= 4 && payload[..4] == FRAME_MAGIC {
                    self.wire_mode = ClientWireMode::BinaryEfnt;
                    let mut buf = payload;
                    match try_pop_client_frame(&mut buf, self.max_efnt_payload_bytes) {
                        Ok(Some(frame)) if buf.is_empty() => {
                            self.queue_client_msg(&frame.message);
                        }
                        Ok(_) => {
                            let err_msg = DedicatedServerMsg::Error {
                                message: "binary EFNT websocket frame must contain exactly one complete frame".to_string(),
                            };
                            self.queue_server_msg(self.last_server_seq, self.client_seq, &err_msg);
                        }
                        Err(err) => {
                            let err_msg = DedicatedServerMsg::Error {
                                message: format!("invalid binary EFNT frame: {err}"),
                            };
                            self.queue_server_msg(self.last_server_seq, self.client_seq, &err_msg);
                        }
                    }
                } else {
                    self.wire_mode = ClientWireMode::BinaryJson;
                    match serde_json::from_slice::<DedicatedClientMsg>(&payload) {
                        Ok(msg) => self.queue_client_msg(&msg),
                        Err(err) => {
                            let err_msg = DedicatedServerMsg::Error {
                                message: format!("invalid binary json message: {err}"),
                            };
                            self.queue_server_msg(self.last_server_seq, self.client_seq, &err_msg);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn update_bound_seat(&mut self, msg: &DedicatedServerMsg) {
        match msg {
            DedicatedServerMsg::RoomCreated { seat, .. }
            | DedicatedServerMsg::JoinedRoom { seat, .. }
            | DedicatedServerMsg::ReconnectedRoom { seat, .. }
            | DedicatedServerMsg::SeatChanged { seat, .. } => {
                self.bound_seat = *seat;
            }
            DedicatedServerMsg::LeftRoom { .. } | DedicatedServerMsg::Kicked { .. } => {
                self.bound_seat = SERVER_SEAT_ID;
            }
            _ => {}
        }
    }
}

fn run_bridge(
    ws_stream: TcpStream,
    tcp_stream: TcpStream,
    leftover: Vec<u8>,
    shared: Arc<GatewayShared>,
) {
    let mut state = BridgeState {
        ws_stream,
        tcp_stream,
        ws_read_buf: leftover,
        ws_write_buf: Vec::new(),
        tcp_read_buf: Vec::new(),
        tcp_write_buf: Vec::new(),
        frag_opcode: None,
        frag_buf: Vec::new(),
        client_seq: 1,
        last_server_seq: 0,
        bound_seat: SERVER_SEAT_ID,
        wire_mode: ClientWireMode::JsonText,
        max_ws_frame_bytes: shared.config.max_ws_frame_bytes,
        max_efnt_payload_bytes: shared.config.max_efnt_payload_bytes,
        closed: false,
    };

    let poll = shared.config.poll_interval;
    let ws_buf_cap = state
        .max_ws_frame_bytes
        .saturating_mul(2)
        .saturating_add(64);
    let tcp_buf_cap = state
        .max_efnt_payload_bytes
        .saturating_mul(4)
        .saturating_add(256);

    while !state.closed {
        if shared.shutdown.load(Ordering::Acquire) {
            state.send_close_and_flush(WS_CLOSE_GOING_AWAY, "gateway shutting down");
            break;
        }

        let mut did_work = false;

        // 1. Read incoming bytes from WebSocket client.
        match read_nonblocking(&mut state.ws_stream, &mut state.ws_read_buf, ws_buf_cap) {
            ReadOutcome::Read(n) => did_work |= n > 0,
            ReadOutcome::Eof | ReadOutcome::Error => {
                state.closed = true;
                break;
            }
            ReadOutcome::Overflow => {
                state.send_close_and_flush(WS_CLOSE_PROTOCOL_ERROR, "read buffer exceeded");
                break;
            }
        }

        // 2. Decode and process RFC 6455 frames.
        while !state.closed {
            match try_pop_ws_frame(&mut state.ws_read_buf, true, state.max_ws_frame_bytes) {
                Ok(Some(frame)) => {
                    did_work = true;
                    match frame.opcode {
                        WsOpcode::Ping => {
                            state.queue_ws_frame(WsOpcode::Pong, &frame.payload);
                        }
                        WsOpcode::Pong => {}
                        WsOpcode::Close => {
                            let code = if frame.payload.len() >= 2 {
                                let raw = u16::from_be_bytes([frame.payload[0], frame.payload[1]]);
                                if matches!(raw, 1000..=1003 | 1007..=1014 | 3000..=4999) {
                                    raw
                                } else {
                                    WS_CLOSE_PROTOCOL_ERROR
                                }
                            } else {
                                WS_CLOSE_NORMAL
                            };
                            state.send_close_and_flush(code, "");
                        }
                        WsOpcode::Text | WsOpcode::Binary => {
                            if state.frag_opcode.is_some() {
                                state.send_close_and_flush(
                                    WS_CLOSE_PROTOCOL_ERROR,
                                    "interleaved data frame",
                                );
                            } else if frame.fin {
                                state.handle_ws_message(frame.opcode, frame.payload);
                            } else {
                                state.frag_opcode = Some(frame.opcode);
                                state.frag_buf = frame.payload;
                            }
                        }
                        WsOpcode::Continuation => {
                            let Some(opcode) = state.frag_opcode else {
                                state.send_close_and_flush(
                                    WS_CLOSE_PROTOCOL_ERROR,
                                    "unexpected continuation frame",
                                );
                                continue;
                            };
                            if state.frag_buf.len().saturating_add(frame.payload.len())
                                > state.max_ws_frame_bytes
                            {
                                state.send_close_and_flush(
                                    crate::ws::WS_CLOSE_MESSAGE_TOO_BIG,
                                    "fragmented message too large",
                                );
                                continue;
                            }
                            state.frag_buf.extend_from_slice(&frame.payload);
                            if frame.fin {
                                state.frag_opcode = None;
                                let complete = std::mem::take(&mut state.frag_buf);
                                state.handle_ws_message(opcode, complete);
                            }
                        }
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    state.send_close_and_flush(err.close_code(), &err.to_string());
                    break;
                }
            }
        }

        if state.closed {
            break;
        }

        // 3. Flush queued frames upstream to DedicatedCommanderServer TCP socket.
        match flush_socket(&mut state.tcp_stream, &mut state.tcp_write_buf) {
            Ok(wrote) => did_work |= wrote,
            Err(_err) => {
                state.send_close_and_flush(WS_CLOSE_GOING_AWAY, "upstream write failed");
                break;
            }
        }

        // 4. Read incoming EFNT bytes from upstream TCP server.
        match read_nonblocking(&mut state.tcp_stream, &mut state.tcp_read_buf, tcp_buf_cap) {
            ReadOutcome::Read(n) => did_work |= n > 0,
            ReadOutcome::Eof => {
                state.send_close_and_flush(WS_CLOSE_GOING_AWAY, "upstream closed");
                break;
            }
            ReadOutcome::Error | ReadOutcome::Overflow => {
                state.send_close_and_flush(WS_CLOSE_GOING_AWAY, "upstream read error");
                break;
            }
        }

        // 5. Decode EFNT frames and relay to WebSocket client.
        while !state.closed {
            match try_pop_server_frame(&mut state.tcp_read_buf, state.max_efnt_payload_bytes) {
                Ok(Some(frame)) => {
                    did_work = true;
                    state.last_server_seq = frame.header.seq;
                    state.update_bound_seat(&frame.message);
                    let shutting_down =
                        matches!(frame.message, DedicatedServerMsg::ServerShuttingDown);
                    state.queue_server_msg(frame.header.seq, frame.header.ack, &frame.message);
                    if shutting_down {
                        state
                            .send_close_and_flush(WS_CLOSE_GOING_AWAY, "game server shutting down");
                    }
                }
                Ok(None) => break,
                Err(_err) => {
                    state.send_close_and_flush(WS_CLOSE_GOING_AWAY, "invalid upstream efnt frame");
                    break;
                }
            }
        }

        // 6. Flush outbound WebSocket frames back to browser client.
        match flush_socket(&mut state.ws_stream, &mut state.ws_write_buf) {
            Ok(wrote) => did_work |= wrote,
            Err(_err) => {
                state.closed = true;
                break;
            }
        }

        if !did_work && !state.closed {
            thread::sleep(poll);
        }
    }
}

enum ReadOutcome {
    Read(usize),
    Eof,
    Overflow,
    Error,
}

fn read_nonblocking(stream: &mut TcpStream, dest: &mut Vec<u8>, cap: usize) -> ReadOutcome {
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let mut total = 0usize;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                return if total > 0 {
                    ReadOutcome::Read(total)
                } else {
                    ReadOutcome::Eof
                };
            }
            Ok(n) => {
                if dest.len().saturating_add(n) > cap {
                    return ReadOutcome::Overflow;
                }
                dest.extend_from_slice(&chunk[..n]);
                total += n;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => return ReadOutcome::Read(total),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_err) => return ReadOutcome::Error,
        }
    }
}

fn flush_socket(stream: &mut TcpStream, write_buf: &mut Vec<u8>) -> Result<bool, std::io::Error> {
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
