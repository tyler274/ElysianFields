//! 4-Seat Replicon Transport Hidden-Info Isolation & Rate-Limit QA (G140.20).
//!
//! Verifies:
//! - Exhaustive `(owner, mask)` zero-cross-seat-leakage across a 4-seat Commander pod
//!   and reserved/out-of-range bitmask rejection.
//! - End-to-end 4-seat `LoopbackWsServerTransport` private-zone frame isolation with
//!   `AuthTable` pre-shared tokens, seat-spoof rejection, and closed-connection gating.
//! - Bounded per-tick packet rate admission (`admitted + throttled == requested`,
//!   `next_sent <= cap`) and replication-window / rate-cap clamping monotonicity.
//! - Frame size, channel bounds, and max-seat fail-closed checks.

use bevy::prelude::World;
use ef_replicon_transport::{
    AuthError, AuthPolicy, AuthTable, ENVELOPE_SERVER_SEAT_ID, LoopbackWsServerTransport,
    MAX_POD_SEAT_COUNT, MAX_REPLICATION_WINDOW, MAX_TICK_PACKET_RATE_CAP, MIN_REPLICATION_WINDOW,
    MIN_TICK_PACKET_RATE_CAP, RepliconBoundsError, RepliconEnvelope, TransportError,
    VALID_SEAT_MASK, WebSocketFrameTransport, admit_tick_packets_bounded_pure,
    clamp_replication_window_pure, clamp_tick_packet_rate_cap_pure, decode_envelope_frame,
    encode_data_frame, private_zone_allowed_recipients_pure, seat_bit_pure,
    validate_max_frame_bytes, validate_max_seats, validate_replicon_channel,
    validate_seat_filter_mask_pure,
};

#[test]
fn four_seat_bitmask_projection_matrix_blocks_all_cross_seat_and_reserved_leaks() {
    assert_eq!(MAX_POD_SEAT_COUNT, 4);
    assert_eq!(VALID_SEAT_MASK, 0b0000_1111);

    for owner in 0..=5_usize {
        for mask in 0..=u8::MAX {
            let allowed = private_zone_allowed_recipients_pure(owner, mask);
            if owner >= MAX_POD_SEAT_COUNT {
                assert_eq!(seat_bit_pure(owner), None);
                assert_eq!(allowed, 0);
                assert_eq!(
                    validate_seat_filter_mask_pure(owner, mask),
                    Err(RepliconBoundsError::InvalidSeatIndex {
                        seat_idx: owner,
                        max_seats: MAX_POD_SEAT_COUNT,
                    })
                );
                continue;
            }

            let owner_bit = seat_bit_pure(owner).expect("valid pod seat bit");
            assert_eq!(owner_bit, 1_u8 << owner);
            assert_eq!(
                allowed & !owner_bit,
                0,
                "opponent bit leaked for seat {owner}"
            );
            assert_eq!(
                allowed & !VALID_SEAT_MASK,
                0,
                "reserved bit leaked for seat {owner}"
            );
            assert!(
                validate_seat_filter_mask_pure(owner, allowed).is_ok(),
                "filtered mask must always validate for seat {owner}"
            );

            let has_reserved = (mask & !VALID_SEAT_MASK) != 0;
            let has_other_seat = (mask & !owner_bit) != 0;
            let verdict = validate_seat_filter_mask_pure(owner, mask);
            if has_reserved {
                assert_eq!(
                    verdict,
                    Err(RepliconBoundsError::InvalidSeatMask {
                        mask,
                        valid: VALID_SEAT_MASK,
                    })
                );
            } else if has_other_seat {
                assert_eq!(
                    verdict,
                    Err(RepliconBoundsError::CrossSeatLeak { owner, mask })
                );
            } else {
                assert!(verdict.is_ok());
            }
        }
    }
}

