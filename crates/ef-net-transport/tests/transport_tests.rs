//! Integration tests for `ef-net-transport` (framed codec, 4p Commander, PvPvE redaction, reconnect, chaos soak).

use ef_mtg_rules::{GameAction, PlayerId};
use ef_net_commander::CommanderNetCommand;
use ef_net_transport::{
    CommanderPodTransport, DEFAULT_SOAK_SEEDS, FOUR_SEATS, FRAME_MAGIC, FaultConfig, FaultInjector,
    FramedPacket, HEADER_LEN, MAX_PAYLOAD_BYTES, NetTransportReport, PROTOCOL_VERSION,
    PacketHeader, PvPvEPodTransport, ReorderReceiver, SERVER_SEAT_ID, TransportError,
    TransportPayload, decode_frame, decode_stream, encode_frame, encode_stream, run_chaos_soak,
    run_chaos_soak_seed, run_commander_4p_loop, run_net_transport_showcase,
    run_net_transport_showcase_json, run_pvpve_betrayal_4p_loop, run_reconnect_catchup_scenario,
    verify_commander_packet_redaction, verify_pvpve_frame_redaction,
};
use ef_roguelike_pvpve::RedactedAllegianceView;

fn sample_ack_packet(seat_id: u8, seq: u64, ack: u64) -> FramedPacket {
    FramedPacket::new(
        seat_id,
        seq,
        ack,
        TransportPayload::Ack {
            seat_index: usize::from(seat_id % 4),
            acked_seq: ack,
            state_digest: 0xDEAD_BEEF_0000_0000 ^ seq,
        },
    )
    .expect("valid ack packet")
}

#[test]
fn codec_roundtrips_packet_header_and_payload_fields() {
    let pkt = FramedPacket::new(
        2,
        42,
        41,
        TransportPayload::Command(CommanderNetCommand::SubmitGameAction {
            seat: PlayerId(3),
            action: GameAction::PassPriority,
        }),
    )
    .expect("build framed packet");

    let wire = encode_frame(&pkt).expect("encode frame");
    assert_eq!(&wire[0..4], &FRAME_MAGIC);
    assert!(wire.len() > HEADER_LEN);

    let decoded = decode_frame(&wire).expect("decode frame");
    assert_eq!(decoded, pkt);
    assert_eq!(decoded.header.protocol_version, PROTOCOL_VERSION);
    assert_eq!(decoded.header.seat_id, 2);
    assert_eq!(decoded.header.seq, 42);
    assert_eq!(decoded.header.ack, 41);
    assert_eq!(decoded.header.payload_len as usize, wire.len() - HEADER_LEN);
}

#[test]
fn codec_stream_roundtrips_back_to_back_frames() {
    let packets = vec![
        sample_ack_packet(0, 1, 0),
        sample_ack_packet(1, 2, 1),
        sample_ack_packet(2, 3, 2),
        sample_ack_packet(3, 4, 3),
    ];
    let stream = encode_stream(&packets).expect("encode stream");
    let decoded = decode_stream(&stream).expect("decode stream");
    assert_eq!(decoded, packets);
}

#[test]
fn codec_stream_rejects_truncated_trailing_frame() {
    let stream = encode_stream(&[sample_ack_packet(0, 1, 0), sample_ack_packet(1, 2, 1)])
        .expect("encode stream");
    let truncated = &stream[..stream.len() - 5];
    let err = decode_stream(truncated).expect_err("truncated stream must fail");
    assert!(matches!(err, TransportError::LengthMismatch { .. }));
}

#[test]
fn codec_rejects_short_frame_and_bad_magic() {
    let short_err = decode_frame(&[0u8; 12]).expect_err("short frame must fail");
    assert!(matches!(
        short_err,
        TransportError::FrameTooShort {
            actual: 12,
            min: HEADER_LEN
        }
    ));

    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode");
    wire[0] = b'X';
    let magic_err = decode_frame(&wire).expect_err("bad magic must fail");
    assert!(matches!(magic_err, TransportError::BadMagic { .. }));
}

#[test]
fn codec_rejects_wrong_protocol_version() {
    let mut pkt = sample_ack_packet(0, 1, 0);
    pkt.header.protocol_version = PROTOCOL_VERSION + 1;
    let enc_err = encode_frame(&pkt).expect_err("encode wrong version must fail");
    assert!(matches!(enc_err, TransportError::UnsupportedVersion { .. }));

    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    let bad_ver = (PROTOCOL_VERSION + 9).to_le_bytes();
    wire[4..6].copy_from_slice(&bad_ver);
    let dec_err = decode_frame(&wire).expect_err("decode wrong version must fail");
    assert!(matches!(
        dec_err,
        TransportError::UnsupportedVersion { expected: PROTOCOL_VERSION, got }
            if got == PROTOCOL_VERSION + 9
    ));
}

