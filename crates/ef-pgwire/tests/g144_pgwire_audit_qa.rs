//! G144.44 QA audit suite for `ef-pgwire`:
//! - URL parser rejects whitespace-only usernames and ASCII/Unicode control chars across user/db/application_name
//! - SCRAM-SHA-256 rejects RFC 5802 mandatory extensions (`m=`) and oversized salts (`> 1024` bytes)
//! - Wire frame length guard, NUL query guard, and constant-time signature verification hold

#![forbid(unsafe_code)]

use ef_pgwire::crypto::{ScramSha256Client, base64_encode, ct_eq};
use ef_pgwire::protocol::{
    MAX_BACKEND_FRAME_BYTES, decode_backend_message, encode_extended_query_pipeline,
    validate_backend_frame_len,
};
use ef_pgwire::{PgConnectionConfig, PgError};

#[test]
fn parse_url_rejects_control_chars_and_blank_usernames() {
    for bad_url in [
        "postgres://%20%20@127.0.0.1:5432/mydb",
        "postgres://alice%0a@127.0.0.1:5432/mydb",
        "postgres://alice@127.0.0.1:5432/my%0ddb",
        "postgres://alice@127.0.0.1:5432/mydb?application_name=app%0aline",
        "postgres://alice@127.0.0.1:5432/mydb?application_name=app%c2%85nel",
    ] {
        assert!(
            matches!(
                PgConnectionConfig::parse_url(bad_url),
                Err(PgError::InvalidUrl { .. })
            ),
            "expected InvalidUrl for {bad_url}"
        );
    }

    let ok = PgConnectionConfig::parse_url(
        "postgres://alice:p%40ss@127.0.0.1:5432/mydb?application_name=ef-app",
    )
    .expect("valid url");
    assert_eq!(ok.application_name.as_deref(), Some("ef-app"));
    assert_eq!(ok.password.as_deref(), Some("p@ss"));
}

#[test]
fn scram_rejects_mandatory_extension_and_oversized_salt_and_frame_guards_hold() {
    let nonce = "rOprNGfwEbeRWgbNEkqO";
    let valid_salt = "W22ZaJ0SNY7soEsUEjb6gQ==";
    let mut client = ScramSha256Client::new("user", "pencil", nonce.to_owned());

    let mandatory_ext = format!("m=critical,r={nonce}abc,s={valid_salt},i=4096");
    assert!(matches!(
        client.process_server_first(&mandatory_ext),
        Err(PgError::Auth { .. })
    ));

    let huge_salt = base64_encode(&vec![0xABu8; 1025]);
    let huge_msg = format!("r={nonce}abc,s={huge_salt},i=4096");
    assert!(matches!(
        client.process_server_first(&huge_msg),
        Err(PgError::Auth { .. })
    ));

    let exact_salt = base64_encode(&vec![0xCDu8; 1024]);
    let exact_msg = format!("r={nonce}abc,s={exact_salt},i=1");
    assert!(client.process_server_first(&exact_msg).is_ok());

    assert!(ct_eq(b"digest-eq", b"digest-eq"));
    assert!(!ct_eq(b"digest-eq", b"digest-ne"));
    assert!(matches!(
        validate_backend_frame_len(3),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES + 1),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        encode_extended_query_pipeline("SELECT 1\0", &[]),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        decode_backend_message(b'K', &[0u8; 4]),
        Err(PgError::Protocol { .. })
    ));
}