#[test]
fn four_seat_loopback_ws_projection_isolates_private_zones_and_blocks_spoofing() {
    let tokens = ["tok-s0", "tok-s1", "tok-s2", "tok-s3"];
    let policy = AuthPolicy::pre_shared(tokens).expect("valid pre-shared tokens");
    let mut auth = AuthTable::new(4, policy);

    let mut world = World::new();
    let entities: Vec<_> = (0..5).map(|_| world.spawn_empty().id()).collect();

    let mut server_ws = LoopbackWsServerTransport::new();
    let peers: Vec<_> = (0..4).map(|_| server_ws.connect_peer()).collect();

    for seat in 0..4 {
        let binding = auth
            .bind_client(
                tokens[seat],
                Some(seat as u8),
                format!("Seat-{seat}"),
                entities[seat],
            )
            .expect("seat bind succeeds");
        assert_eq!(binding.seat, seat as u8);
    }
    assert_eq!(auth.active_count(), 4);

    // Reject unknown token, duplicate active token, and 5th player pod overflow.
    assert!(matches!(
        auth.bind_client("tok-intruder", None, "Intruder".to_owned(), entities[4]),
        Err(AuthError::UnknownToken)
    ));
    assert!(matches!(
        auth.bind_client(tokens[0], None, "Dup".to_owned(), entities[4]),
        Err(AuthError::DuplicateActiveToken { seat: 0 })
    ));

    // Add a valid extra token to verify pod capacity ceiling fails closed.
    let mut full_auth = AuthTable::new(
        4,
        AuthPolicy::pre_shared(["a", "b", "c", "d", "e"]).expect("5 valid tokens"),
    );
    for (idx, tok) in ["a", "b", "c", "d"].iter().enumerate() {
        let _binding = full_auth
            .bind_client(tok, Some(idx as u8), format!("P{idx}"), entities[idx])
            .expect("seat bind");
    }
    assert!(matches!(
        full_auth.bind_client("e", None, "P4".to_owned(), entities[4]),
        Err(AuthError::PodFull { max_seats: 4 })
    ));

    // Verify sender-seat anti-spoofing across all 16 (sender, claimed) pairs.
    for (sender, &sender_entity) in entities.iter().enumerate().take(4) {
        for claimed in 0..4 {
            let expected = if sender == claimed {
                Some(sender as u8)
            } else {
                None
            };
            assert_eq!(
                auth.verify_sender_seat(sender_entity, claimed as u8),
                expected
            );
        }
        assert_eq!(auth.verify_sender_seat(sender_entity, 4), None);
    }

    // Project distinct private-zone hand payloads using worst-case broadcast mask 0xFF.
    // Filtering must clamp recipients strictly to the owning seat's peer connection.
    let secrets = [
        b"hand:seat0:sol-ring".as_slice(),
        b"hand:seat1:mana-drain".as_slice(),
        b"hand:seat2:demonic-tutor".as_slice(),
        b"hand:seat3:sylvan-library".as_slice(),
    ];
    let max_frame_bytes = 2048;
    let max_channels = 8;

    for (owner, secret) in secrets.iter().enumerate() {
        let allowed_mask = private_zone_allowed_recipients_pure(owner, 0b1111_1111);
        assert!(validate_seat_filter_mask_pure(owner, allowed_mask).is_ok());

        for (target_seat, peer) in peers.iter().enumerate() {
            let bit = seat_bit_pure(target_seat).expect("valid target bit");
            if (allowed_mask & bit) != 0 {
                let frame = encode_data_frame(
                    ENVELOPE_SERVER_SEAT_ID,
                    (owner + 1) as u64,
                    0,
                    1,
                    secret,
                    max_frame_bytes,
                )
                .expect("encode private zone frame");
                server_ws
                    .send_frame(peer.conn_id(), frame)
                    .expect("deliver private frame to owner");
            }
        }
    }

    // Confirm each seat receives strictly its own secret and zero opponent secrets.
    for (seat, peer) in peers.iter().enumerate() {
        let inbound = peer.drain_inbound();
        assert_eq!(
            inbound.len(),
            1,
            "seat {seat} must receive strictly 1 private frame"
        );
        let decoded = decode_envelope_frame(&inbound[0], max_frame_bytes, max_channels)
            .expect("decode private frame");
        match decoded.envelope {
            RepliconEnvelope::Data { bytes, .. } => {
                assert_eq!(bytes.as_slice(), secrets[seat]);
                for (other, other_secret) in secrets.iter().enumerate() {
                    if other != seat {
                        assert_ne!(
                            bytes.as_slice(),
                            *other_secret,
                            "seat {seat} leaked seat {other} secret"
                        );
                    }
                }
            }
            RepliconEnvelope::Control(_) => panic!("expected Data envelope for private zone"),
        }
    }

    // Closing seat 2 blocks further delivery to that connection fail-closed.
    server_ws
        .close_conn(peers[2].conn_id(), "revoked")
        .expect("close seat 2");
    assert!(!server_ws.is_open(peers[2].conn_id()));
    assert!(matches!(
        server_ws.send_frame(peers[2].conn_id(), vec![1, 2, 3]),
        Err(TransportError::WsConnectionUnavailable { .. })
    ));
    assert_eq!(peers[2].drain_close_reasons(), vec!["revoked".to_owned()]);
}

