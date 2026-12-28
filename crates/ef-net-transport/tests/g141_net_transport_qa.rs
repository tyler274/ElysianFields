//! Extended QA tests for `ef-net-transport` covering packet size/magic/version/
//! checksum guards, sequence replay window bounds, fault-injection determinism,
//! and seat-scoped reconnect privacy redaction.

#![forbid(unsafe_code)]

use ef_net_transport::{
    AuthoritativeSeatState, CHANNEL_CONTROL, FRAME_MAGIC, FaultConfig, FaultInjector, FramedPacket,
    HEADER_LEN, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION, PacketHeader, REPLAY_WINDOW_SIZE,
    SeqRejectReason, SeqReplayValidator, TransportError, TransportPayload,
    build_4seat_reconnect_bundle, compute_frame_checksum, decode_frame, encode_frame,
    validate_replay_window_seq, validate_seat_id,
};

#[test]
fn frame_codec_rejects_short_bad_magic_version_seat_oversize_and_bitflip() {
    assert!(matches!(
        decode_frame(&[0u8; HEADER_LEN - 1]),
        Err(TransportError::FrameTooShort { .. })
    ));

    let mut bad_magic = [0u8; HEADER_LEN];
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert!(matches!(
        PacketHeader::from_bytes(&bad_magic),
        Err(TransportError::BadMagic { .. })
    ));

    let mut bad_ver = [0u8; HEADER_LEN];
    bad_ver[0..4].copy_from_slice(&FRAME_MAGIC);
    bad_ver[4..6].copy_from_slice(&(PROTOCOL_VERSION + 1).to_le_bytes());
    assert!(matches!(
        PacketHeader::from_bytes(&bad_ver),
        Err(TransportError::UnsupportedVersion { .. })
    ));

    assert!(validate_seat_id(0).is_ok());
    assert!(validate_seat_id(3).is_ok());
    assert!(validate_seat_id(0xFF).is_ok());
    assert!(validate_seat_id(4).is_err());

    let mut huge_header = PacketHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id: 0,
        channel_id: CHANNEL_CONTROL,
        seq: 1,
        ack: 0,
        payload_len: (MAX_PAYLOAD_BYTES as u32) + 1,
        checksum: 0,
    };
    huge_header.checksum = compute_frame_checksum(&huge_header, &[]);
    let huge_len = huge_header.to_bytes();
    assert!(decode_frame(&huge_len).is_err());

    let pkt = FramedPacket::new(
        0,
        1,
        0,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: 1,
            state_digest: 0,
        },
    )
    .expect("valid ack packet");
    let frame = encode_frame(&pkt).expect("valid ack frame");
    let decoded = decode_frame(&frame).expect("roundtrip decodes");
    assert_eq!(decoded.header.seq, 1);

    let mut flipped = frame.clone();
    if let Some(last) = flipped.last_mut() {
        *last ^= 0x01;
    }
    assert!(decode_frame(&flipped).is_err());
}

#[test]
fn replay_window_and_reconnect_redaction_enforce_privacy_and_bounds() {
    assert_eq!(
        validate_replay_window_seq(10, 0, 0),
        Err(SeqRejectReason::ZeroSequence)
    );
    assert_eq!(
        validate_replay_window_seq(10, 1, 10),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    assert_eq!(
        validate_replay_window_seq(1 + REPLAY_WINDOW_SIZE, 0, 1),
        Err(SeqRejectReason::TooOldStale)
    );
    assert!(validate_replay_window_seq(10, 0, 11).is_ok());
    assert!(validate_replay_window_seq(u64::MAX - 1, 0, u64::MAX).is_ok());

    let seats = [
        AuthoritativeSeatState {
            owner_seat: 0,
            life_total: 40,
            public_commanders: vec!["Cmdr0".to_owned()],
            public_battlefield: vec![],
            public_graveyard: vec![],
            hand_cards: vec!["H0a".to_owned(), "H0b".to_owned()],
            library_order: vec!["L0a".to_owned()],
            face_down_permanents: vec!["F0a".to_owned()],
            private_decklist: vec!["D0a".to_owned()],
        },
        AuthoritativeSeatState {
            owner_seat: 1,
            life_total: 39,
            public_commanders: vec!["Cmdr1".to_owned()],
            public_battlefield: vec![],
            public_graveyard: vec![],
            hand_cards: vec!["H1a".to_owned()],
            library_order: vec!["L1a".to_owned()],
            face_down_permanents: vec!["F1a".to_owned()],
            private_decklist: vec!["D1a".to_owned()],
        },
        AuthoritativeSeatState {
            owner_seat: 2,
            life_total: 38,
            public_commanders: vec!["Cmdr2".to_owned()],
            public_battlefield: vec![],
            public_graveyard: vec![],
            hand_cards: vec!["H2a".to_owned()],
            library_order: vec!["L2a".to_owned()],
            face_down_permanents: vec!["F2a".to_owned()],
            private_decklist: vec!["D2a".to_owned()],
        },
        AuthoritativeSeatState {
            owner_seat: 3,
            life_total: 37,
            public_commanders: vec!["Cmdr3".to_owned()],
            public_battlefield: vec![],
            public_graveyard: vec![],
            hand_cards: vec!["H3a".to_owned()],
            library_order: vec!["L3a".to_owned()],
            face_down_permanents: vec!["F3a".to_owned()],
            private_decklist: vec!["D3a".to_owned()],
        },
    ];
    let mut validator = SeqReplayValidator::new();
    let bundle = build_4seat_reconnect_bundle(&mut validator, 1, 10, 2, Some(0), false, &seats)
        .expect("bundle builds");
    assert_eq!(bundle.seats.len(), 4);
    for projected in &bundle.seats {
        assert!(projected.visible_library_order.is_empty());
        if projected.owner_seat == 0 {
            assert_eq!(projected.visible_hand_cards, vec!["H0a", "H0b"]);
            assert_eq!(projected.visible_face_down, vec!["F0a"]);
            assert_eq!(projected.visible_decklist, vec!["D0a"]);
        } else {
            assert!(projected.visible_hand_cards.is_empty());
            assert!(projected.visible_face_down.is_empty());
            assert!(projected.visible_decklist.is_empty());
        }
    }
    // Replaying sequence 1 must fail closed.
    assert_eq!(
        build_4seat_reconnect_bundle(&mut validator, 1, 11, 0, Some(0), false, &seats),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
}

#[test]
fn fault_injector_decisions_are_deterministic_for_identical_seeds() {
    let cfg = FaultConfig {
        drop_bps: 2_500,
        reorder_bps: 2_000,
        duplicate_bps: 1_500,
        max_reorder_window: 3,
    };
    let mut a = FaultInjector::new(0x1357_9BDF, cfg);
    let mut b = FaultInjector::new(0x1357_9BDF, cfg);
    for seq in 1..=64_u64 {
        let pkt = FramedPacket::new(
            0,
            seq,
            seq - 1,
            TransportPayload::Ack {
                seat_index: 0,
                acked_seq: seq - 1,
                state_digest: seq,
            },
        )
        .expect("packet");
        let frame = encode_frame(&pkt).expect("frame");
        let out_a = a.inject(frame.clone());
        let out_b = b.inject(frame);
        assert_eq!(out_a, out_b);
    }
    assert_eq!(a.stats(), b.stats());
}
