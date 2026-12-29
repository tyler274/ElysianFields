//! Real loopback HTTP/1.1, RFC 6455 WebSocket, and cross-platform Commander room
//! integration tests for `ef-ws-multiplayer-gateway`.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedCommanderServer,
    DedicatedServerClient, DedicatedServerMsg, encode_client_frame, try_pop_server_frame,
};
use ef_commander_live_session::{ClientCommand, DeckId};
use ef_commander_tcp_net::SERVER_SEAT_ID;
use ef_format_ruleset_engine::FormatId;
use ef_ws_multiplayer_gateway::{
    COEP_HEADER, COOP_HEADER, GATEWAY_CSP_HEADER, MAX_WS_FRAME_BYTES, NOSNIFF_HEADER,
    WS_CLOSE_MESSAGE_TOO_BIG, WS_CLOSE_NORMAL, WS_CLOSE_PROTOCOL_ERROR, WsFrame, WsGatewayConfig,
    WsMultiplayerGateway, WsOpcode, base64_encode, compute_websocket_accept, encode_close_payload,
    encode_ws_frame, sha1_digest, showcase_ws_multiplayer_gateway, try_pop_ws_frame,
    write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(5);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const RFC_SAMPLE_ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";
const CLIENT_MASK: [u8; 4] = [0x37, 0xFA, 0x21, 0x3D];

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    root: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("ef_wsgw_test_{label}_{pid}_{id}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        Self { root }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let full = self.root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&full, bytes).expect("write test fixture");
        full
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn unused_local_port() -> SocketAddr {
    let listener = TcpListener::bind(localhost_ephemeral()).expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    drop(listener);
    addr
}

struct RawHttpResponse {
    status_line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawHttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn body_utf8(&self) -> &str {
        std::str::from_utf8(&self.body).expect("utf-8 response body")
    }
}

fn send_raw_http(addr: SocketAddr, request: &str) -> RawHttpResponse {
    let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect http");
    stream
        .set_read_timeout(Some(TEST_TIMEOUT))
        .expect("set read timeout");
    stream
        .set_write_timeout(Some(TEST_TIMEOUT))
        .expect("set write timeout");
    stream.write_all(request.as_bytes()).expect("write request");
    stream.flush().expect("flush request");

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => panic!("http read failed: {err}"),
        }
    }

    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http header terminator");
    let head = std::str::from_utf8(&raw[..end]).expect("utf-8 headers");
    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("status line").to_string();
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let body = raw[end + 4..].to_vec();
    RawHttpResponse {
        status_line,
        headers,
        body,
    }
}

fn http_request(addr: SocketAddr, method: &str, path: &str) -> RawHttpResponse {
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    send_raw_http(addr, &req)
}

struct TestWsClient {
    stream: TcpStream,
    buf: Vec<u8>,
    accept_header: String,
}

