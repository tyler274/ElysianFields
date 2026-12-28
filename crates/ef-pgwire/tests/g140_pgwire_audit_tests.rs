#![forbid(unsafe_code)]

use ef_pgwire::crypto::{ScramSha256Client, base64_decode, ct_eq};
use ef_pgwire::protocol::{
    MAX_BACKEND_FRAME_BYTES, decode_backend_message, encode_extended_query_pipeline,
    validate_backend_frame_len,
};
use ef_pgwire::{PgConnectionConfig, PgError};

#[test]
fn parse_url_rejects_nul_control_chars_and_port_zero() {
    for bad_url in [
        "postgres://alice%00database%00evil@127.0.0.1:5432/mydb",
        "postgres://alice:pw%00extra@127.0.0.1:5432/mydb",
        "postgres://alice@127.0.0.1:5432/my%00db",
        "postgres://alice@127.0.0.1:5432/mydb?application_name=app%00x",
        "postgres://alice@127.0.0.1:0/mydb",
        "postgres://alice@bad\nhost:5432/mydb",
        "postgres://alice@bad host:5432/mydb",
    ] {
        assert!(
            matches!(
                PgConnectionConfig::parse_url(bad_url),
                Err(PgError::InvalidUrl { .. })
            ),
            "expected InvalidUrl for '{bad_url}'"
        );
    }
}

#[test]
fn protocol_frame_len_bounds_and_truncated_counts_fail_closed() {
    assert_eq!(validate_backend_frame_len(4).expect("min frame"), 0);
    assert_eq!(
        validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES).expect("max frame"),
        (MAX_BACKEND_FRAME_BYTES - 4) as usize
    );
    assert!(matches!(
        validate_backend_frame_len(3),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES + 1),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        validate_backend_frame_len(u32::MAX),
        Err(PgError::Protocol { .. })
    ));

    // Embedded NUL in SQL query must be rejected before encoding.
    assert!(matches!(
        encode_extended_query_pipeline("SELECT 1\0; DROP TABLE x;", &[]),
        Err(PgError::Protocol { .. })
    ));

    // Hostile RowDescription/DataRow declaring u16::MAX columns on a 2-byte payload must fail cleanly.
    let hostile_count = u16::MAX.to_be_bytes();
    assert!(matches!(
        decode_backend_message(b'T', &hostile_count),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        decode_backend_message(b'D', &hostile_count),
        Err(PgError::Protocol { .. })
    ));
}

#[test]
fn scram_rejects_duplicate_fields_empty_salt_bad_iter_and_non_printable_nonce() {
    let valid_salt = "W22ZaJ0SNY7soEsUEjb6gQ==";
    let nonce = "rOprNGfwEbeRWgbNEkqO";

    for (label, server_first) in [
        (
            "dup_nonce",
            format!("r={nonce}a,r={nonce}b,s={valid_salt},i=4096"),
        ),
        (
            "dup_salt",
            format!("r={nonce}a,s={valid_salt},s={valid_salt},i=4096"),
        ),
        (
            "dup_iter",
            format!("r={nonce}a,s={valid_salt},i=4096,i=8192"),
        ),
        ("empty_salt", format!("r={nonce}a,s=,i=4096")),
        ("signed_iter", format!("r={nonce}a,s={valid_salt},i=+4096")),
        ("zero_iter", format!("r={nonce}a,s={valid_salt},i=0")),
        (
            "excess_iter",
            format!("r={nonce}a,s={valid_salt},i=1000001"),
        ),
        (
            "control_nonce",
            format!("r={nonce}\x07a,s={valid_salt},i=4096"),
        ),
    ] {
        let mut client = ScramSha256Client::new("user", "pencil", nonce.to_owned());
        assert!(
            matches!(
                client.process_server_first(&server_first),
                Err(PgError::Auth { .. })
            ),
            "expected Auth error for {label}"
        );
    }

    // Duplicate server-final verifier must be rejected.
    let mut client = ScramSha256Client::new("user", "pencil", nonce.to_owned());
    let server_first = format!("r={nonce}%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s={valid_salt},i=4096");
    let _ = client
        .process_server_first(&server_first)
        .expect("valid server-first");
    let valid_sig = "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=";
    assert!(matches!(
        client.verify_server_final(&format!("v={valid_sig},v={valid_sig}")),
        Err(PgError::Auth { .. })
    ));

    // Base64 and constant-time equality edge cases.
    assert!(ct_eq(b"abc", b"abc"));
    assert!(!ct_eq(b"abc", b"abd"));
    assert!(!ct_eq(b"ab", b"abc"));
    assert!(matches!(base64_decode("abc"), Err(PgError::Auth { .. })));
    assert!(matches!(base64_decode("AA=A"), Err(PgError::Auth { .. })));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn client_rejects_oversized_frame_header_from_mock_loopback_server() {
    use ef_pgwire::PgClient;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();

    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().expect("accept client");
        let mut buf = [0u8; 256];
        let _ = sock.read(&mut buf);
        // Send hostile 'R' frame header declaring u32::MAX bytes.
        let mut header = [0u8; 5];
        header[0] = b'R';
        header[1..5].copy_from_slice(&u32::MAX.to_be_bytes());
        let _ = sock.write_all(&header);
        let _ = sock.flush();
    });

    let cfg = PgConnectionConfig::parse_url(&format!("postgres://u:p@127.0.0.1:{port}/db"))
        .expect("parse loopback url");
    let res = PgClient::connect(&cfg);
    assert!(matches!(res, Err(PgError::Protocol { .. })));
    server.join().expect("server thread");
}
