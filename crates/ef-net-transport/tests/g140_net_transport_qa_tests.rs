//! Integration QA tests for `ef-net-transport` covering wire framing and MTU
//! bounds, fail-closed header/checksum error mapping, fault-injection determinism,
//! replay-window guards, and showcase report digests.

#![forbid(unsafe_code)]

use ef_net_transport::{
    CHANNEL_REPLICON, FRAME_MAGIC, FaultConfig, FaultInjector, FramedPacket, HEADER_LEN,
    MAX_PAYLOAD_BYTES, POD_SEAT_COUNT, PROTOCOL_VERSION, PacketHeader, SERVER_SEAT_ID,
    SeqRejectReason, SeqReplayValidator, SplitMix64, TransportError, TransportPayload,
    compute_report_digest, decode_frame, decode_stream, encode_frame, encode_stream,
    run_chaos_soak_seed, run_net_transport_showcase, run_net_transport_showcase_json,
    validate_seat_id,
};

#[test]
fn framing_bounds_header_validation_and_error_mapping() {
    assert_eq!(HEADER_LEN, 36);
    assert_eq!(FRAME_MAGIC, *b"EFNT");
    assert_eq!(PROTOCOL_VERSION, 1);

    for seat in 0..POD_SEAT_COUNT {
        assert!(validate_seat_id(u8::try_from(seat).expect("u8")).is_ok());
    }
    assert!(validate_seat_id(SERVER_SEAT_ID).is_ok());
    assert!(matches!(
        validate_seat_id(4),
        Err(TransportError::InvalidSeatId { got: 4 })
    ));
    assert!(matches!(
        validate_seat_id(200),
        Err(TransportError::InvalidSeatId { got: 200 })
    ));

    let payload = TransportPayload::RepliconBytes {
        replicon_channel: 2,
        bytes: vec![1, 2, 3, 4],
    };
    let pkt1 = FramedPacket::new(0, 7, 6, payload.clone()).expect("pkt1");
    let wire = encode_frame(&pkt1).expect("encode frame");
    let decoded = decode_frame(&wire).expect("decode frame");
    assert_eq!(decoded.header.protocol_version, PROTOCOL_VERSION);
    assert_eq!(decoded.header.seat_id, 0);
    assert_eq!(decoded.header.channel_id, CHANNEL_REPLICON);
    assert_eq!(decoded.header.seq, 7);
    assert_eq!(decoded.header.ack, 6);
    assert_eq!(decoded.payload, payload);

    // Multi-frame stream round-trip.
    let p2 = TransportPayload::ReconnectRequest {
        seat_index: 1,
        last_acked_seq: 42,
        resume_token: "tok-qa-01".to_owned(),
    };
    let frames = vec![
        FramedPacket::new(0, 1, 0, payload).expect("frame 1"),
        FramedPacket::new(1, 2, 1, p2).expect("frame 2"),
    ];
    let stream = encode_stream(&frames).expect("encode stream");
    let unpacked = decode_stream(&stream).expect("decode stream");
    assert_eq!(unpacked.len(), 2);
    assert_eq!(unpacked[1].header.seq, 2);

    // Short frame, bad magic, unsupported version, checksum tamper all fail closed with ASCII display.
    let err_short = decode_frame(&wire[..10]).expect_err("short frame");
    assert!(matches!(err_short, TransportError::FrameTooShort { .. }));
    assert!(err_short.to_string().is_ascii());

    let mut bad_magic = wire.clone();
    bad_magic[0] = b'X';
    let err_magic = decode_frame(&bad_magic).expect_err("bad magic");
    assert!(matches!(err_magic, TransportError::BadMagic { .. }));
    assert!(err_magic.to_string().is_ascii());

    let mut bad_ver = wire.clone();
    bad_ver[4..6].copy_from_slice(&99_u16.to_le_bytes());
    let err_ver = decode_frame(&bad_ver).expect_err("bad version");
    assert!(matches!(
        err_ver,
        TransportError::UnsupportedVersion {
            expected: 1,
            got: 99
        }
    ));
    assert!(err_ver.to_string().is_ascii());

    let mut bad_crc = wire.clone();
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0xFF;
    let err_crc = decode_frame(&bad_crc).expect_err("tampered payload");
    assert!(err_crc.to_string().is_ascii());

    // Oversized header payload_len (> MAX_PAYLOAD_BYTES) fails closed before allocation.
    let mut huge_hdr = PacketHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id: 0,
        channel_id: CHANNEL_REPLICON,
        seq: 1,
        ack: 0,
        payload_len: u32::try_from(MAX_PAYLOAD_BYTES + 1).expect("u32"),
        checksum: 0,
    }
    .to_bytes();
    assert!(decode_frame(&huge_hdr).is_err());
    huge_hdr[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode_frame(&huge_hdr).is_err());
}

#[test]
fn fault_injector_clean_mode_and_replay_window_guards_hold() {
    let mut rng_a = SplitMix64::new(0xABCD_1234);
    let mut rng_b = SplitMix64::new(0xABCD_1234);
    for _ in 0..32 {
        assert_eq!(rng_a.next_u64(), rng_b.next_u64());
        assert!(rng_a.next_bps() < 10_000);
        assert_eq!(rng_b.next_usize(0), 0);
        assert!(rng_b.next_usize(7) < 7);
    }

    // Clean fault profile preserves every frame in exact order with zero drops/duplicates.
    let mut injector = FaultInjector::new(42, FaultConfig::clean());
    let mut out = Vec::new();
    for seq in 1..=5_u64 {
        let p = TransportPayload::RepliconBytes {
            replicon_channel: 0,
            bytes: vec![u8::try_from(seq).expect("u8")],
        };
        let pkt = FramedPacket::new(0, seq, seq - 1, p).expect("pkt");
        let frame = encode_frame(&pkt).expect("frame");
        out.extend(injector.inject(frame));
    }
    out.extend(injector.flush());
    assert_eq!(out.len(), 5);
    assert_eq!(injector.stats().dropped, 0);
    assert_eq!(injector.stats().duplicated, 0);
    assert_eq!(injector.stats().reordered, 0);
    for (idx, bytes) in out.iter().enumerate() {
        let parsed = decode_frame(bytes).expect("clean frame");
        assert_eq!(parsed.header.seq, (idx as u64) + 1);
    }

    // Replay window blocks zero, duplicates, and stale sequences past window edge.
    let mut validator = SeqReplayValidator::new();
    assert_eq!(
        validator.check_and_record(0),
        Err(SeqRejectReason::ZeroSequence)
    );
    assert_eq!(validator.check_and_record(5), Ok(()));
    assert_eq!(
        validator.check_and_record(5),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    assert_eq!(validator.check_and_record(4), Ok(()));
    assert_eq!(validator.check_and_record(200), Ok(()));
    assert_eq!(
        validator.check_and_record(4),
        Err(SeqRejectReason::TooOldStale)
    );
}

#[test]
fn showcase_chaos_soak_and_report_digest_are_deterministic_and_ascii() {
    let soak_a = run_chaos_soak_seed(0x50A4_0001, FaultConfig::moderate(), 2).expect("soak a");
    let soak_b = run_chaos_soak_seed(0x50A4_0001, FaultConfig::moderate(), 2).expect("soak b");
    assert_eq!(soak_a, soak_b);

    let report_a = run_net_transport_showcase();
    let report_b = run_net_transport_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(compute_report_digest(&report_a), report_a.report_digest);
    assert_ne!(report_a.report_digest, 0);

    let json = run_net_transport_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
}
