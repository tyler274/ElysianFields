#![forbid(unsafe_code)]

use ef_net_transport::fault::MAX_REORDER_BUFFER_LEN;
use ef_net_transport::{
    FaultConfig, FaultInjector, FramedPacket, REPLAY_WINDOW_SIZE, ReorderReceiver, SeqRejectReason,
    SeqReplayValidator, SplitMix64, TransportPayload,
};

fn dummy_packet(seq: u64) -> FramedPacket {
    FramedPacket::new(
        0,
        seq,
        0,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: seq,
            state_digest: 0,
        },
    )
    .expect("construct dummy framed packet")
}

#[test]
fn g144_splitmix64_serde_transparent_and_fault_injector_conservation() {
    let rng = SplitMix64::new(0xDEAD_BEEF_1234_5678);
    let json = serde_json::to_string(&rng).expect("serialize");
    assert!(json.contains("\"state\""));
    let restored: SplitMix64 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(rng, restored);

    let mut clean = FaultInjector::new(42, FaultConfig::clean());
    for i in 0..10u8 {
        let out = clean.inject(vec![i]);
        assert_eq!(out, vec![vec![i]]);
    }
    assert!(clean.flush().is_empty());
    assert_eq!(clean.stats().injected_total, 10);
    assert_eq!(clean.stats().delivered_immediate, 10);
    assert_eq!(clean.stats().dropped, 0);

    let mut harsh = FaultInjector::new(99, FaultConfig::harsh());
    for i in 0..50u8 {
        let _ = harsh.inject(vec![i]);
    }
    let _ = harsh.flush();
    let st = harsh.stats();
    assert_eq!(st.injected_total, 50);
    assert_eq!(st.delivered_immediate + st.dropped + st.reordered, 50);
}

#[test]
fn g144_reorder_receiver_anti_starvation_and_reset_to_ack() {
    let mut rx = ReorderReceiver::new();
    // seq == 0 is unconditionally suppressed.
    assert!(!rx.ingest_packet(dummy_packet(0)));
    assert_eq!(rx.duplicates_suppressed, 1);

    // Fill reorder buffer past seq 1; excess speculative future frames fail closed.
    for seq in 2..(2 + MAX_REORDER_BUFFER_LEN as u64) {
        assert!(rx.ingest_packet(dummy_packet(seq)));
    }
    assert_eq!(rx.buffered_count(), MAX_REORDER_BUFFER_LEN);
    assert!(!rx.ingest_packet(dummy_packet(10_000)));
    assert_eq!(rx.invalid_frames_rejected, 1);

    // Missing seq 1 is still admitted so the gap closes without starving.
    assert!(rx.ingest_packet(dummy_packet(1)));
    let drained = rx.drain_ready();
    assert_eq!(drained.len(), 1 + MAX_REORDER_BUFFER_LEN);
    assert_eq!(
        rx.highest_contiguous_ack(),
        1 + MAX_REORDER_BUFFER_LEN as u64
    );

    // Resetting to ack drops stale buffered frames cleanly.
    assert!(rx.ingest_packet(dummy_packet(rx.next_expected_seq() + 5)));
    rx.reset_to_ack(rx.next_expected_seq() + 10);
    assert_eq!(rx.buffered_count(), 0);
}

#[test]
fn g144_replay_window_bounds_and_stale_rejection() {
    let mut v = SeqReplayValidator::new();
    assert_eq!(v.check_and_record(0), Err(SeqRejectReason::ZeroSequence));
    assert_eq!(v.check_and_record(10), Ok(()));
    assert_eq!(
        v.check_and_record(10),
        Err(SeqRejectReason::AlreadySeenReplay)
    );

    // Advance by exactly REPLAY_WINDOW_SIZE; previous highest (10) falls out of window.
    let jump = 10 + REPLAY_WINDOW_SIZE;
    assert_eq!(v.check_and_record(jump), Ok(()));
    assert_eq!(v.check_and_record(10), Err(SeqRejectReason::TooOldStale));
    // Oldest in-window seq (jump - 63) is still accepted once, then rejected on replay.
    let edge = jump - (REPLAY_WINDOW_SIZE - 1);
    assert_eq!(v.check_and_record(edge), Ok(()));
    assert_eq!(
        v.check_and_record(edge),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    assert_eq!(v.accepted_count, 3);
    assert_eq!(v.rejected_count, 4);
}
