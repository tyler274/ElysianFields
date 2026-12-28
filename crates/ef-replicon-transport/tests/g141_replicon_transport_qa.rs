//! Extended QA tests for `ef-replicon-transport` covering seat-filter privacy
//! bitmasks, replication window and rate-cap bounds, malformed framing rejection,
//! and token-auth connect/disconnect/reconnect lifecycle checks.

#![forbid(unsafe_code)]

use bevy::prelude::Entity;
use ef_replicon_transport::{
    AuthPolicy, AuthTable, ControlMessage, MAX_FRAME_BYTES, MAX_POD_SEAT_COUNT,
    MAX_REPLICATION_WINDOW, MAX_TICK_PACKET_RATE_CAP, MIN_REPLICATION_WINDOW,
    MIN_TICK_PACKET_RATE_CAP, RepliconBoundsError, RepliconEnvelope, SessionToken, VALID_SEAT_MASK,
    admit_tick_packets_bounded_pure, clamp_replication_window_pure,
    clamp_tick_packet_rate_cap_pure, decode_envelope_frame, encode_control_frame,
    encode_data_frame, private_zone_allowed_recipients_pure, seat_bit_pure,
    validate_max_frame_bytes, validate_max_seats, validate_seat_filter_mask_pure,
};

#[test]
fn seat_filter_bitmasks_prevent_cross_seat_private_zone_leaks() {
    assert_eq!(MAX_POD_SEAT_COUNT, 4);
    assert_eq!(VALID_SEAT_MASK, 0b1111);
    for seat in 0..MAX_POD_SEAT_COUNT {
        let bit = seat_bit_pure(seat).expect("valid seat bit");
        assert_eq!(private_zone_allowed_recipients_pure(seat, 0xFF), bit);
        assert!(validate_seat_filter_mask_pure(seat, bit).is_ok());
        assert!(validate_seat_filter_mask_pure(seat, 0).is_ok());
        assert!(matches!(
            validate_seat_filter_mask_pure(seat, 0b1_0000),
            Err(RepliconBoundsError::InvalidSeatMask { .. })
        ));
        let other = ((seat + 1) % MAX_POD_SEAT_COUNT) as u8;
        assert!(matches!(
            validate_seat_filter_mask_pure(seat, 1_u8 << other),
            Err(RepliconBoundsError::CrossSeatLeak { .. })
        ));
    }
    assert_eq!(seat_bit_pure(MAX_POD_SEAT_COUNT), None);
    assert_eq!(private_zone_allowed_recipients_pure(9, 0xFF), 0);
    assert!(matches!(
        validate_seat_filter_mask_pure(9, 1),
        Err(RepliconBoundsError::InvalidSeatIndex { .. })
    ));
}

#[test]
fn replication_window_and_packet_rate_caps_conserve_and_clamp() {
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
    assert_eq!(admitted + throttled, 10);

    let (sat_next, sat_adm, sat_thr) = admit_tick_packets_bounded_pure(64, u32::MAX, 64);
    assert_eq!((sat_next, sat_adm, sat_thr), (64, 0, u32::MAX));
}

#[test]
fn framing_bounds_and_auth_lifecycle_fail_closed() {
    assert!(validate_max_frame_bytes(0).is_err());
    assert!(validate_max_frame_bytes(MAX_FRAME_BYTES + 1).is_err());
    assert!(validate_max_seats(0).is_err());
    assert!(validate_max_seats((MAX_POD_SEAT_COUNT + 1) as u8).is_err());

    let data = encode_data_frame(0, 1, 0, 2, b"payload", MAX_FRAME_BYTES).expect("data frame");
    let decoded = decode_envelope_frame(&data, MAX_FRAME_BYTES, 8).expect("decode data");
    assert!(matches!(
        decoded.envelope,
        RepliconEnvelope::Data {
            replicon_channel: 2,
            ..
        }
    ));
    assert!(decode_envelope_frame(&data[..data.len() - 1], MAX_FRAME_BYTES, 8).is_err());

    let ctrl = encode_control_frame(0, 1, 0, &ControlMessage::Ping { nonce: 7 }, MAX_FRAME_BYTES)
        .expect("ctrl");
    let mut tampered = ctrl.clone();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0xFF;
    }
    assert!(decode_envelope_frame(&tampered, MAX_FRAME_BYTES, 8).is_err());

    assert!(SessionToken::parse("seat-0-secret").is_ok());
    let mut auth = AuthTable::new(4, AuthPolicy::OpenUnique);
    let e0 = Entity::from_raw_u32(1).expect("entity 1");
    let e1 = Entity::from_raw_u32(2).expect("entity 2");
    let bound = auth
        .bind_client("seat-0-secret", Some(0), "SeatZero".to_owned(), e0)
        .expect("bind seat 0");
    assert_eq!(bound.seat, 0);
    assert!(bound.connected);
    // Duplicate active token fails closed.
    assert!(
        auth.bind_client("seat-0-secret", Some(1), "Dup".to_owned(), e1)
            .is_err()
    );
    // Reconnect while still connected fails closed.
    assert!(
        auth.reconnect_client(bound.reconnect_token.as_str(), e1)
            .is_err()
    );
    let disc = auth.disconnect_entity(e0).expect("disconnect seat 0");
    assert!(!disc.connected);
    let rec = auth
        .reconnect_client(bound.reconnect_token.as_str(), e1)
        .expect("reconnect seat 0");
    assert_eq!(rec.seat, 0);
    assert_eq!(rec.network_id, bound.network_id);
    assert!(rec.connected);
    let _ = auth.revoke_seat(0);
    assert!(auth.binding_by_seat(0).is_none());
}
