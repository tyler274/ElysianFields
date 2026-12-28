//! Audit regression tests for ef-clinic-client.

#![forbid(unsafe_code)]

use std::io::Write;
use std::net::TcpListener;
use std::thread;

use ef_clinic_client::{
    LiveHttpClinicTransport, MAX_HTTP_RESPONSE_BYTES, STRICT_WASM_CSP, is_strict_wasm_csp,
};

#[test]
fn strict_wasm_csp_rejects_control_chars_and_uppercase_unsafe_directives() {
    assert!(is_strict_wasm_csp(STRICT_WASM_CSP));
    assert!(!is_strict_wasm_csp(&format!(
        "{STRICT_WASM_CSP}\r\nX-Injected: 1"
    )));
    assert!(!is_strict_wasm_csp(&format!(
        "{STRICT_WASM_CSP}; style-src 'UNSAFE-INLINE'"
    )));
    assert!(!is_strict_wasm_csp(&format!(
        "{STRICT_WASM_CSP}; script-src 'UNSAFE-EVAL'"
    )));
}

#[test]
fn http_transport_rejects_crlf_injection_in_request_components() {
    let addr = "127.0.0.1:9".parse().expect("valid loopback addr");
    let mut client = LiveHttpClinicTransport::new(addr);

    assert!(
        client
            .request_raw("GET\r\nX-Bad: 1", "/", None, None, &[])
            .is_err()
    );
    assert!(
        client
            .request_raw("GET", "/ok\r\nInjected: 1", None, None, &[])
            .is_err()
    );
    assert!(
        client
            .request_raw("GET", "/ok", None, None, &[("X-Bad", "a\r\nb")])
            .is_err()
    );
    assert!(
        client
            .request_raw("GET", "/ok", None, None, &[("X Bad", "val")])
            .is_err()
    );
    assert!(
        client
            .request_raw("GET", "/ok", None, None, &[("X:Bad", "val")])
            .is_err()
    );
}

#[test]
fn http_transport_rejects_oversized_chunked_response() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().expect("local addr");
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let chunk_len = MAX_HTTP_RESPONSE_BYTES + 16;
            let header = format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{chunk_len:x}\r\n"
            );
            let _ = stream.write_all(header.as_bytes());
        }
    });

    let mut client = LiveHttpClinicTransport::new(addr);
    let err = client.request_raw("GET", "/", None, None, &[]);
    assert!(err.is_err(), "oversized chunked frame must fail closed");
    let _ = handle.join();
}
