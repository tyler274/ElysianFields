#![forbid(unsafe_code)]
//! Integration tests for WebSocket `Origin` allowlist enforcement (CSWSH protection).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use ef_ws_multiplayer_gateway::{
    MAX_HTTP_HEADER_BYTES, WsGatewayConfig, WsMultiplayerGateway, WsOriginPolicy, WsUpgradeError,
    normalize_origin, parse_http_request, validate_ws_upgrade, validate_ws_upgrade_with_policy,
};

const SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const SAMPLE_ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

fn parse_req(raw: &str) -> ef_ws_multiplayer_gateway::HttpRequest {
    let mut buf = raw.as_bytes().to_vec();
    parse_http_request(&mut buf, MAX_HTTP_HEADER_BYTES)
        .expect("parse http")
        .expect("complete request")
        .0
}

fn send_raw_http(addr: SocketAddr, raw: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect gateway");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set read timeout");
    stream.write_all(raw.as_bytes()).expect("write request");
    stream.flush().expect("flush request");

    let mut out = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                if out.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn status_line(resp: &str) -> &str {
    resp.lines().next().unwrap_or("")
}

fn unused_port() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    let addr = listener.local_addr().expect("local addr");
    drop(listener);
    addr
}

fn upgrade_req(host: &str, origin: Option<&str>) -> String {
    let origin_line = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    format!(
        "GET /ws HTTP/1.1\r\n\
         Host: {host}\r\n\
         {origin_line}\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {SAMPLE_KEY}\r\n\
         Sec-WebSocket-Version: 13\r\n\
         \r\n"
    )
}

#[test]
fn normalize_origin_validates_and_normalizes_http_https_and_ipv6() {
    assert_eq!(
        normalize_origin("HTTPS://Play.Elysian.Example:443"),
        Some("https://play.elysian.example".to_owned())
    );
    assert_eq!(
        normalize_origin("http://localhost:80"),
        Some("http://localhost".to_owned())
    );
    assert_eq!(
        normalize_origin("http://127.0.0.1:8080"),
        Some("http://127.0.0.1:8080".to_owned())
    );
    assert_eq!(
        normalize_origin("http://[::1]:8080"),
        Some("http://[::1]:8080".to_owned())
    );
    assert_eq!(
        normalize_origin("https://[::1]:443"),
        Some("https://[::1]".to_owned())
    );

    for bad in [
        "",
        "   ",
        "*",
        "null",
        "NULL",
        "ftp://example.com",
        "javascript:alert(1)",
        "https://example.com/path",
        "https://example.com?a=1",
        "https://example.com#frag",
        "https://user@example.com",
        "https://example.com:0",
        "https://example.com:65536",
        "https://example.com:abc",
        "https://*.example.com",
        "https://a.example, https://b.example",
        "http://example.com\\evil",
        "http://bad host.example",
    ] {
        assert_eq!(normalize_origin(bad), None, "expected reject for {bad:?}");
    }
}

