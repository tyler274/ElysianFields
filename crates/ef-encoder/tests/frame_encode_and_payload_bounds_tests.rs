//! Integration tests for bounded frame encoding, overflow guards, and
//! deterministic checksum verification.

use ef_encoder::{
    ENCODER_FRAME_HEADER_BYTES, FrameEncodeBoundsError, MAX_ENCODER_FRAME_PAYLOAD_BYTES,
    MAX_ENCODER_FRAME_TOTAL_BYTES, checked_frame_total_bytes_pure, clamp_payload_len_pure,
    decode_and_verify_bounded_frame, encode_bounded_frame, verify_checksum_exact_pure,
};

#[test]
fn encode_and_decode_round_trips_and_detects_tampering() {
    let payload = b"offline-clinical-embedding-frame";
    let encoded = encode_bounded_frame(payload).expect("encode should succeed");
    assert_eq!(encoded.len(), ENCODER_FRAME_HEADER_BYTES + payload.len());

    let decoded = decode_and_verify_bounded_frame(&encoded).expect("decode should succeed");
    assert_eq!(decoded, payload);

    // Corrupted payload byte fails checksum check.
    let mut bad_payload = encoded.clone();
    bad_payload[ENCODER_FRAME_HEADER_BYTES] ^= 0x01;
    assert!(matches!(
        decode_and_verify_bounded_frame(&bad_payload),
        Err(FrameEncodeBoundsError::ChecksumMismatch { .. })
    ));

    // Corrupted magic header fails closed.
    let mut bad_magic = encoded.clone();
    bad_magic[0] = b'X';
    assert_eq!(
        decode_and_verify_bounded_frame(&bad_magic),
        Err(FrameEncodeBoundsError::InvalidMagic)
    );

    // Truncated frame fails closed.
    assert!(matches!(
        decode_and_verify_bounded_frame(&encoded[..ENCODER_FRAME_HEADER_BYTES + 2]),
        Err(FrameEncodeBoundsError::PayloadLengthMismatch { .. })
    ));
    assert!(matches!(
        decode_and_verify_bounded_frame(&encoded[..4]),
        Err(FrameEncodeBoundsError::FrameTooShort { .. })
    ));
}

#[test]
fn rejects_oversized_payload_and_checks_pure_bounds() {
    let oversized = vec![0x42_u8; MAX_ENCODER_FRAME_PAYLOAD_BYTES + 1];
    assert_eq!(
        encode_bounded_frame(&oversized),
        Err(FrameEncodeBoundsError::PayloadTooLarge {
            len: MAX_ENCODER_FRAME_PAYLOAD_BYTES + 1,
            max: MAX_ENCODER_FRAME_PAYLOAD_BYTES,
        })
    );

    assert_eq!(clamp_payload_len_pure(128, 64), 64);
    assert_eq!(clamp_payload_len_pure(32, 64), 32);
    assert_eq!(checked_frame_total_bytes_pure(16, 128, 1024), Some(144));
    assert_eq!(checked_frame_total_bytes_pure(16, 1025, 1024), None);
    assert_eq!(
        checked_frame_total_bytes_pure(usize::MAX, 1, usize::MAX),
        None
    );
    assert!(verify_checksum_exact_pure(0x1234_5678, 0x1234_5678));
    assert!(!verify_checksum_exact_pure(0x1234_5678, 0x1234_5679));
    assert_eq!(
        MAX_ENCODER_FRAME_TOTAL_BYTES,
        ENCODER_FRAME_HEADER_BYTES + MAX_ENCODER_FRAME_PAYLOAD_BYTES
    );
}
