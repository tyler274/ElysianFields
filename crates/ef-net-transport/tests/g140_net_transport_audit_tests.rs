#![forbid(unsafe_code)]
//! Regression tests for `ef-net-transport` codec bounds, reorder buffer DoS cap,
//! replay-window monotonicity, and PvPvE seat bounds checking.

use ef_match_controller::fnv1a_64;
use ef_mtg_rules::PlayerId;
use ef_net_transport::fault::MAX_REORDER_BUFFER_LEN;
use ef_net_transport::{
    FaultConfig, FaultInjector, FramedPacket, HEADER_LEN, MAX_PAYLOAD_BYTES, PacketHeader,
    ReorderReceiver, SeqRejectReason, SeqReplayValidator, TransportError, TransportPayload,
    decode_frame, decode_stream, encode_frame,
};

fn ack_packet(seq: u64) -> FramedPacket {
    FramedPacket::new(
        0,
        seq,
        0,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: seq.saturating_sub(1),
            state_digest: fnv1a_64(&seq.to_le_bytes()),
        },
    )
    .expect("valid ack packet")
}

#[test]
fn reorder_receiver_caps_future_buffer_and_still_accepts_expected_seq() {
    let mut rx = ReorderReceiver::new();
    for offset in 0..MAX_REORDER_BUFFER_LEN {
        let seq = 2_u64 + u64::try_from(offset).expect("fits u64");
        assert!(rx.ingest_packet(ack_packet(seq)));
    }
    assert_eq!(rx.buffered_count(), MAX_REORDER_BUFFER_LEN);

    // Excess speculative future frames must be rejected instead of growing memory unbounded.
    let overflow_seq = 2_u64 + u64::try_from(MAX_REORDER_BUFFER_LEN).expect("fits u64");
    assert!(!rx.ingest_packet(ack_packet(overflow_seq)));
    assert_eq!(rx.invalid_frames_rejected, 1);
    assert_eq!(rx.buffered_count(), MAX_REORDER_BUFFER_LEN);

    // The exact missing next_expected_seq (1) MUST still be accepted so the receiver drains.
    assert!(rx.ingest_packet(ack_packet(1)));
    let drained = rx.drain_ready();
    assert_eq!(drained.len(), MAX_REORDER_BUFFER_LEN + 1);
    assert_eq!(drained.first().expect("first").header.seq, 1);
    assert_eq!(rx.buffered_count(), 0);
}

#[test]
fn codec_rejects_oversized_payload_bad_magic_and_truncated_stream() {
    let pkt = ack_packet(1);
    let mut wire = encode_frame(&pkt).expect("encode");
    assert!(decode_frame(&wire).is_ok());

    // Bad magic.
    let mut bad_magic = wire.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        decode_frame(&bad_magic),
        Err(TransportError::BadMagic { .. })
    ));

    // Oversized payload_len in header.
    let mut oversized = wire.clone();
    let bad_len = u32::try_from(MAX_PAYLOAD_BYTES + 1).expect("fits u32");
    oversized[24..28].copy_from_slice(&bad_len.to_le_bytes());
    assert!(matches!(
        PacketHeader::from_bytes(&oversized),
        Err(TransportError::PayloadTooLarge { .. })
    ));

    // Truncated stream fails closed.
    wire.truncate(HEADER_LEN + 2);
    assert!(matches!(
        decode_stream(&wire),
        Err(TransportError::LengthMismatch { .. })
    ));
}

#[test]
fn fault_injector_clean_replay_validator_and_out_of_range_pvpve_seat_hold() {
    let mut inj = FaultInjector::new(42, FaultConfig::clean());
    let wire = encode_frame(&ack_packet(1)).expect("encode");
    let delivered = inj.inject(wire.clone());
    assert_eq!(delivered.len(), 1);
    assert!(inj.flush().is_empty());

    let mut validator = SeqReplayValidator::new();
    assert_eq!(
        validator.check_and_record(0),
        Err(SeqRejectReason::ZeroSequence)
    );
    assert!(validator.check_and_record(10).is_ok());
    assert_eq!(
        validator.check_and_record(10),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    assert!(validator.check_and_record(100).is_ok());
    assert_eq!(
        validator.check_and_record(10),
        Err(SeqRejectReason::TooOldStale)
    );

    // Out-of-range viewer_seat must return InvalidSeatId instead of panicking on FOUR_SEATS[idx].
    let pod = ef_net_transport::PvPvEPodTransport::new(7).expect("pvpve pod");
    let snap = pod.server.build_seat_snapshot(PlayerId(0));
    let sample_payload = ef_net_transport::PvPvERaidFramePayload {
        session_id: pod.raid.session_id.clone(),
        viewer: PlayerId(0),
        phase: pod.raid.phase,
        boss_hp: pod.raid.boss_hp,
        boss_max_hp: pod.raid.boss_max_hp,
        team_vault_gold: pod.raid.team_vault_gold,
        bounty_escrow_gold: pod.raid.bounty_escrow_gold,
        seat_hp: std::collections::BTreeMap::new(),
        seat_alive: std::collections::BTreeMap::new(),
        active_betrayer: None,
        overt_betrayal_event: None,
        emitted_cues: Vec::new(),
        pvpve_view: snap.pvpve_view.clone().expect("pvpve view"),
        seat_snapshot: snap,
        state_digest: 0,
    };
    let err = ef_net_transport::verify_pvpve_frame_redaction(
        99,
        PlayerId(0),
        false,
        "secret",
        &[],
        &sample_payload,
    )
    .expect_err("out-of-range viewer seat must return typed error");
    assert_eq!(err, TransportError::InvalidSeatId { got: 99 });
}