#[test]
fn four_seat_tick_rate_admission_conservation_and_window_bounds() {
    let raw_windows = [
        0_u32,
        MIN_REPLICATION_WINDOW,
        32,
        MAX_REPLICATION_WINDOW,
        MAX_REPLICATION_WINDOW + 1,
        u32::MAX,
    ];
    let mut prev_w = 0_u32;
    for raw in raw_windows {
        let w = clamp_replication_window_pure(raw);
        assert!((MIN_REPLICATION_WINDOW..=MAX_REPLICATION_WINDOW).contains(&w));
        assert!(w >= prev_w, "replication window clamp must be monotonic");
        prev_w = w;
    }

    let raw_caps = [
        0_u32,
        MIN_TICK_PACKET_RATE_CAP,
        64,
        MAX_TICK_PACKET_RATE_CAP,
        MAX_TICK_PACKET_RATE_CAP + 1,
        u32::MAX,
    ];
    let mut prev_c = 0_u32;
    for raw in raw_caps {
        let c = clamp_tick_packet_rate_cap_pure(raw);
        assert!((MIN_TICK_PACKET_RATE_CAP..=MAX_TICK_PACKET_RATE_CAP).contains(&c));
        assert!(c >= prev_c, "tick rate cap clamp must be monotonic");
        prev_c = c;
    }

    // Simulate a 4-seat burst sharing a clamped per-tick rate cap of 12 packets.
    let cap = clamp_tick_packet_rate_cap_pure(12);
    let burst_requests = [5_u32, 4, 6, 3];
    let mut sent = 0_u32;
    let mut total_admitted = 0_u32;
    let mut total_throttled = 0_u32;
    let mut total_requested = 0_u32;

    for req in burst_requests {
        let (next_sent, admitted, throttled) = admit_tick_packets_bounded_pure(sent, req, cap);
        assert_eq!(admitted + throttled, req);
        assert_eq!(sent + admitted, next_sent);
        assert!(next_sent <= cap);
        sent = next_sent;
        total_admitted += admitted;
        total_throttled += throttled;
        total_requested += req;
    }
    assert_eq!(sent, cap);
    assert_eq!(total_admitted, 12);
    assert_eq!(total_throttled, 6);
    assert_eq!(total_admitted + total_throttled, total_requested);

    // Exhaustive edge checks including saturation at u32::MAX and already-full tick.
    for (cur_sent, req, c) in [
        (0_u32, 0_u32, 1_u32),
        (cap, 10, cap),
        (cap + 5, 10, cap),
        (0, u32::MAX, MAX_TICK_PACKET_RATE_CAP),
        (u32::MAX, u32::MAX, MAX_TICK_PACKET_RATE_CAP),
    ] {
        let (next_sent, admitted, throttled) = admit_tick_packets_bounded_pure(cur_sent, req, c);
        assert_eq!(u64::from(admitted) + u64::from(throttled), u64::from(req));
        assert_eq!(next_sent, cur_sent.saturating_add(admitted));
        if cur_sent <= c {
            assert!(next_sent <= c);
        }
    }
}

#[test]
fn framing_bounds_fail_closed_for_four_seat_pod() {
    assert!(validate_max_seats(4).is_ok());
    assert!(validate_max_seats(0).is_err());

    assert!(validate_max_frame_bytes(1024).is_ok());
    assert!(validate_max_frame_bytes(0).is_err());

    assert!(validate_replicon_channel(0, 4).is_ok());
    assert!(validate_replicon_channel(3, 4).is_ok());
    assert!(validate_replicon_channel(4, 4).is_err());

    let small_cap = 64_usize;
    let oversized = vec![0xAB_u8; 128];
    assert!(encode_data_frame(ENVELOPE_SERVER_SEAT_ID, 1, 0, 0, &oversized, small_cap).is_err());

    let ok_frame = encode_data_frame(ENVELOPE_SERVER_SEAT_ID, 1, 0, 5, b"ok", 1024)
        .expect("encode with channel 5");
    assert!(decode_envelope_frame(&ok_frame, 1024, 4).is_err());
    assert!(decode_envelope_frame(&ok_frame, 1024, 6).is_ok());
}