#[test]
fn codec_rejects_invalid_seat_id() {
    let err = FramedPacket::new(
        7,
        1,
        0,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: 0,
            state_digest: 0,
        },
    )
    .expect_err("invalid seat id must fail");
    assert!(matches!(err, TransportError::InvalidSeatId { got: 7 }));

    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    wire[6] = 42;
    let dec_err = decode_frame(&wire).expect_err("invalid wire seat id must fail");
    assert!(matches!(dec_err, TransportError::InvalidSeatId { got: 42 }));
}

#[test]
fn codec_rejects_oversized_payload_on_encode_and_decode() {
    let huge = vec![0u8; MAX_PAYLOAD_BYTES + 16];
    let err = FramedPacket::new(
        SERVER_SEAT_ID,
        1,
        0,
        TransportPayload::RepliconBytes {
            replicon_channel: 0,
            bytes: huge,
        },
    )
    .expect_err("oversized payload must fail");
    assert!(matches!(err, TransportError::PayloadTooLarge { .. }));

    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    let huge_len = u32::try_from(MAX_PAYLOAD_BYTES + 1).expect("fits u32");
    wire[24..28].copy_from_slice(&huge_len.to_le_bytes());
    let dec_err = decode_frame(&wire).expect_err("oversized header len must fail");
    assert!(matches!(dec_err, TransportError::PayloadTooLarge { .. }));
}

#[test]
fn codec_rejects_corrupted_payload_bitflip_and_header_tamper() {
    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    let last = wire.len() - 1;
    wire[last] ^= 0x01;
    let err = decode_frame(&wire).expect_err("payload bitflip must fail checksum");
    assert!(matches!(err, TransportError::ChecksumMismatch { .. }));

    let mut wire2 = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    wire2[8] ^= 0x80; // flip seq bit without updating checksum
    let err2 = decode_frame(&wire2).expect_err("header tamper must fail checksum");
    assert!(matches!(err2, TransportError::ChecksumMismatch { .. }));
}

#[test]
fn codec_rejects_trailing_garbage_bytes() {
    let mut wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode valid");
    wire.push(0xAA);
    let err = decode_frame(&wire).expect_err("trailing byte must fail length check");
    assert!(matches!(err, TransportError::LengthMismatch { .. }));
}

#[test]
fn packet_header_from_bytes_rejects_truncated_header() {
    let err = PacketHeader::from_bytes(&[0x45, 0x46, 0x4E, 0x54]).expect_err("short header");
    assert!(matches!(err, TransportError::FrameTooShort { .. }));
}

#[test]
fn reorder_receiver_suppresses_duplicates_and_drains_in_strict_order() {
    let mut rx = ReorderReceiver::new();
    let p1 = sample_ack_packet(0, 1, 0);
    let p2 = sample_ack_packet(0, 2, 1);
    let p3 = sample_ack_packet(0, 3, 2);

    assert!(rx.ingest_packet(p3.clone()));
    assert!(rx.ingest_packet(p2.clone()));
    assert_eq!(rx.missing_range(), Some((1, 1)));
    assert!(rx.drain_ready().is_empty());

    // Duplicate of buffered packet is suppressed.
    assert!(!rx.ingest_packet(p2));
    assert_eq!(rx.duplicates_suppressed, 1);
    assert_eq!(rx.out_of_order_buffered, 2);

    // Arrival of seq 1 unlocks contiguous drain 1, 2, 3.
    assert!(rx.ingest_packet(p1.clone()));
    let drained = rx.drain_ready();
    let seqs: Vec<u64> = drained.iter().map(|p| p.header.seq).collect();
    assert_eq!(seqs, vec![1, 2, 3]);
    assert_eq!(rx.highest_contiguous_ack(), 3);

    // Late duplicate of already-applied seq 1 is suppressed.
    assert!(!rx.ingest_packet(p1));
    assert_eq!(rx.duplicates_suppressed, 2);
}

#[test]
fn reorder_receiver_counts_and_rejects_corrupt_wire_frames() {
    let mut rx = ReorderReceiver::new();
    let mut bad = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode");
    bad[HEADER_LEN] ^= 0xFF;
    let err = rx
        .ingest_wire_bytes(&bad)
        .expect_err("corrupt frame must fail");
    assert!(matches!(err, TransportError::ChecksumMismatch { .. }));
    assert_eq!(rx.invalid_frames_rejected, 1);
    assert_eq!(rx.packets_applied, 0);
}