impl TestWsClient {
    fn connect(addr: SocketAddr) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("set ws read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("set ws write timeout");

        let req = format!(
            "GET /ws HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {RFC_SAMPLE_KEY}\r\n\
             Sec-WebSocket-Version: 13\r\n\
             \r\n"
        );
        stream.write_all(req.as_bytes()).expect("send ws upgrade");
        stream.flush().expect("flush ws upgrade");

        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        let head_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            let n = stream.read(&mut tmp).expect("read ws handshake");
            assert!(n > 0, "eof during ws handshake");
            buf.extend_from_slice(&tmp[..n]);
        };
        let head = std::str::from_utf8(&buf[..head_end]).expect("utf-8 handshake");
        assert!(
            head.starts_with("HTTP/1.1 101 Switching Protocols"),
            "unexpected handshake response: {head}"
        );
        let accept_header = head
            .split("\r\n")
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("sec-websocket-accept")
                    .then(|| v.trim().to_string())
            })
            .expect("Sec-WebSocket-Accept header present");
        let _ = buf.drain(..head_end);

        Self {
            stream,
            buf,
            accept_header,
        }
    }

    fn send_frame(&mut self, opcode: WsOpcode, payload: &[u8]) {
        write_ws_frame(&mut self.stream, opcode, payload, Some(CLIENT_MASK))
            .expect("send masked ws frame");
    }

    fn send_text(&mut self, text: &str) {
        self.send_frame(WsOpcode::Text, text.as_bytes());
    }

    fn send_client_msg_json(&mut self, msg: &DedicatedClientMsg) {
        let json = serde_json::to_string(msg).expect("serialize client msg");
        self.send_text(&json);
    }

    fn recv_frame(&mut self) -> WsFrame {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode server ws frame")
            {
                return frame;
            }
            assert!(Instant::now() < deadline, "timed out waiting for ws frame");
            let n = self.stream.read(&mut tmp).expect("read ws bytes");
            assert!(n > 0, "unexpected eof waiting for ws frame");
            self.buf.extend_from_slice(&tmp[..n]);
        }
    }

    fn recv_server_msg_json(&mut self) -> DedicatedServerMsg {
        let frame = self.recv_frame();
        assert_eq!(frame.opcode, WsOpcode::Text, "expected text frame");
        serde_json::from_slice(&frame.payload).expect("deserialize DedicatedServerMsg")
    }

    fn wait_for_server_msg<F, T>(&mut self, pred: F) -> T
    where
        F: Fn(DedicatedServerMsg) -> Option<T>,
    {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < deadline {
            let msg = self.recv_server_msg_json();
            if let Some(out) = pred(msg) {
                return out;
            }
        }
        panic!("timed out waiting for matching DedicatedServerMsg over ws");
    }

    fn close(&mut self, code: u16) {
        let payload = encode_close_payload(code, "bye");
        let _ = write_ws_frame(
            &mut self.stream,
            WsOpcode::Close,
            &payload,
            Some(CLIENT_MASK),
        );
    }
}

fn wait_for_tcp_msg<F, T>(client: &mut DedicatedServerClient, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50))
            && let Some(out) = pred(msg)
        {
            return out;
        }
    }
    panic!("timed out waiting for matching DedicatedServerMsg over tcp");
}

#[test]
fn rfc6455_sha1_and_base64_accept_vector() {
    assert_eq!(compute_websocket_accept(RFC_SAMPLE_KEY), RFC_SAMPLE_ACCEPT);
    assert_eq!(
        sha1_digest(b""),
        [
            0xda, 0x39, 0xa3, 0xee, 0x5e, 0x6b, 0x4b, 0x0d, 0x32, 0x55, 0xbf, 0xef, 0x95, 0x60,
            0x18, 0x90, 0xaf, 0xd8, 0x07, 0x09
        ]
    );
    assert_eq!(
        sha1_digest(b"abc"),
        [
            0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50,
            0xc2, 0x6c, 0x9c, 0xd0, 0xd8, 0x9d
        ]
    );
}

#[test]
fn base64_padding_edge_cases() {
    assert_eq!(base64_encode(b""), "");
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foo"), "Zm9v");
    assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
}

#[test]
fn http_serves_index_html_with_coop_coep_nosniff_and_strict_csp() {
    let web = TempDirGuard::new("index");
    let html = b"<!doctype html><html><body>Elysian Fields</body></html>";
    web.write("index.html", html);

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(web.path()),
    )
    .expect("bind gateway");

    let resp = http_request(gw.local_addr(), "GET", "/");
    assert_eq!(resp.status_line, "HTTP/1.1 200 OK");
    assert_eq!(
        resp.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(resp.header("cross-origin-opener-policy"), Some(COOP_HEADER));
    assert_eq!(
        resp.header("cross-origin-embedder-policy"),
        Some(COEP_HEADER)
    );
    assert_eq!(resp.header("x-content-type-options"), Some(NOSNIFF_HEADER));
    assert_eq!(
        resp.header("content-security-policy"),
        Some(GATEWAY_CSP_HEADER)
    );
    let csp = resp.header("content-security-policy").unwrap();
    assert!(csp.contains("'self'"));
    assert!(csp.contains("'wasm-unsafe-eval'"));
    assert!(csp.contains("ws:"));
    assert!(csp.contains("wss:"));
    assert_eq!(resp.body, html);
}

