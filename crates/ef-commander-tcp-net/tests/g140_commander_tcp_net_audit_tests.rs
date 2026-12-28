#![forbid(unsafe_code)]

//! Targeted audit regression tests for client max-payload validation,
//! saturating server read-buffer limits, and clean-room frame safety.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::time::Duration;

use ef_commander_tcp_net::{
    LiveTcpClient, MAX_JSON_NESTING_DEPTH, MAX_PAYLOAD_BYTES, TcpNetError, WireMessage,
    encode_wire_frame, try_pop_frame, validate_json_nesting_depth,
};

#[test]
fn client_rejects_zero_max_payload_bytes() {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");

    let err = match LiveTcpClient::connect_with_max_payload(addr, Duration::from_secs(1), 0) {
        Ok(_) => panic!("zero max_payload_bytes must be rejected"),
        Err(err) => err,
    };
    assert!(matches!(err, TcpNetError::Protocol(_)));
}

#[test]
fn server_style_nesting_and_payload_guards_fail_closed() {
    let deep = format!(
        "{}{}",
        "[".repeat(MAX_JSON_NESTING_DEPTH + 1),
        "]".repeat(MAX_JSON_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_json_nesting_depth(deep.as_bytes(), MAX_JSON_NESTING_DEPTH),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));

    let msg = WireMessage::Ping { nonce: 7 };
    let mut frame = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).expect("encode ping");
    let popped = try_pop_frame(&mut frame, MAX_PAYLOAD_BYTES)
        .expect("valid frame")
        .expect("complete frame");
    assert_eq!(popped.message, msg);
    assert!(frame.is_empty());
}

#[test]
fn zero_max_payload_rejects_even_tiny_wire_frame() {
    let msg = WireMessage::Ping { nonce: 1 };
    let err = encode_wire_frame(0, 1, 0, &msg, 0).expect_err("zero cap must reject");
    assert!(matches!(err, TcpNetError::PayloadTooLarge { .. }));
}