#[test]
fn commander_4p_replicon_and_framed_sync_loop_converges() {
    let metrics = run_commander_4p_loop().expect("4p commander loop");
    assert_eq!(metrics.player_count, 4);
    assert!(metrics.replicon_frames_sent > 0);
    assert_eq!(
        metrics.replicon_frames_sent,
        metrics.replicon_frames_received
    );
    assert_eq!(metrics.replicated_priority_player, PlayerId(2));
    assert!(metrics.all_converged_zero_leaks);
    assert!(metrics.wire_bytes_sent > 0);
    assert!(metrics.frames_delivered >= 8);
}

#[test]
fn commander_per_seat_redaction_verifier_blocks_leaked_opponent_hand() {
    let mut pod =
        CommanderPodTransport::new("redact-test", 0x99, FaultConfig::clean()).expect("pod");
    let mut packets = pod.coordinator.emit_full_checkpoint().expect("checkpoint");
    let pkt = &mut packets[0]; // viewer seat 0
    pkt.views[1].own_hand = Some(vec!["SecretHand_1_Alpha".to_owned()]);
    let err = verify_commander_packet_redaction(&pod.authoritative_seats, 0, pkt)
        .expect_err("opponent hand leak must be rejected");
    assert!(matches!(
        err,
        TransportError::Sync(_) | TransportError::RedactionLeak { .. }
    ));
}

#[test]
fn commander_per_seat_clients_receive_only_their_own_hand_cards() {
    let mut pod =
        CommanderPodTransport::new("own-hand-test", 0x77, FaultConfig::clean()).expect("pod");
    let _ = pod.broadcast_checkpoint().expect("checkpoint");
    let _ = pod.recover_all_seats().expect("recover");

    for seat_idx in 0..4 {
        let client = &pod.clients[seat_idx];
        assert!(
            client
                .own_hand
                .iter()
                .any(|c| c == &format!("SecretHand_{seat_idx}_Alpha"))
        );
        for other in 0..4 {
            if other != seat_idx {
                assert!(
                    !client
                        .own_hand
                        .iter()
                        .any(|c| c == &format!("SecretHand_{other}_Alpha"))
                );
            }
            assert!(
                !client
                    .own_hand
                    .iter()
                    .any(|c| c == &format!("SecretLib_{other}_Top"))
            );
        }
    }
}

#[test]
fn pvpve_covert_raccoon_and_hands_stay_redacted_until_overt_reveal() {
    let mut pod = PvPvEPodTransport::new(0x5EED_0701).expect("pvpve pod");
    pod.covert_skim(20).expect("covert skim");
    for seat_idx in 0..4 {
        pod.coop_attack_boss(seat_idx, 15).expect("coop hit");
    }
    let _ = pod.broadcast_redacted_frames().expect("covert broadcast");

    // While covert, loyalists must see LoyalistOrUnproven for the betrayer and never SelfCovertRaccoon.
    for (seat_idx, &viewer_id) in FOUR_SEATS.iter().enumerate() {
        let frame = pod.clients[seat_idx]
            .observed_raid_frame
            .as_ref()
            .expect("raid frame delivered");
        assert!(frame.active_betrayer.is_none());
        let entry = frame
            .pvpve_view
            .seats
            .get(&pod.betrayer_seat)
            .expect("seat entry");
        if viewer_id == pod.betrayer_seat {
            assert!(matches!(
                entry,
                RedactedAllegianceView::SelfCovertRaccoon {
                    stolen_gold: 20,
                    ..
                }
            ));
        } else {
            assert!(matches!(
                entry,
                RedactedAllegianceView::LoyalistOrUnproven { .. }
            ));
        }
    }

    // Trigger overt betrayal and verify everyone now sees PublicOvertRaccoon.
    let _event = pod.reveal_overt_betrayal().expect("overt betrayal");
    let overt_digest = pod.broadcast_redacted_frames().expect("overt broadcast");
    for seat_idx in 0..4 {
        let frame = pod.clients[seat_idx]
            .observed_raid_frame
            .as_ref()
            .expect("overt frame");
        assert_eq!(frame.state_digest, overt_digest);
        assert_eq!(frame.active_betrayer, Some(pod.betrayer_seat));
        assert!(matches!(
            frame.pvpve_view.seats.get(&pod.betrayer_seat),
            Some(RedactedAllegianceView::PublicOvertRaccoon { .. })
        ));
    }
}