#[test]
fn http_serves_wasm_with_exact_mime_type_and_binary_fidelity() {
    let web = TempDirGuard::new("wasm");
    let wasm_bytes = vec![
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0xde, 0xad, 0xbe, 0xef,
    ];
    web.write("pkg/client_bg.wasm", &wasm_bytes);

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(web.path()),
    )
    .expect("bind gateway");

    let resp = http_request(gw.local_addr(), "GET", "/pkg/client_bg.wasm?v=1");
    assert_eq!(resp.status_line, "HTTP/1.1 200 OK");
    assert_eq!(resp.header("content-type"), Some("application/wasm"));
    assert_eq!(resp.body, wasm_bytes);
}

#[test]
fn http_serves_static_asset_types_and_supports_head() {
    let web = TempDirGuard::new("types");
    web.write("app.js", b"console.log('ready');");
    web.write("style.css", b"body { margin: 0; }");
    web.write("manifest.json", br#"{"ok":true}"#);
    web.write("icon.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>");
    web.write("dot.png", &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(web.path()),
    )
    .expect("bind gateway");

    let cases = [
        ("/app.js", "application/javascript; charset=utf-8"),
        ("/style.css", "text/css; charset=utf-8"),
        ("/manifest.json", "application/json; charset=utf-8"),
        ("/icon.svg", "image/svg+xml"),
        ("/dot.png", "image/png"),
    ];
    for (path, mime) in cases {
        let resp = http_request(gw.local_addr(), "GET", path);
        assert_eq!(resp.status_line, "HTTP/1.1 200 OK", "path={path}");
        assert_eq!(resp.header("content-type"), Some(mime), "path={path}");
    }

    let head = http_request(gw.local_addr(), "HEAD", "/manifest.json");
    assert_eq!(head.status_line, "HTTP/1.1 200 OK");
    assert_eq!(head.header("content-length"), Some("11"));
    assert!(head.body.is_empty());
}

#[test]
fn http_returns_404_for_missing_file_and_disallowed_extension() {
    let web = TempDirGuard::new("missing");
    web.write("index.html", b"ok");
    web.write("secret.env", b"TOKEN=should_not_serve");

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(web.path()),
    )
    .expect("bind gateway");

    assert_eq!(
        http_request(gw.local_addr(), "GET", "/does_not_exist.js").status_line,
        "HTTP/1.1 404 Not Found"
    );
    assert_eq!(
        http_request(gw.local_addr(), "GET", "/secret.env").status_line,
        "HTTP/1.1 404 Not Found"
    );
}

#[test]
fn http_rejects_dotdot_path_traversal() {
    let outer = TempDirGuard::new("outer_traversal");
    outer.write("secret.txt", b"TOP_SECRET_DATA");
    let web_dir = outer.path().join("web");
    fs::create_dir_all(&web_dir).expect("create web dir");
    fs::write(web_dir.join("index.html"), b"safe").expect("write index");

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(&web_dir),
    )
    .expect("bind gateway");

    let resp = http_request(gw.local_addr(), "GET", "/../secret.txt");
    assert_eq!(resp.status_line, "HTTP/1.1 403 Forbidden");
    assert!(!resp.body_utf8().contains("TOP_SECRET_DATA"));
}

#[test]
fn http_rejects_percent_encoded_and_backslash_traversal() {
    let outer = TempDirGuard::new("outer_encoded");
    outer.write("secret.html", b"ENCODED_SECRET");
    let web_dir = outer.path().join("web");
    fs::create_dir_all(&web_dir).expect("create web dir");

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(&web_dir),
    )
    .expect("bind gateway");

    for attack in [
        "/%2e%2e/secret.html",
        "/%2E%2E%2Fsecret.html",
        "/..\\secret.html",
        "/%5csecret.html",
    ] {
        let resp = http_request(gw.local_addr(), "GET", attack);
        assert_eq!(
            resp.status_line, "HTTP/1.1 403 Forbidden",
            "attack={attack}"
        );
        assert!(!resp.body_utf8().contains("ENCODED_SECRET"));
    }
}

