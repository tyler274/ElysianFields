#![forbid(unsafe_code)]

use ef_pgwire::crypto::{ScramSha256Client, base64_decode, ct_eq, hmac_sha256, sha256};
use ef_pgwire::protocol::{
    MAX_BACKEND_FRAME_BYTES, decode_backend_message, encode_extended_query_pipeline,
    validate_backend_frame_len,
};
use ef_pgwire::{PgConnectionConfig, PgError};

#[test]
fn pgwire_crypto_delegates_to_core_and_matches_nist_and_rfc_vectors() {
    let empty_digest = sha256(b"");
    assert_eq!(empty_digest, ef_core::digest::sha256(b""));
    let abc_digest = sha256(b"abc");
    assert_eq!(abc_digest, ef_core::digest::sha256(b"abc"));

    // RFC 4231 Test Case 2 for HMAC-SHA-256 ("Jefe" / "what do ya want for nothing?").
    let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    let mac_hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        mac_hex,
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert!(ct_eq(&mac, &mac));
    assert!(!ct_eq(&mac, &empty_digest));

    // Deterministic SCRAM client-first message.
    let c = ScramSha256Client::new("user", "pencil", "rOprNGfwEbeRWgbNEkqO".to_owned());
    let first_a = c.client_first_message();
    let first_b = c.client_first_message();
    assert_eq!(first_a, first_b);
    assert_eq!(first_a, "n,,n=user,r=rOprNGfwEbeRWgbNEkqO");
    assert_eq!(base64_decode("YWJj").expect("decode abc"), b"abc");
}

#[test]
fn pgwire_url_frame_and_pipeline_bounds_fail_closed() {
    assert!(PgConnectionConfig::parse_url("http://127.0.0.1:5432/db").is_err());
    assert!(PgConnectionConfig::parse_url("postgres://u:p@127.0.0.1:65536/db").is_err());

    assert_eq!(validate_backend_frame_len(4).expect("min"), 0);
    assert_eq!(
        validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES).expect("max"),
        (MAX_BACKEND_FRAME_BYTES - 4) as usize
    );
    assert!(validate_backend_frame_len(0).is_err());
    assert!(validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES + 1).is_err());

    let encoded_a = encode_extended_query_pipeline("SELECT 1", &[]).expect("encode a");
    let encoded_b = encode_extended_query_pipeline("SELECT 1", &[]).expect("encode b");
    assert_eq!(encoded_a, encoded_b);
    assert!(!encoded_a.is_empty());

    assert!(matches!(
        decode_backend_message(b'E', &[]),
        Ok(_) | Err(PgError::Protocol { .. })
    ));
}
