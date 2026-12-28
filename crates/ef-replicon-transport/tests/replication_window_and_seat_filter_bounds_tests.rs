//! Integration tests for hidden-information seat-filter bitmask bounds,
//! replication window clamping, and per-tick packet rate-cap invariants.

use ef_replicon_transport::{
    DEFAULT_REPLICATION_WINDOW, DEFAULT_TICK_PACKET_RATE_CAP, MAX_POD_SEAT_COUNT,
    MAX_REPLICATION_WINDOW, MAX_TICK_PACKET_RATE_CAP, MIN_REPLICATION_WINDOW,
    MIN_TICK_PACKET_RATE_CAP, RepliconBoundsError, VALID_SEAT_MASK,
    admit_tick_packets_bounded_pure, clamp_replication_window_pure,
    clamp_tick_packet_rate_cap_pure, private_zone_allowed_recipients_pure, seat_bit_pure,
    validate_seat_filter_mask_pure,
};

#[test]
fn seat_filter_blocks_cross_seat_and_reserved_bit_leaks() {
    assert_eq!(seat_bit_pure(0), Some(0b0001));
    assert_eq!(seat_bit_pure(3), Some(0b1000));
    assert_eq!(seat_bit_pure(MAX_POD_SEAT_COUNT), None);

    // Filtering an overly broad mask restricts strictly to owner seat bit.
    assert_eq!(private_zone_allowed_recipients_pure(1, 0b1111_1111), 0b0010);
    assert_eq!(private_zone_allowed_recipients_pure(9, 0b1111_1111), 0);

    assert!(validate_seat_filter_mask_pure(2, 0b0100).is_ok());
    assert!(validate_seat_filter_mask_pure(2, 0).is_ok());
    assert_eq!(
        validate_seat_filter_mask_pure(4, 0),
        Err(RepliconBoundsError::InvalidSeatIndex {
            seat_idx: 4,
            max_seats: MAX_POD_SEAT_COUNT,
        })
    );
    assert_eq!(
        validate_seat_filter_mask_pure(1, 0b1_0010),
        Err(RepliconBoundsError::InvalidSeatMask {
            mask: 0b1_0010,
            valid: VALID_SEAT_MASK,
        })
    );
    assert_eq!(
        validate_seat_filter_mask_pure(1, 0b0110),
        Err(RepliconBoundsError::CrossSeatLeak {
            owner: 1,
            mask: 0b0110,
        })
    );
}

#[test]
fn replication_window_and_tick_packet_rate_cap_enforce_bounds() {
    assert_eq!(clamp_replication_window_pure(0), MIN_REPLICATION_WINDOW);
    assert_eq!(
        clamp_replication_window_pure(DEFAULT_REPLICATION_WINDOW),
        DEFAULT_REPLICATION_WINDOW
    );
    assert_eq!(clamp_replication_window_pure(1_000), MAX_REPLICATION_WINDOW);

    assert_eq!(clamp_tick_packet_rate_cap_pure(0), MIN_TICK_PACKET_RATE_CAP);
    assert_eq!(
        clamp_tick_packet_rate_cap_pure(DEFAULT_TICK_PACKET_RATE_CAP),
        DEFAULT_TICK_PACKET_RATE_CAP
    );
    assert_eq!(
        clamp_tick_packet_rate_cap_pure(5_000),
        MAX_TICK_PACKET_RATE_CAP
    );

    assert_eq!(admit_tick_packets_bounded_pure(60, 10, 64), (64, 4, 6));
    assert_eq!(admit_tick_packets_bounded_pure(10, 5, 64), (15, 5, 0));
    assert_eq!(admit_tick_packets_bounded_pure(64, 8, 64), (64, 0, 8));
}