#[cfg(unix)]
#[test]
fn http_rejects_symlink_escape() {
    let outer = TempDirGuard::new("outer_symlink");
    let secret = outer.write("secret.html", b"SYMLINK_SECRET");
    let web_dir = outer.path().join("web");
    fs::create_dir_all(&web_dir).expect("create web dir");
    std::os::unix::fs::symlink(&secret, web_dir.join("link.html")).expect("create symlink");

    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), unused_local_port()).with_web_root(&web_dir),
    )
    .expect("bind gateway");

    let resp = http_request(gw.local_addr(), "GET", "/link.html");
    assert_eq!(resp.status_line, "HTTP/1.1 403 Forbidden");
    assert!(!resp.body_utf8().contains("SYMLINK_SECRET"));
}

#[test]
fn http_healthz_reports_upstream_and_live_ws_count() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let before = http_request(gw.local_addr(), "GET", "/healthz");
    assert_eq!(before.status_line, "HTTP/1.1 200 OK");
    assert_eq!(
        before.header("cross-origin-opener-policy"),
        Some(COOP_HEADER)
    );
    assert_eq!(
        before.header("cross-origin-embedder-policy"),
        Some(COEP_HEADER)
    );
    let json_before: serde_json::Value =
        serde_json::from_slice(&before.body).expect("parse healthz json");
    assert_eq!(json_before["status"], "ok");
    assert_eq!(json_before["upstream_tcp"], server.local_addr().to_string());
    assert_eq!(json_before["active_ws_clients"], 0);

    let mut ws = TestWsClient::connect(gw.local_addr());
    let during = http_request(gw.local_addr(), "GET", "/healthz");
    let json_during: serde_json::Value =
        serde_json::from_slice(&during.body).expect("parse healthz json");
    assert_eq!(json_during["active_ws_clients"], 1);

    ws.close(WS_CLOSE_NORMAL);
    let _ = ws.recv_frame();
    drop(ws);

    let deadline = Instant::now() + TEST_TIMEOUT;
    while gw.active_ws_clients() != 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(gw.active_ws_clients(), 0);
    server.shutdown();
}

#[test]
fn http_rejects_unsupported_methods_with_405() {
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        unused_local_port(),
    ))
    .expect("bind gateway");

    assert_eq!(
        http_request(gw.local_addr(), "POST", "/healthz").status_line,
        "HTTP/1.1 405 Method Not Allowed"
    );
    assert_eq!(
        http_request(gw.local_addr(), "DELETE", "/index.html").status_line,
        "HTTP/1.1 405 Method Not Allowed"
    );
}

#[test]
fn ws_upgrade_rejects_invalid_headers() {
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        unused_local_port(),
    ))
    .expect("bind gateway");

    let missing_key = format!(
        "GET /ws HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\r\n",
        gw.local_addr()
    );
    assert_eq!(
        send_raw_http(gw.local_addr(), &missing_key).status_line,
        "HTTP/1.1 400 Bad Request"
    );

    let wrong_version = format!(
        "GET /ws HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {RFC_SAMPLE_KEY}\r\nSec-WebSocket-Version: 8\r\n\r\n",
        gw.local_addr()
    );
    assert_eq!(
        send_raw_http(gw.local_addr(), &wrong_version).status_line,
        "HTTP/1.1 400 Bad Request"
    );
}

#[test]
fn ws_upgrade_returns_502_when_upstream_tcp_unavailable() {
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        unused_local_port(),
    ))
    .expect("bind gateway");

    let req = format!(
        "GET /ws HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {RFC_SAMPLE_KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n",
        gw.local_addr()
    );
    let resp = send_raw_http(gw.local_addr(), &req);
    assert_eq!(resp.status_line, "HTTP/1.1 502 Bad Gateway");
    assert_eq!(gw.active_ws_clients(), 0);
}

