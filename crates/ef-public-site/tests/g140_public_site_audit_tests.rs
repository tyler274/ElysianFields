//! Audit regression tests for ef-public-site.

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::TcpStream;

use ef_public_site::{
    DeiStateShard, DemoError, DeploymentMode, MAX_DEMO_PROMPT_LEN, MAX_DEMO_SESSIONS,
    MAX_INGRESS_BUCKETS, MAX_VISITOR_ID_LEN, PublicIngressGuard, PublicRequest, PublicSiteRouter,
    SyntheticDemoEngine, TcpPublicSiteServer,
};

#[test]
fn ingress_guard_caps_distinct_buckets_and_prunes_expired() {
    let mut guard = PublicIngressGuard::new(5, 1_000);
    for idx in 0..MAX_INGRESS_BUCKETS {
        assert!(
            guard
                .check(&format!("10.0.{}.{}", idx / 256, idx % 256), 0, 100)
                .is_ok()
        );
    }
    // Still inside the active window: new IP must fail closed with 429.
    assert_eq!(guard.check("192.0.2.1", 0, 200), Err(429));
    // Once window expires, stale buckets are pruned and new IP succeeds.
    assert!(guard.check("192.0.2.1", 0, 1_200).is_ok());
}

#[test]
fn synthetic_demo_enforces_field_lengths_and_session_cap() {
    let mut engine = SyntheticDemoEngine::new(2);
    let long_id = "v".repeat(MAX_VISITOR_ID_LEN + 1);
    assert_eq!(
        engine.submit_turn(&long_id, "blood pressure"),
        Err(DemoError::VisitorIdTooLong)
    );

    let long_prompt = "p".repeat(MAX_DEMO_PROMPT_LEN + 1);
    assert_eq!(
        engine.submit_turn("visitor-1", &long_prompt),
        Err(DemoError::PromptTooLong)
    );

    for idx in 0..MAX_DEMO_SESSIONS {
        assert!(engine.submit_turn(&format!("v-{idx}"), "meds").is_ok());
    }
    assert_eq!(
        engine.submit_turn("overflow-visitor", "meds"),
        Err(DemoError::SessionLimitReached)
    );
}

#[test]
fn sitemap_escapes_injected_state_code_xml() {
    let mut router = PublicSiteRouter::new(DeploymentMode::Production);
    router.upsert_dei_shard(DeiStateShard {
        state_code: "x</loc><script>".to_owned(),
        state_name: "Injected".to_owned(),
        facilities: Vec::new(),
    });
    let resp = router.handle(&PublicRequest::get("/sitemap.xml", "127.0.0.1"), 100);
    assert_eq!(resp.status, 200);
    assert!(!resp.body.contains("<script>"));
    assert!(resp.body.contains("&lt;script&gt;"));
}

#[test]
fn tcp_server_rejects_transfer_encoding_and_oversized_header_line() {
    let router = PublicSiteRouter::new(DeploymentMode::Production);
    let server = TcpPublicSiteServer::bind("127.0.0.1:0", router).expect("bind test server");
    let addr = server.local_addr();

    // Transfer-Encoding smuggling attempt must return 400.
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .write_all(
            b"POST /demo/turn HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n",
        )
        .expect("write");
    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf);
    assert!(buf.starts_with("HTTP/1.1 400 "), "got: {buf}");

    // Oversized header line (> 8 KiB) must return 400.
    let mut stream2 = TcpStream::connect(addr).expect("connect2");
    let huge_hdr = format!(
        "GET / HTTP/1.1\r\nHost: localhost\r\nX-Big: {}\r\n\r\n",
        "a".repeat(9_000)
    );
    stream2.write_all(huge_hdr.as_bytes()).expect("write2");
    let mut buf2 = String::new();
    let _ = stream2.read_to_string(&mut buf2);
    assert!(buf2.starts_with("HTTP/1.1 400 "), "got: {buf2}");

    // Conflicting Content-Length headers must return 400.
    let mut stream3 = TcpStream::connect(addr).expect("connect3");
    stream3
        .write_all(b"POST /demo/turn HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\nContent-Length: 10\r\n\r\n{}")
        .expect("write3");
    let mut buf3 = String::new();
    let _ = stream3.read_to_string(&mut buf3);
    assert!(buf3.starts_with("HTTP/1.1 400 "), "got: {buf3}");

    server.shutdown();
}
