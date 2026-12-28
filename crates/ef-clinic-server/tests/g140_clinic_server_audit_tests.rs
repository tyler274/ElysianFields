//! Security, bounds, and HTTP-smuggling regression tests for `ef-clinic-server`.

#![cfg(not(target_arch = "wasm32"))]
#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use ef_clinic_domain::auth::SignInMode;
use ef_clinic_domain::chat::RetryBackoffMode;
use ef_clinic_server::rate_limit::MAX_RATE_LIMIT_IPS;
use ef_clinic_server::{
    ClinicService, HttpResponse, IpSlidingWindowLimiter, RateLimitConfig, RateLimitDecision,
    TcpClinicServer,
};
use ef_core::SourceKey;

fn send_raw(addr: std::net::SocketAddr, raw: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect clinic server");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    stream.write_all(raw.as_bytes()).expect("write request");
    stream.flush().expect("flush");
    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf);
    buf
}

#[test]
fn tcp_server_rejects_smuggling_oversized_lines_and_header_floods() {
    let service = ClinicService::new_in_memory(
        SignInMode::Hosted,
        RetryBackoffMode::Hosted,
        SourceKey::new("src-1").expect("source key"),
        1_760_000_000,
    );
    let server = TcpClinicServer::bind("127.0.0.1:0", service).expect("bind clinic server");
    let addr = server.local_addr();

    let te = send_raw(
        addr,
        "POST /elysianfields/api/healthz HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    );
    assert!(te.starts_with("HTTP/1.1 400 Bad Request"), "resp={te}");

    let dup_cl = send_raw(
        addr,
        "POST /elysianfields/api/healthz HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nContent-Length: 5\r\n\r\n",
    );
    assert!(
        dup_cl.starts_with("HTTP/1.1 400 Bad Request"),
        "resp={dup_cl}"
    );

    let long_target = "a".repeat(9_000);
    let long_line = send_raw(
        addr,
        &format!("GET /elysianfields/{long_target} HTTP/1.1\r\nHost: localhost\r\n\r\n"),
    );
    assert!(
        long_line.starts_with("HTTP/1.1 400 Bad Request"),
        "resp={long_line}"
    );

    let mut flooded =
        String::from("GET /elysianfields/api/healthz HTTP/1.1\r\nHost: localhost\r\n");
    for i in 0..70 {
        flooded.push_str(&format!("X-H-{i}: v\r\n"));
    }
    flooded.push_str("\r\n");
    let header_flood = send_raw(addr, &flooded);
    assert!(
        header_flood.starts_with("HTTP/1.1 400 Bad Request"),
        "resp={header_flood}"
    );

    server.shutdown();
}

#[test]
fn rate_limiter_bounds_ip_table_and_prunes_expired_entries() {
    let mut limiter = IpSlidingWindowLimiter::new(RateLimitConfig {
        max_requests: 2,
        window_secs: 10,
    });
    for i in 0..MAX_RATE_LIMIT_IPS {
        assert!(matches!(
            limiter.check_and_record(&format!("ip-{i}"), 100),
            RateLimitDecision::Allowed { .. }
        ));
    }
    assert_eq!(limiter.tracked_ips(), MAX_RATE_LIMIT_IPS);

    // While all buckets are active, new distinct IPs fail closed without growing memory.
    assert!(matches!(
        limiter.check_and_record("ip-overflow", 105),
        RateLimitDecision::Exceeded { .. }
    ));
    assert_eq!(limiter.tracked_ips(), MAX_RATE_LIMIT_IPS);

    // After the window expires, pruning frees slots for new IPs.
    assert!(matches!(
        limiter.check_and_record("ip-after-expiry", 120),
        RateLimitDecision::Allowed { .. }
    ));
    assert_eq!(limiter.tracked_ips(), 1);
}

#[test]
fn http_response_serialization_strips_header_crlf() {
    let mut resp = HttpResponse::not_found();
    resp.set_header("X-Test", "ok\r\nX-Injected: evil");
    let wire = String::from_utf8(resp.to_http1_bytes(false)).expect("utf8 wire");
    assert!(!wire.contains("\r\nX-Injected: evil\r\n"));
}