#[test]
fn ws_live_handshake_accept_header_matches_rfc_vector() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    assert_eq!(ws.accept_header, RFC_SAMPLE_ACCEPT);
    ws.close(WS_CLOSE_NORMAL);
    server.shutdown();
}

#[test]
fn ws_ping_receives_exact_pong_echo() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    ws.send_frame(WsOpcode::Ping, b"keepalive-42");
    let pong = ws.recv_frame();
    assert_eq!(pong.opcode, WsOpcode::Pong);
    assert!(pong.fin);
    assert_eq!(pong.payload, b"keepalive-42");

    ws.send_frame(WsOpcode::Ping, b"");
    let empty_pong = ws.recv_frame();
    assert_eq!(empty_pong.opcode, WsOpcode::Pong);
    assert!(empty_pong.payload.is_empty());

    ws.close(WS_CLOSE_NORMAL);
    server.shutdown();
}

#[test]
fn ws_close_frame_echoes_status_code_cleanly() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    ws.close(WS_CLOSE_NORMAL);
    let close = ws.recv_frame();
    assert_eq!(close.opcode, WsOpcode::Close);
    assert!(close.payload.len() >= 2);
    let code = u16::from_be_bytes([close.payload[0], close.payload[1]]);
    assert_eq!(code, WS_CLOSE_NORMAL);
    server.shutdown();
}

#[test]
fn ws_rejects_oversized_frame_with_1009_close() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(
        WsGatewayConfig::new(localhost_ephemeral(), server.local_addr())
            .with_max_ws_frame_bytes(1024),
    )
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    // Send only the masked frame header declaring 2048 bytes (exceeding 1024 cap).
    let mut bad_header = vec![0x82, 0x80 | 126];
    bad_header.extend_from_slice(&(2048_u16).to_be_bytes());
    bad_header.extend_from_slice(&CLIENT_MASK);
    ws.stream
        .write_all(&bad_header)
        .expect("send oversized header");
    ws.stream.flush().expect("flush oversized header");

    let close = ws.recv_frame();
    assert_eq!(close.opcode, WsOpcode::Close);
    let code = u16::from_be_bytes([close.payload[0], close.payload[1]]);
    assert_eq!(code, WS_CLOSE_MESSAGE_TOO_BIG);
    server.shutdown();
}

#[test]
fn ws_rejects_unmasked_client_frame_with_1002_close() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    let unmasked = encode_ws_frame(WsOpcode::Text, br#"{"type":"list_rooms"}"#, None);
    ws.stream
        .write_all(&unmasked)
        .expect("send unmasked client frame");
    ws.stream.flush().expect("flush unmasked client frame");

    let close = ws.recv_frame();
    assert_eq!(close.opcode, WsOpcode::Close);
    let code = u16::from_be_bytes([close.payload[0], close.payload[1]]);
    assert_eq!(code, WS_CLOSE_PROTOCOL_ERROR);
    server.shutdown();
}

#[test]
fn ws_handles_fragmented_text_and_16bit_payload_lengths() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());

    // Fragment `{"type":"ping","nonce":9001}` across two masked frames (FIN=0, then FIN=1).
    let part1 = br#"{"type":"pi"#;
    let part2 = br#"ng","nonce":9001}"#;
    let mut f1 = vec![0x01, 0x80 | (part1.len() as u8)];
    f1.extend_from_slice(&CLIENT_MASK);
    for (i, &b) in part1.iter().enumerate() {
        f1.push(b ^ CLIENT_MASK[i & 3]);
    }
    let mut f2 = vec![0x80, 0x80 | (part2.len() as u8)];
    f2.extend_from_slice(&CLIENT_MASK);
    for (i, &b) in part2.iter().enumerate() {
        f2.push(b ^ CLIENT_MASK[i & 3]);
    }
    ws.stream.write_all(&f1).expect("write fragment 1");
    ws.stream.write_all(&f2).expect("write fragment 2");
    ws.stream.flush().expect("flush fragments");

    let msg = ws.recv_server_msg_json();
    assert_eq!(msg, DedicatedServerMsg::Pong { nonce: 9001 });

    // Exercise 16-bit extended length (> 125 bytes) using whitespace-padded JSON.
    let mut padded = "{\"type\":\"ping\",\"nonce\":4242}".to_string();
    padded.push_str(&" ".repeat(200));
    assert!(padded.len() > 126);
    ws.send_text(&padded);
    let msg2 = ws.recv_server_msg_json();
    assert_eq!(msg2, DedicatedServerMsg::Pong { nonce: 4242 });

    ws.close(WS_CLOSE_NORMAL);
    server.shutdown();
}

