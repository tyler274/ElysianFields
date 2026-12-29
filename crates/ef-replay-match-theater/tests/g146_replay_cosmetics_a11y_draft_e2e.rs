#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-replay-match-theater`:
//! signed archive tamper detection, scrub cursor clamping, and Fog-of-War
//! hidden-hand perspective isolation.

use ef_replay_match_theater::{
    PerspectiveMode, THEATER_ARCHIVE_MAGIC, THEATER_ARCHIVE_VERSION, can_view_seat_hand_pure,
    clamp_scrub_index, encode_signed_theater_payload, verify_signed_theater_payload,
};

#[test]
fn signed_theater_archive_detects_bitflip_and_enforces_fow_isolation() {
    let payload = b"{\"turn\":1,\"priority\":0}";
    let mut sealed = encode_signed_theater_payload(0, payload);
    assert_eq!(&sealed[..4], &THEATER_ARCHIVE_MAGIC);
    assert_eq!(
        u16::from_le_bytes([sealed[4], sealed[5]]),
        THEATER_ARCHIVE_VERSION
    );
    assert_eq!(
        verify_signed_theater_payload(&sealed).expect("valid archive"),
        (0, payload.as_slice())
    );

    let last = sealed.len() - 1;
    sealed[last] ^= 0x01;
    assert!(verify_signed_theater_payload(&sealed).is_err());

    assert_eq!(clamp_scrub_index(99, 0, 5), Some(4));
    assert_eq!(clamp_scrub_index(-99, 3, 5), Some(0));
    assert_eq!(clamp_scrub_index(0, 0, 0), None);

    assert!(can_view_seat_hand_pure(PerspectiveMode::Seat(1), false, 1));
    assert!(!can_view_seat_hand_pure(PerspectiveMode::Seat(1), false, 2));
    assert!(!can_view_seat_hand_pure(
        PerspectiveMode::SpectatorPublic,
        true,
        1
    ));
    assert!(!can_view_seat_hand_pure(
        PerspectiveMode::Omniscient,
        false,
        2
    ));
    assert!(can_view_seat_hand_pure(
        PerspectiveMode::Omniscient,
        true,
        2
    ));
}
