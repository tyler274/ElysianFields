//! Regression tests for checked `u32` frontend framing length calculations
//! and fail-closed backend length bounds in `ef-pgwire`.

#![forbid(unsafe_code)]

use ef_pgwire::PgError;
use ef_pgwire::protocol::{
    MAX_BACKEND_FRAME_BYTES, checked_frontend_frame_len, encode_password_message,
    encode_sasl_initial_response, encode_simple_query, encode_startup_message, encode_terminate,
    validate_backend_frame_len,
};

#[test]
fn checked_frontend_frame_len_rejects_overflow_and_accepts_valid_sizes() {
    assert_eq!(checked_frontend_frame_len(0).expect("empty body"), 4);
    assert_eq!(checked_frontend_frame_len(1024).expect("1 KiB body"), 1028);

    assert!(matches!(
        checked_frontend_frame_len(usize::MAX),
        Err(PgError::Protocol { .. })
    ));
    assert!(matches!(
        checked_frontend_frame_len(usize::MAX - 3),
        Err(PgError::Protocol { .. })
    ));

    #[cfg(target_pointer_width = "64")]
    {
        let max_body = (u32::MAX as usize) - 4;
        assert_eq!(
            checked_frontend_frame_len(max_body).expect("exact u32::MAX total"),
            u32::MAX
        );
        assert!(matches!(
            checked_frontend_frame_len(max_body + 1),
            Err(PgError::Protocol { .. })
        ));
    }
}

#[test]
fn frontend_encoders_emit_exact_big_endian_length_headers() {
    let startup =
        encode_startup_message("ef_user", "ef_db", Some("ef-qa")).expect("startup message");
    let startup_len = u32::from_be_bytes([startup[0], startup[1], startup[2], startup[3]]);
    assert_eq!(
        usize::try_from(startup_len).expect("fits usize"),
        startup.len()
    );

    let pw = encode_password_message("secret").expect("password message");
    assert_eq!(pw[0], b'p');
    let pw_len = u32::from_be_bytes([pw[1], pw[2], pw[3], pw[4]]);
    assert_eq!(usize::try_from(pw_len).expect("fits usize"), pw.len() - 1);

    let sasl =
        encode_sasl_initial_response("SCRAM-SHA-256", b"n,,n=ef,r=abc").expect("sasl initial");
    assert_eq!(sasl[0], b'p');
    let sasl_len = u32::from_be_bytes([sasl[1], sasl[2], sasl[3], sasl[4]]);
    assert_eq!(
        usize::try_from(sasl_len).expect("fits usize"),
        sasl.len() - 1
    );

    let query = encode_simple_query("SELECT 1").expect("simple query");
    assert_eq!(query[0], b'Q');
    let query_len = u32::from_be_bytes([query[1], query[2], query[3], query[4]]);
    assert_eq!(
        usize::try_from(query_len).expect("fits usize"),
        query.len() - 1
    );

    assert_eq!(encode_terminate(), vec![b'X', 0, 0, 0, 4]);
}

#[test]
fn validate_backend_frame_len_rejects_underflow_and_oversized_frames() {
    for bad in [0u32, 1, 3, MAX_BACKEND_FRAME_BYTES + 1, u32::MAX] {
        assert!(matches!(
            validate_backend_frame_len(bad),
            Err(PgError::Protocol { .. })
        ));
    }
    assert_eq!(validate_backend_frame_len(4).expect("min frame"), 0);
    assert_eq!(
        validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES).expect("max frame"),
        usize::try_from(MAX_BACKEND_FRAME_BYTES - 4).expect("fits usize")
    );
}
