#![forbid(unsafe_code)]

//! G144 QA suite verifying replay frame-sequence caps, chunk CRC/version
//! rejection, and Ante integrity conservation in `ef-replay-theater-format`.

use ef_replay_theater_format::{
    CommentarySpoilerMode, FrameGuardError, MAX_CHUNK_PAYLOAD_BYTES, REPLAY_CHUNK_CURRENT_VERSION,
    ReplayAnteOutcome, ReplayChunkError, ReplayChunkHeader, ReplayChunkSequenceTracker,
    ReplayFrameEnvelope, ReplayFrameGuard, build_ante_integrity_manifest,
    build_replay_chunk_header_pure, validate_chunk_step_pure,
};

#[test]
fn frame_guard_enforces_cap_monotonicity_and_no_mutation_on_reject() {
    assert_eq!(
        ReplayFrameGuard::new(0, 0, CommentarySpoilerMode::Scrub),
        Err(FrameGuardError::InvalidMaxFrames)
    );

    let mut guard = ReplayFrameGuard::new(2, 0, CommentarySpoilerMode::Scrub).expect("valid guard");
    let f1 = guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 100,
            active_seat: 0,
            commentary: Some("Turn 1 land drop".to_owned()),
        })
        .expect("f1 accepted");
    let digest_after_f1 = guard.stream_digest_hex();
    assert_eq!(f1.stream_digest_hex, digest_after_f1);

    // Duplicate seq and backward timestamp must fail without advancing state.
    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 120,
            active_seat: 0,
            commentary: None,
        }),
        Err(FrameGuardError::NonIncreasingFrameSeq { .. })
    ));
    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 99,
            active_seat: 0,
            commentary: None,
        }),
        Err(FrameGuardError::BackwardTimestamp { .. })
    ));
    assert_eq!(guard.accepted_count(), 1);
    assert_eq!(guard.stream_digest_hex(), digest_after_f1);

    // Second valid frame hits cap; third must fail closed.
    let _ = guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 100,
            active_seat: 1,
            commentary: None,
        })
        .expect("f2 accepted");
    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 3,
            timestamp_ms: 150,
            active_seat: 2,
            commentary: None,
        }),
        Err(FrameGuardError::FrameCountExceeded { max_frames: 2, .. })
    ));
}

#[test]
fn chunk_validation_and_ante_integrity_manifest_fail_closed() {
    let payload = b"replay-chunk-data";
    let hdr = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 10, payload)
        .expect("valid header");
    let tracker = validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), hdr, payload)
        .expect("valid step");
    assert_eq!(tracker.chunks_accepted, 1);

    assert_eq!(
        validate_chunk_step_pure(
            tracker,
            ReplayChunkHeader {
                magic: *b"NOPE",
                ..hdr
            },
            payload
        ),
        Err(ReplayChunkError::MagicMismatch)
    );
    assert!(matches!(
        validate_chunk_step_pure(
            tracker,
            ReplayChunkHeader {
                payload_len: MAX_CHUNK_PAYLOAD_BYTES + 1,
                sequence: 11,
                ..hdr
            },
            payload
        ),
        Err(ReplayChunkError::PayloadTooLarge { .. })
    ));
    assert!(matches!(
        validate_chunk_step_pure(
            tracker,
            ReplayChunkHeader {
                sequence: 11,
                crc32: hdr.crc32 ^ 1,
                ..hdr
            },
            payload
        ),
        Err(ReplayChunkError::ChecksumMismatch { .. })
    ));
    assert!(matches!(
        validate_chunk_step_pure(tracker, hdr, payload),
        Err(ReplayChunkError::SequenceNotMonotonic { .. })
    ));

    let outcomes = vec![ReplayAnteOutcome {
        seat_index: 0,
        wager_shard_delta: -5,
        raid_material_lost_units: 3,
        attempted_starter_losses: 99,
        attempted_design_losses: 42,
    }];
    let m1 = build_ante_integrity_manifest("rep-01", &outcomes);
    let m2 = build_ante_integrity_manifest("rep-01", &outcomes);
    assert_eq!(m1, m2);
    assert_eq!(m1.starters_lost, 0);
    assert_eq!(m1.designs_lost, 0);
    assert_eq!(m1.blocked_illegal_attempts, 141);
    assert!(m1.integrity_verified);
}