#[test]
fn ws_invalid_json_returns_error_without_dropping_session() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut ws = TestWsClient::connect(gw.local_addr());
    ws.send_text("{not valid json");
    match ws.recv_server_msg_json() {
        DedicatedServerMsg::Error { message } => {
            assert!(message.contains("invalid client command json"));
        }
        other => panic!("expected Error message, got {other:?}"),
    }

    // Connection remains healthy afterwards.
    ws.send_client_msg_json(&DedicatedClientMsg::Ping { nonce: 55 });
    assert_eq!(
        ws.recv_server_msg_json(),
        DedicatedServerMsg::Pong { nonce: 55 }
    );
    ws.close(WS_CLOSE_NORMAL);
    server.shutdown();
}

#[test]
fn cross_platform_native_tcp_and_browser_ws_play_in_same_room() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    // 1. Native desktop player connects over raw EFNT TCP and creates a 4-player Commander room.
    let mut native =
        DedicatedServerClient::connect(server.local_addr()).expect("connect native tcp client");
    native
        .create_room(CreateRoomRequest {
            name: "Cross-Platform Pod".to_string(),
            format: FormatId::Commander,
            max_seats: 4,
            password: None,
            allow_spectators: true,
            chess_clock_secs: 0,
            creator_name: "NativeAlice".to_string(),
            deck_id: DeckId::AstralExpress,
            submitted_deck: None,
            seed: Some(1337),
        })
        .expect("create room");

    let room_id = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    // 2. Browser WASM player connects over RFC 6455 WebSocket, lists rooms, and joins exact same room.
    let mut browser = TestWsClient::connect(gw.local_addr());
    browser.send_client_msg_json(&DedicatedClientMsg::ListRooms);
    let rooms = browser.wait_for_server_msg(|msg| match msg {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms),
        _ => None,
    });
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].room_id, room_id);
    assert_eq!(rooms[0].name, "Cross-Platform Pod");

    browser.send_client_msg_json(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "BrowserBob".to_string(),
        password: None,
        deck_id: DeckId::BelobogCitadel,
        submitted_deck: None,
    });

    let browser_seat = browser.wait_for_server_msg(|msg| match msg {
        DedicatedServerMsg::JoinedRoom {
            room_id: r,
            seat,
            lobby,
            ..
        } if r == room_id => {
            assert_eq!(lobby.seats.len(), 2);
            Some(seat)
        }
        _ => None,
    });
    assert_eq!(browser_seat, 1);

    // Native client immediately sees BrowserBob join the exact same lobby!
    let native_sees_bob = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            Some(lobby.seats.iter().any(|s| s.player_name == "BrowserBob"))
        }
        _ => None,
    });
    assert!(native_sees_bob);

    // 3. Both ready up, native admin starts the match, both receive authoritative snapshots.
    browser.send_client_msg_json(&DedicatedClientMsg::SetReady { ready: true });
    let bob_ready = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            lobby.seats.iter().find(|s| s.seat == 1).map(|s| s.ready)
        }
        _ => None,
    });
    assert!(bob_ready);

    native.set_ready(true).expect("native ready");
    native.start_match().expect("start match");

    let (native_turn, native_active) = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            room_id: r,
            seat: 0,
            snapshot,
            ..
        } if r == room_id => Some((snapshot.turn_number, snapshot.active_player)),
        _ => None,
    });

    let (browser_turn, browser_active) = browser.wait_for_server_msg(|msg| match msg {
        DedicatedServerMsg::MatchStarted {
            room_id: r,
            seat: 1,
            snapshot,
            ..
        } if r == room_id => Some((snapshot.turn_number, snapshot.active_player)),
        _ => None,
    });

    assert_eq!(native_turn, browser_turn);
    assert_eq!(native_active, browser_active);

    // 4. Browser submits an emote gameplay command (seat header automatically rewritten by gateway).
    browser.send_client_msg_json(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::ChatEmote {
            emote_id: "greet".to_string(),
            message: "Hello from WASM browser!".to_string(),
        },
    });
    let emote_seen = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. } => snapshot
            .recent_emotes
            .iter()
            .any(|e| e.message == "Hello from WASM browser!")
            .then_some(true),
        _ => None,
    });
    assert!(emote_seen);

    browser.close(WS_CLOSE_NORMAL);
    native.disconnect();
    server.shutdown();
}

