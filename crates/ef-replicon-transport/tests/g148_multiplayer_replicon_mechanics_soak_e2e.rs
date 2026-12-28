//! G148.68 4-player + Spectator Replicon transport visibility and rate-bound
//! soak E2E tests for `ef-replicon-transport`.

#![forbid(unsafe_code)]

use ef_replicon_transport::{
    DEFAULT_TICK_PACKET_RATE_CAP, MAX_POD_SEAT_COUNT, VALID_SEAT_MASK,
    admit_tick_packets_bounded_pure, fnv1a_64_update, private_zone_allowed_recipients_pure,
    seat_bit_pure, validate_seat_filter_mask_pure,
};

#[test]
fn replicon_private_zone_filter_blocks_opponents_and_spectators() {
    for owner in 0..MAX_POD_SEAT_COUNT {
        let owner_bit = seat_bit_pure(owner).expect("valid owner bit");
        // Broadcasting private hand/library to all seats strips every non-owner bit.
        assert_eq!(
            private_zone_allowed_recipients_pure(owner, VALID_SEAT_MASK),
            owner_bit
        );
        // Spectator/reserved bits outside VALID_SEAT_MASK never gain access.
        assert_eq!(
            private_zone_allowed_recipients_pure(owner, u8::MAX),
            owner_bit
        );
        assert!(validate_seat_filter_mask_pure(owner, owner_bit).is_ok());
        assert!(validate_seat_filter_mask_pure(owner, VALID_SEAT_MASK).is_err());
    }
    assert_eq!(
        private_zone_allowed_recipients_pure(MAX_POD_SEAT_COUNT, u8::MAX),
        0
    );
    assert!(validate_seat_filter_mask_pure(MAX_POD_SEAT_COUNT, 0).is_err());
}

#[test]
fn replicon_tick_rate_cap_conserves_packets_and_digest_matches() {
    let cap = DEFAULT_TICK_PACKET_RATE_CAP;
    let mut sent = 0u32;
    let mut dropped = 0u32;
    for _ in 0..4 {
        let (next_sent, admitted, throttled) = admit_tick_packets_bounded_pure(sent, cap / 2, cap);
        assert_eq!(admitted + throttled, cap / 2);
        assert_eq!(sent + admitted, next_sent);
        sent = next_sent;
        dropped = dropped.saturating_add(throttled);
    }
    assert!(sent <= cap);
    assert_eq!(sent + dropped, (cap / 2) * 4);

    let d1 = fnv1a_64_update(0xcbf2_9ce4_8422_2325, b"monarch:2|initiative:2|goad:1");
    let d2 = fnv1a_64_update(0xcbf2_9ce4_8422_2325, b"monarch:2|initiative:2|goad:1");
    assert_eq!(d1, d2);
}