#[test]
fn pvpve_redaction_verifier_rejects_secret_token_in_wire_bytes() {
    let mut pod = PvPvEPodTransport::new(0x1234).expect("pvpve pod");
    let _ = pod.broadcast_redacted_frames().expect("broadcast");
    let loyalist_idx = (0..4)
        .find(|&i| FOUR_SEATS[i] != pod.betrayer_seat)
        .expect("loyalist seat");
    let payload = pod.clients[loyalist_idx]
        .observed_raid_frame
        .clone()
        .expect("loyalist frame");
    let fake_wire = b"prefix-raccoon-secret-leak-suffix";
    let err = verify_pvpve_frame_redaction(
        loyalist_idx,
        pod.betrayer_seat,
        false,
        "raccoon-secret-leak",
        fake_wire,
        &payload,
    )
    .expect_err("wire secret token must fail");
    assert!(matches!(err, TransportError::RedactionLeak { .. }));
}

#[test]
fn pvpve_4p_loop_conserves_economy_and_has_zero_leaks() {
    let metrics = run_pvpve_betrayal_4p_loop(0xA55A_1122).expect("pvpve loop");
    assert!(metrics.gold_stolen > 0);
    assert!(metrics.zero_hidden_info_leaks);
    assert!(metrics.economy_conserved);
    assert_eq!(metrics.frames_delivered, 12);
}

#[test]
fn reconnect_delta_catchup_achieves_exact_server_digest_parity() {
    let metrics = run_reconnect_catchup_scenario().expect("reconnect catch-up");
    assert_eq!(metrics.reconnected_seat, 2);
    assert!(metrics.disconnect_ack_seq >= 2);
    assert!(metrics.missed_lobby_events > 0);
    assert!(metrics.replayed_delta_ops >= 9);
    assert_eq!(metrics.server_checksum, metrics.client_checksum);
    assert!(metrics.exact_digest_parity);
}

#[test]
fn reconnect_rejects_bad_resume_token_fail_closed() {
    let mut pod =
        CommanderPodTransport::new("bad-token-test", 0x42, FaultConfig::clean()).expect("pod");
    let _ = pod.broadcast_checkpoint().expect("checkpoint");
    let _ = pod.recover_all_seats().expect("recover");
    let ack = pod.disconnect_seat(1).expect("disconnect seat 1");
    let err = pod
        .reconnect_seat(1, ack, "forged-token-0000")
        .expect_err("forged resume token must fail");
    assert!(matches!(
        err,
        TransportError::ReconnectRejected { seat_index: 1, .. }
    ));
}

#[test]
fn fault_injector_is_deterministic_per_seed() {
    let wire = encode_frame(&sample_ack_packet(0, 1, 0)).expect("encode");
    let mut a = FaultInjector::new(0x1337, FaultConfig::harsh());
    let mut b = FaultInjector::new(0x1337, FaultConfig::harsh());

    for _ in 0..40 {
        assert_eq!(a.inject(wire.clone()), b.inject(wire.clone()));
    }
    assert_eq!(a.flush(), b.flush());
    assert_eq!(a.stats(), b.stats());
    assert!(a.stats().dropped > 0);
    assert!(a.stats().duplicated > 0);
    assert!(a.stats().reordered > 0);
}

#[test]
fn single_seed_harsh_chaos_soak_recovers_with_zero_desync() {
    let metrics = run_chaos_soak_seed(0xC0DE_CAFE, FaultConfig::harsh(), 12)
        .expect("harsh chaos soak must converge");
    assert!(metrics.dropped_frames > 0);
    assert!(metrics.duplicated_frames > 0);
    assert!(metrics.reordered_frames > 0);
    assert!(metrics.duplicates_suppressed > 0);
    assert!(metrics.retransmits_sent > 0);
    assert!(metrics.converged_cleanly);
}

#[test]
fn multi_seed_chaos_soak_converges_across_all_seeds() {
    let summary = run_chaos_soak(&DEFAULT_SOAK_SEEDS, FaultConfig::moderate(), 8)
        .expect("multi-seed chaos soak");
    assert_eq!(summary.seeds_run, DEFAULT_SOAK_SEEDS.len());
    assert!(summary.all_seeds_converged);
    assert!(summary.total_dropped > 0);
    assert!(summary.total_duplicated > 0);
    assert!(summary.total_reordered > 0);
    assert!(summary.total_retransmits > 0);
    assert_eq!(summary.per_seed.len(), DEFAULT_SOAK_SEEDS.len());
}

#[test]
fn showcase_is_deterministic_and_json_roundtrips() {
    let first = run_net_transport_showcase();
    let second = run_net_transport_showcase();
    assert_eq!(first, second);
    assert!(first.all_invariants_passed);
    assert_eq!(first.protocol_version, PROTOCOL_VERSION);

    let json = run_net_transport_showcase_json().expect("showcase json");
    let decoded: NetTransportReport = serde_json::from_str(&json).expect("decode report");
    assert_eq!(decoded, first);
}