#[test]
fn cross_platform_binary_efnt_over_websocket_interoperates_with_native_tcp() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind gateway");

    let mut native =
        DedicatedServerClient::connect(server.local_addr()).expect("connect native tcp client");
    native
        .create_room(CreateRoomRequest {
            name: "Binary EFNT Room".to_string(),
            format: FormatId::Commander,
            max_seats: 2,
            password: None,
            allow_spectators: true,
            chess_clock_secs: 0,
            creator_name: "NativeHost".to_string(),
            deck_id: DeckId::XianzhouLuofu,
            submitted_deck: None,
            seed: Some(2025),
        })
        .expect("create room");

    let room_id = wait_for_tcp_msg(&mut native, |msg| match msg {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut ws = TestWsClient::connect(gw.local_addr());
    let efnt_list = encode_client_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &DedicatedClientMsg::ListRooms,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode efnt list");
    ws.send_frame(WsOpcode::Binary, &efnt_list);

    let bin_frame = ws.recv_frame();
    assert_eq!(bin_frame.opcode, WsOpcode::Binary);
    let mut rx_buf = bin_frame.payload;
    let decoded = try_pop_server_frame(&mut rx_buf, DEFAULT_MAX_PAYLOAD_BYTES)
        .expect("valid efnt response")
        .expect("complete efnt frame");
    assert!(rx_buf.is_empty());
    match decoded.message {
        DedicatedServerMsg::RoomList { rooms } => {
            assert_eq!(rooms.len(), 1);
            assert_eq!(rooms[0].room_id, room_id);
        }
        other => panic!("expected RoomList, got {other:?}"),
    }

    let efnt_join = encode_client_frame(
        SERVER_SEAT_ID,
        2,
        decoded.header.seq,
        &DedicatedClientMsg::JoinRoom {
            room_id: room_id.clone(),
            player_name: "BinaryWasmBob".to_string(),
            password: None,
            deck_id: DeckId::PenaconyReverie,
            submitted_deck: None,
        },
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode efnt join");
    ws.send_frame(WsOpcode::Binary, &efnt_join);

    let join_frame = ws.recv_frame();
    assert_eq!(join_frame.opcode, WsOpcode::Binary);
    let mut join_buf = join_frame.payload;
    let decoded_join = try_pop_server_frame(&mut join_buf, DEFAULT_MAX_PAYLOAD_BYTES)
        .expect("valid efnt join response")
        .expect("complete join frame");
    assert!(matches!(
        decoded_join.message,
        DedicatedServerMsg::JoinedRoom { seat: 1, .. }
    ));

    ws.close(WS_CLOSE_NORMAL);
    native.disconnect();
    server.shutdown();
}

#[test]
fn showcase_helper_passes_end_to_end() {
    let report = showcase_ws_multiplayer_gateway().expect("showcase succeeds");
    assert!(report.healthz_verified);
    assert!(report.ws_handshake_verified);
    assert!(report.efnt_relay_verified);
    assert_eq!(report.peak_active_ws_clients, 1);
}
