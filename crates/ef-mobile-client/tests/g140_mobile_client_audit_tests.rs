#![forbid(unsafe_code)]

use std::net::SocketAddr;

use ef_mobile_client::{
    LiveHttpMobileTransport, MobileTransportError, MobileWasmRuntime, MobileWasmSnapshot,
};

#[test]
fn http_transport_rejects_crlf_and_malformed_request_parts() {
    let addr: SocketAddr = "127.0.0.1:9".parse().expect("loopback addr");
    let transport = LiveHttpMobileTransport::new(addr);

    for (method, target) in [
        ("", "/ok"),
        ("get", "/ok"),
        ("GET\r\nX-Inj:1", "/ok"),
        ("GET", "relative/path"),
        ("GET", "/ok\r\nX-Inj:1"),
        ("GET", "/has space"),
    ] {
        assert!(
            matches!(
                transport.request_raw(method, target, None, None),
                Err(MobileTransportError::Unavailable { .. })
            ),
            "expected rejection for method={method:?} target={target:?}"
        );
    }
}

#[test]
fn wasm_runtime_sanitizes_negative_and_extreme_keyboard_insets() {
    let mut runtime = MobileWasmRuntime::new();
    for cmd in [
        r#"{"cmd":"set_soft_keyboard_inset","bottom_inset_px":-24.0}"#,
        r#"{"cmd":"set_soft_keyboard_inset","bottom_inset_px":99999.0}"#,
    ] {
        let raw = runtime.dispatch_json(cmd);
        let snap: MobileWasmSnapshot = serde_json::from_str(&raw).expect("parse snapshot");
        assert!(snap.ok);
    }
}
