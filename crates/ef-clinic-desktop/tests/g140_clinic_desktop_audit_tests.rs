#![forbid(unsafe_code)]

use ef_clinic_desktop::worker::{
    LivePromptOutcome, LivePromptWorker, MAX_HTTP_HEADER_BYTES, MAX_HTTP_RESPONSE_BYTES,
    is_safe_api_path_segment,
};
use ef_clinic_desktop::{DesktopConfigError, DesktopLaunchConfig, parse_server_socket_addr};

#[test]
fn server_url_parser_rejects_control_userinfo_backslash_and_port_zero() {
    assert!(parse_server_socket_addr("http://127.0.0.1:8088").is_ok());
    assert!(parse_server_socket_addr("http://[::1]:8088").is_ok());

    for bad in [
        "",
        "http://127.0.0.1:0",
        "http://127.0.0.1:80@evil.invalid",
        "http://127.0.0.1\\evil",
        "http://127.0.0.1:8088\r\nInjected: yes",
        "http://127.0.0.1:8088 bad",
        "https://127.0.0.1:8088",
    ] {
        assert!(
            matches!(
                parse_server_socket_addr(bad),
                Err(DesktopConfigError::InvalidServerUrl { .. })
            ),
            "expected rejection for '{bad:?}'"
        );
    }

    assert!(DesktopLaunchConfig::usage_text().is_ascii());
}

#[test]
fn api_path_segment_validator_blocks_traversal_separators_and_controls() {
    const {
        assert!(MAX_HTTP_RESPONSE_BYTES == 16 * 1024 * 1024);
        assert!(MAX_HTTP_HEADER_BYTES == 64 * 1024);
    }

    for good in ["conv-avery-msg-1", "ws_123", "copy"] {
        assert!(is_safe_api_path_segment(good), "expected safe: '{good}'");
    }
    for bad in [
        "", ".", "..", "a/b", "a\\b", "a?x=1", "a#frag", "%2e%2e", "a\r\nb", "a b",
    ] {
        assert!(
            !is_safe_api_path_segment(bad),
            "expected rejected: '{bad:?}'"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn live_worker_rejects_overflow_content_length_and_traversal_conversation_id() {
    use ef_core::{SessionId, WorkspaceId};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");

    let server = thread::spawn(move || {
        if let Ok((mut sock, _)) = listener.accept() {
            let mut req_buf = [0u8; 1024];
            let _ = sock.read(&mut req_buf);
            let resp = concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Length: 18446744073709551615\r\n",
                "Connection: close\r\n\r\n{}"
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let worker = LivePromptWorker::spawn(addr, Duration::from_secs(5));
    let session = SessionId::new("sess-audit-1").expect("session id");
    let ws = WorkspaceId::new("ws-audit-1").expect("workspace id");

    worker
        .copy_reply(session.clone(), ws.clone(), "../admin".to_owned())
        .expect("enqueue traversal copy_reply");
    let bad_seg_outcome = worker
        .recv_timeout(Duration::from_secs(5))
        .expect("receive traversal failure");
    assert!(matches!(
        bad_seg_outcome,
        LivePromptOutcome::WorkflowFailed { .. }
    ));

    worker
        .fetch_workflow_snapshot(session, ws)
        .expect("enqueue fetch");
    let overflow_outcome = worker
        .recv_timeout(Duration::from_secs(5))
        .expect("receive overflow failure");
    assert!(matches!(
        overflow_outcome,
        LivePromptOutcome::WorkflowFailed { .. }
    ));

    drop(worker);
    server.join().expect("server thread");
}
