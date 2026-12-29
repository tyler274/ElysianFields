//! Runnable loopback showcase summary helper for MCP/CLI verification of
//! [`WsMultiplayerGateway`].

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{DedicatedCommanderServer, DedicatedServerMsg};
use serde::{Deserialize, Serialize};

use crate::crypto::compute_websocket_accept;
use crate::error::GatewayError;
use crate::gateway::{WsGatewayConfig, WsMultiplayerGateway};
use crate::ws::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_NORMAL, WsOpcode, encode_close_payload, try_pop_ws_frame,
    write_ws_frame,
};

const SHOWCASE_TIMEOUT: Duration = Duration::from_secs(4);
const TEST_WS_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

/// JSON-serializable summary emitted by [`showcase_ws_multiplayer_gateway`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WsGatewayShowcaseReport {
    /// Bound HTTP/WebSocket address used for the loopback run.
    pub gateway_addr: String,
    /// Upstream `DedicatedCommanderServer` TCP address.
    pub upstream_tcp_addr: String,
    /// Whether `GET /healthz` returned HTTP 200 with security headers.
    pub healthz_verified: bool,
    /// Whether the RFC 6455 handshake produced the exact `Sec-WebSocket-Accept` digest.
    pub ws_handshake_verified: bool,
    /// Whether a WebSocket client received a `Pong` response relayed via upstream `EFNT`.
    pub efnt_relay_verified: bool,
    /// Active WebSocket client count reported by `/healthz` while connected.
    pub peak_active_ws_clients: usize,
}

/// Runs a real loopback `127.0.0.1:0` verification pass over [`WsMultiplayerGateway`]
/// and [`DedicatedCommanderServer`].
pub fn showcase_ws_multiplayer_gateway() -> Result<WsGatewayShowcaseReport, GatewayError> {
    let localhost = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let mut server = DedicatedCommanderServer::bind(localhost)?;
    let upstream_addr = server.local_addr();

    let mut gateway = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost, upstream_addr))?;
    let gateway_addr = gateway.local_addr();

    // 1. Upgrade a WebSocket client and send an upstream EFNT Ping via JSON Text frame.
    let mut ws = TcpStream::connect_timeout(&gateway_addr, SHOWCASE_TIMEOUT)?;
    ws.set_read_timeout(Some(SHOWCASE_TIMEOUT))?;
    ws.set_write_timeout(Some(SHOWCASE_TIMEOUT))?;
    let upgrade_req = format!(
        "GET /ws HTTP/1.1\r\n\
         Host: {gateway_addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {TEST_WS_KEY}\r\n\
         Sec-WebSocket-Version: 13\r\n\
         \r\n"
    );
    ws.write_all(upgrade_req.as_bytes())?;
    ws.flush()?;

    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = ws.read(&mut tmp)?;
        if n == 0 {
            return Err(GatewayError::WebSocket(
                "unexpected eof during showcase handshake".to_string(),
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = std::str::from_utf8(&buf[..head_end])
        .map_err(|_err| GatewayError::WebSocket("non-utf8 handshake response".to_string()))?;
    let expected_accept = compute_websocket_accept(TEST_WS_KEY);
    let ws_handshake_verified = head.starts_with("HTTP/1.1 101") && head.contains(&expected_accept);
    let _ = buf.drain(..head_end);

    // 2. Query /healthz while the WebSocket client is connected.
    let health_resp = http_get(gateway_addr, "/healthz")?;
    let healthz_verified = health_resp.starts_with("HTTP/1.1 200")
        && health_resp.contains("Cross-Origin-Opener-Policy: same-origin")
        && health_resp.contains("Cross-Origin-Embedder-Policy: require-corp")
        && health_resp.contains("\"status\":\"ok\"");
    let peak_active_ws_clients = gateway.active_ws_clients();

    // 3. Exchange JSON Ping -> upstream EFNT -> Pong.
    write_ws_frame(
        &mut ws,
        WsOpcode::Text,
        br#"{"type":"ping","nonce":777}"#,
        Some([0x11, 0x22, 0x33, 0x44]),
    )?;

    let deadline = Instant::now() + SHOWCASE_TIMEOUT;
    let mut efnt_relay_verified = false;
    while Instant::now() < deadline {
        if let Some(frame) = try_pop_ws_frame(&mut buf, false, MAX_WS_FRAME_BYTES)
            .map_err(|e| GatewayError::WebSocket(e.to_string()))?
            && frame.opcode == WsOpcode::Text
            && let Ok(DedicatedServerMsg::Pong { nonce: 777 }) =
                serde_json::from_slice::<DedicatedServerMsg>(&frame.payload)
        {
            efnt_relay_verified = true;
            break;
        }
        let n = ws.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }

    let close = encode_close_payload(WS_CLOSE_NORMAL, "showcase done");
    let _ = write_ws_frame(
        &mut ws,
        WsOpcode::Close,
        &close,
        Some([0xAA, 0xBB, 0xCC, 0xDD]),
    );

    gateway.shutdown();
    server.shutdown();

    Ok(WsGatewayShowcaseReport {
        gateway_addr: gateway_addr.to_string(),
        upstream_tcp_addr: upstream_addr.to_string(),
        healthz_verified,
        ws_handshake_verified,
        efnt_relay_verified,
        peak_active_ws_clients,
    })
}

/// Returns [`showcase_ws_multiplayer_gateway`] serialized as pretty JSON.
pub fn showcase_ws_multiplayer_gateway_json() -> Result<String, GatewayError> {
    let report = showcase_ws_multiplayer_gateway()?;
    Ok(serde_json::to_string_pretty(&report)?)
}

fn http_get(addr: SocketAddr, path: &str) -> Result<String, GatewayError> {
    let mut stream = TcpStream::connect_timeout(&addr, SHOWCASE_TIMEOUT)?;
    stream.set_read_timeout(Some(SHOWCASE_TIMEOUT))?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes())?;
    stream.flush()?;
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out)?;
    Ok(out)
}