#[test]
fn validate_ws_upgrade_enforces_default_same_origin_and_explicit_allowlist() {
    // Default policy allows absent Origin for native desktop / CLI clients.
    let no_origin = parse_req(&upgrade_req("127.0.0.1:8080", None));
    assert_eq!(
        validate_ws_upgrade(&no_origin).expect("no origin"),
        SAMPLE_ACCEPT
    );

    // Default policy allows exact same-origin (including default port normalization).
    let same_origin = parse_req(&upgrade_req("example.com", Some("https://example.com:443")));
    assert_eq!(
        validate_ws_upgrade(&same_origin).expect("same origin"),
        SAMPLE_ACCEPT
    );

    // Default policy rejects cross-origin, null, and missing Host when Origin is present.
    let cross_origin = parse_req(&upgrade_req("127.0.0.1:8080", Some("https://evil.example")));
    assert!(validate_ws_upgrade(&cross_origin).is_err());
    assert_eq!(
        validate_ws_upgrade_with_policy(&cross_origin, &WsOriginPolicy::default()),
        Err(WsUpgradeError::Forbidden(
            "websocket origin does not match Host header"
        ))
    );

    let null_origin = parse_req(&upgrade_req("127.0.0.1:8080", Some("null")));
    assert_eq!(
        validate_ws_upgrade_with_policy(&null_origin, &WsOriginPolicy::default()),
        Err(WsUpgradeError::Forbidden("invalid Origin header"))
    );

    let no_host = parse_req(&format!(
        "GET /ws HTTP/1.1\r\nOrigin: https://example.com\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    ));
    assert_eq!(
        validate_ws_upgrade_with_policy(&no_host, &WsOriginPolicy::default()),
        Err(WsUpgradeError::Forbidden(
            "missing Host header for Origin validation"
        ))
    );

    // Explicit allowlist allows listed origin (case/port normalized) and rejects unlisted origin
    // even when it matches Host.
    let allowlist =
        WsOriginPolicy::from_csv("https://play.elysian.example:443, http://localhost:5173");
    assert!(allowlist.validate().is_ok());
    let allowed = parse_req(&upgrade_req(
        "gateway.elysian.example",
        Some("https://PLAY.elysian.example"),
    ));
    assert_eq!(
        validate_ws_upgrade_with_policy(&allowed, &allowlist).expect("allowlisted"),
        SAMPLE_ACCEPT
    );
    let unlisted_same_host = parse_req(&upgrade_req(
        "gateway.elysian.example",
        Some("https://gateway.elysian.example"),
    ));
    assert_eq!(
        validate_ws_upgrade_with_policy(&unlisted_same_host, &allowlist),
        Err(WsUpgradeError::Forbidden("websocket origin not allowed"))
    );

    // Strict browser-only policy rejects absent Origin with HTTP 403 error variant.
    let strict = allowlist.with_allow_missing_origin(false);
    assert_eq!(
        validate_ws_upgrade_with_policy(&no_origin, &strict),
        Err(WsUpgradeError::Forbidden("missing Origin header"))
    );

    // RFC errors stay HTTP 400 Bad Request even under strict origin policy.
    let bad_method = parse_req(&format!(
        "POST /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    ));
    assert!(matches!(
        validate_ws_upgrade_with_policy(&bad_method, &strict),
        Err(WsUpgradeError::BadRequest(_))
    ));
}

#[test]
fn gateway_config_rejects_invalid_origin_allowlist_entries() {
    let bind = "127.0.0.1:0".parse().expect("bind addr");
    let upstream = unused_port();
    for bad in ["*", "null", "https://example.com/ws", "example.com"] {
        let cfg = WsGatewayConfig::new(bind, upstream).with_allowed_origins([bad]);
        assert!(
            cfg.validate().is_err(),
            "expected invalid config for {bad:?}"
        );
    }
}

#[test]
fn gateway_returns_403_for_disallowed_origins_and_allows_configured_origins() {
    let bind = "127.0.0.1:0".parse().expect("bind addr");
    let dead_upstream = unused_port();

    // Default policy: cross-origin and null fail closed with 403; same-origin and absent Origin
    // pass the origin gate (reaching 502 because upstream is intentionally absent).
    let mut default_gw =
        WsMultiplayerGateway::bind(WsGatewayConfig::new(bind, dead_upstream)).expect("bind gw");
    let addr = default_gw.local_addr();
    let host = addr.to_string();

    let evil_resp = send_raw_http(addr, &upgrade_req(&host, Some("https://evil.example")));
    assert_eq!(status_line(&evil_resp), "HTTP/1.1 403 Forbidden");
    assert_eq!(default_gw.active_ws_clients(), 0);

    let null_resp = send_raw_http(addr, &upgrade_req(&host, Some("null")));
    assert_eq!(status_line(&null_resp), "HTTP/1.1 403 Forbidden");
    assert_eq!(default_gw.active_ws_clients(), 0);

    let same_origin_url = format!("http://{host}");
    let same_resp = send_raw_http(addr, &upgrade_req(&host, Some(&same_origin_url)));
    assert_eq!(status_line(&same_resp), "HTTP/1.1 502 Bad Gateway");

    let native_resp = send_raw_http(addr, &upgrade_req(&host, None));
    assert_eq!(status_line(&native_resp), "HTTP/1.1 502 Bad Gateway");
    default_gw.shutdown();

    // Explicit allowlist + browser-only mode: rejects absent Origin and unlisted origins with 403,
    // allows listed origin through to upstream connect.
    let strict_cfg = WsGatewayConfig::new(bind, dead_upstream)
        .with_allowed_origins(["https://play.elysian.example"])
        .with_allow_missing_origin(false);
    let mut strict_gw = WsMultiplayerGateway::bind(strict_cfg).expect("bind strict gw");
    let s_addr = strict_gw.local_addr();
    let s_host = s_addr.to_string();

    let missing_resp = send_raw_http(s_addr, &upgrade_req(&s_host, None));
    assert_eq!(status_line(&missing_resp), "HTTP/1.1 403 Forbidden");

    let unlisted_resp = send_raw_http(
        s_addr,
        &upgrade_req(&s_host, Some(&format!("http://{s_host}"))),
    );
    assert_eq!(status_line(&unlisted_resp), "HTTP/1.1 403 Forbidden");

    let allowed_resp = send_raw_http(
        s_addr,
        &upgrade_req(&s_host, Some("https://play.elysian.example")),
    );
    assert_eq!(status_line(&allowed_resp), "HTTP/1.1 502 Bad Gateway");
    strict_gw.shutdown();
}
