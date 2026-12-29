#![forbid(unsafe_code)]

use ef_replicon_transport::auth::{MAX_CLIENT_LABEL_BYTES, sanitize_client_label};
use ef_replicon_transport::{
    MAX_FRAME_BYTES, MAX_POD_SEAT_COUNT, MAX_REPLICATION_WINDOW, MAX_TICK_PACKET_RATE_CAP,
    MIN_REPLICATION_WINDOW, MIN_TICK_PACKET_RATE_CAP, RepliconBoundsError, VALID_SEAT_MASK,
    admit_tick_packets_bounded_pure, clamp_replication_window_pure,
    clamp_tick_packet_rate_cap_pure, private_zone_allowed_recipients_pure,
    validate_max_frame_bytes, validate_max_seats, validate_seat_filter_mask_pure,
};

#[test]
fn sanitize_client_label_strips_soft_hyphen_invisible_format_and_bidi_chars() {
    let hostile = "  \u{00AD}\u{061C}\u{180E}Stel\u{200B}le\u{2060}\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}\u{202E}\u{FEFF}\x07  ";
    assert_eq!(sanitize_client_label(hostile), "Stelle");

    let long = "a\u{00AD}".repeat(MAX_CLIENT_LABEL_BYTES);
    let clean = sanitize_client_label(&long);
    assert!(clean.len() <= MAX_CLIENT_LABEL_BYTES);
    assert!(!clean.contains('\u{00AD}'));
}

#[test]
fn seat_filter_mask_denies_cross_seat_and_reserved_bits() {
    for owner in 0..MAX_POD_SEAT_COUNT {
        let owner_bit = 1_u8 << owner;
        assert_eq!(private_zone_allowed_recipients_pure(owner, 0xFF), owner_bit);
        assert_eq!(validate_seat_filter_mask_pure(owner, owner_bit), Ok(()));
        assert_eq!(validate_seat_filter_mask_pure(owner, 0), Ok(()));

        let reserved_mask = owner_bit | (!VALID_SEAT_MASK & 0x10);
        assert!(matches!(
            validate_seat_filter_mask_pure(owner, reserved_mask),
            Err(RepliconBoundsError::InvalidSeatMask { .. })
        ));

        let other_bit = 1_u8 << ((owner + 1) % MAX_POD_SEAT_COUNT);
        assert!(matches!(
            validate_seat_filter_mask_pure(owner, owner_bit | other_bit),
            Err(RepliconBoundsError::CrossSeatLeak { .. })
        ));
    }

    assert_eq!(private_zone_allowed_recipients_pure(4, 0xFF), 0);
    assert!(matches!(
        validate_seat_filter_mask_pure(4, 1),
        Err(RepliconBoundsError::InvalidSeatIndex { seat_idx: 4, .. })
    ));
}

#[test]
fn window_rate_and_frame_caps_remain_bounded() {
    assert_eq!(clamp_replication_window_pure(0), MIN_REPLICATION_WINDOW);
    assert_eq!(
        clamp_replication_window_pure(u32::MAX),
        MAX_REPLICATION_WINDOW
    );
    assert_eq!(clamp_tick_packet_rate_cap_pure(0), MIN_TICK_PACKET_RATE_CAP);
    assert_eq!(
        clamp_tick_packet_rate_cap_pure(u32::MAX),
        MAX_TICK_PACKET_RATE_CAP
    );

    let (next_sent, admitted, throttled) = admit_tick_packets_bounded_pure(60, 10, 64);
    assert_eq!((next_sent, admitted, throttled), (64, 4, 6));
    assert!(validate_max_frame_bytes(MAX_FRAME_BYTES).is_ok());
    assert!(validate_max_frame_bytes(0).is_err());
    assert!(validate_max_frame_bytes(MAX_FRAME_BYTES + 1).is_err());
    assert!(validate_max_seats(MAX_POD_SEAT_COUNT as u8).is_ok());
    assert!(validate_max_seats(0).is_err());
}
