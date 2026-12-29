#![forbid(unsafe_code)]

use ef_replay_theater_format::{
    REPLAY_CHUNK_CURRENT_VERSION, REPLAY_CHUNK_MIN_VERSION, ReplayChunkSequenceTracker,
    build_replay_chunk_header_pure, crc32_ieee_pure, is_chunk_version_supported_pure,
    validate_chunk_step_pure, validate_chunk_version_pure,
};

#[test]
fn replay_chunk_crc_and_version_bounds_detect_tampering_and_regressions() {
    let payload = b"commander-turn-1-frame";
    let h0 = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 0, payload)
        .expect("build header 0");
    let h1 = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 1, payload)
        .expect("build header 1");

    assert!(is_chunk_version_supported_pure(
        REPLAY_CHUNK_CURRENT_VERSION,
        REPLAY_CHUNK_MIN_VERSION,
        REPLAY_CHUNK_CURRENT_VERSION
    ));
    assert!(validate_chunk_version_pure(0).is_err());
    assert!(validate_chunk_version_pure(u16::MAX).is_err());

    let tracker = ReplayChunkSequenceTracker::default();
    let tracker = validate_chunk_step_pure(tracker, h0, payload).expect("accept seq 0");
    assert!(validate_chunk_step_pure(tracker, h0, payload).is_err());

    let mut tampered = *payload;
    tampered[0] ^= 0x01;
    assert_ne!(crc32_ieee_pure(payload), crc32_ieee_pure(&tampered));
    assert!(validate_chunk_step_pure(tracker, h1, &tampered).is_err());
    assert!(validate_chunk_step_pure(tracker, h1, payload).is_ok());
}
