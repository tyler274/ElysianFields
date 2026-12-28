//! Targeted QA regression tests for Replay Theater seek/step/bookmark bounds,
//! hidden-info redaction under spectator view, malformed/tampered replay rejection,
//! and deterministic digest parity.
#![forbid(unsafe_code)]

use ef_mtg_corpus::MultiplayerFormat;
use ef_replay_theater_format::{
    ClosedDecklistSeatSnapshot, CommentarySpoilerMode, FrameGuardError,
    REPLAY_CHUNK_CURRENT_VERSION, REPLAY_MAGIC, ReplayArchiveBuilder, ReplayArchiveV1,
    ReplayChunkError, ReplayChunkHeader, ReplayChunkSequenceTracker, ReplayDelta, ReplayDeltaKind,
    ReplayFrameEnvelope, ReplayFrameGuard, ReplayScrubber, ReplaySeat, ReplayState,
    ReplayTheaterError, ReplayViewScope, SeatState, build_replay_chunk_header_pure,
    crc32_ieee_pure, project_closed_decklist_seat, redact_state, run_replay_theater_showcase,
    validate_chunk_step_pure, verify_all_ticks_seek_parity, verify_no_hidden_leak,
};

#[test]
fn replay_chunk_crc_version_and_frame_sequence_reject_tampering() {
    assert_eq!(crc32_ieee_pure(b"123456789"), 0xCBF4_3926);

    let payload = b"EF-REPLAY-CHUNK-PAYLOAD";
    let hdr = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 1, payload)
        .expect("valid header");
    let t1 = validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), hdr, payload)
        .expect("accept chunk 1");
    assert_eq!(t1.chunks_accepted, 1);

    // Wrong magic, version, length, non-monotonic sequence, and flipped byte all fail closed.
    let bad_magic = ReplayChunkHeader {
        magic: *b"XXXX",
        sequence: 2,
        ..hdr
    };
    assert_eq!(
        validate_chunk_step_pure(t1, bad_magic, payload),
        Err(ReplayChunkError::MagicMismatch)
    );
    let bad_ver = ReplayChunkHeader {
        version: u16::MAX,
        sequence: 2,
        ..hdr
    };
    assert!(matches!(
        validate_chunk_step_pure(t1, bad_ver, payload),
        Err(ReplayChunkError::VersionOutOfBounds { .. })
    ));
    let bad_len = ReplayChunkHeader {
        payload_len: payload.len() as u32 + 1,
        sequence: 2,
        ..hdr
    };
    assert!(matches!(
        validate_chunk_step_pure(t1, bad_len, payload),
        Err(ReplayChunkError::PayloadLengthMismatch { .. })
    ));
    let dup_seq = ReplayChunkHeader {
        magic: REPLAY_MAGIC,
        sequence: 1,
        ..hdr
    };
    assert!(matches!(
        validate_chunk_step_pure(t1, dup_seq, payload),
        Err(ReplayChunkError::SequenceNotMonotonic {
            last_seq: 1,
            got_seq: 1
        })
    ));
    let mut corrupted = *payload;
    corrupted[0] ^= 0x01;
    let next_hdr = ReplayChunkHeader { sequence: 2, ..hdr };
    assert!(matches!(
        validate_chunk_step_pure(t1, next_hdr, &corrupted),
        Err(ReplayChunkError::ChecksumMismatch { .. })
    ));

    // Frame guard enforces zero limit, strict seq, non-decreasing ts, and Book 1-4B spoiler block.
    assert!(matches!(
        ReplayFrameGuard::new(0, 1, CommentarySpoilerMode::Scrub),
        Err(FrameGuardError::InvalidMaxFrames)
    ));
    let gated = format!("{}{}", "ni", "hilux");
    let mut block_guard =
        ReplayFrameGuard::new(2, 2, CommentarySpoilerMode::Block).expect("block guard");
    let err = block_guard.push_frame(&ReplayFrameEnvelope {
        frame_seq: 1,
        timestamp_ms: 100,
        active_seat: 0,
        commentary: Some(format!("Spoiler mention: {gated}")),
    });
    assert!(matches!(
        err,
        Err(FrameGuardError::SpoilerBlocked { book_index: 2 })
    ));
    assert_eq!(block_guard.accepted_count(), 0);

    let f1 = block_guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 100,
            active_seat: 0,
            commentary: Some("Clean play".to_owned()),
        })
        .expect("accept clean frame");
    assert!(matches!(
        block_guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 120,
            active_seat: 0,
            commentary: None,
        }),
        Err(FrameGuardError::NonIncreasingFrameSeq { .. })
    ));
    assert!(matches!(
        block_guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 99,
            active_seat: 0,
            commentary: None,
        }),
        Err(FrameGuardError::BackwardTimestamp { .. })
    ));
    let _f2 = block_guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 150,
            active_seat: 1,
            commentary: None,
        })
        .expect("accept frame 2");
    assert!(matches!(
        block_guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 3,
            timestamp_ms: 200,
            active_seat: 2,
            commentary: None,
        }),
        Err(FrameGuardError::FrameCountExceeded {
            attempted: 3,
            max_frames: 2
        })
    ));
    assert_eq!(f1.stream_digest_hex.len(), 16);
}

#[test]
fn closed_decklist_spectator_redaction_and_judge_gate_hold() {
    let snap = ClosedDecklistSeatSnapshot {
        seat_id: 1,
        public_commanders: vec!["Public Commander".to_owned()],
        public_graveyard: vec!["Spent Spell".to_owned()],
        hand: vec!["SecretHandCard".to_owned()],
        library_order: vec!["SecretTopDeck".to_owned()],
        decklist_closed: true,
        decklist_cards: vec!["SecretDeckEntry".to_owned()],
    };

    let spec = project_closed_decklist_seat(&snap, ReplayViewScope::BroadcastSpectator, false)
        .expect("spectator view");
    assert!(!spec.exposes_private_card("SecretHandCard"));
    assert!(!spec.exposes_private_card("SecretTopDeck"));
    assert!(!spec.exposes_private_card("SecretDeckEntry"));
    assert_eq!(spec.hand_count, 1);
    assert_eq!(spec.library_count, 1);
    assert_eq!(spec.decklist_size, 1);

    let rival = project_closed_decklist_seat(&snap, ReplayViewScope::Seat(0), false)
        .expect("rival seat view");
    assert!(!rival.exposes_private_card("SecretHandCard"));
    assert!(!rival.exposes_private_card("SecretTopDeck"));
    assert!(!rival.exposes_private_card("SecretDeckEntry"));

    let owner = project_closed_decklist_seat(&snap, ReplayViewScope::Seat(1), false)
        .expect("owner seat view");
    assert!(owner.exposes_private_card("SecretHandCard"));
    assert!(owner.exposes_private_card("SecretDeckEntry"));
    assert!(!owner.exposes_private_card("SecretTopDeck"));

    assert!(matches!(
        project_closed_decklist_seat(&snap, ReplayViewScope::PostGameJudge, false),
        Err(FrameGuardError::JudgeViewBeforeMatchEnd)
    ));
    let judge = project_closed_decklist_seat(&snap, ReplayViewScope::PostGameJudge, true)
        .expect("post-game judge view");
    assert!(judge.exposes_private_card("SecretHandCard"));
    assert!(judge.exposes_private_card("SecretTopDeck"));
    assert!(judge.exposes_private_card("SecretDeckEntry"));
}

fn build_test_archive() -> ReplayArchiveV1 {
    let seats: Vec<ReplaySeat> = (0..4u8)
        .map(|seat_id| ReplaySeat {
            seat_id,
            display_name: format!("Player {seat_id}"),
            commander_name: Some(format!("Commander {seat_id}")),
            team_id: None,
        })
        .collect();
    let initial_seats: Vec<SeatState> = (0..4u8)
        .map(|seat_id| SeatState {
            seat_id,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec![format!("HiddenHand_{seat_id}")],
            library: vec![
                format!("SecretLib_{seat_id}_0"),
                format!("SecretLib_{seat_id}_1"),
            ],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec![format!("HiddenExile_{seat_id}")],
            command_zone: vec![format!("Commander {seat_id}")],
            eliminated: false,
        })
        .collect();
    let initial_state = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "start".to_owned(),
        stack: vec![],
        seats: initial_seats,
        music_state_hint: None,
        camera_shot: None,
        win_prob_bps: Vec::new(),
    };

    let mut builder = ReplayArchiveBuilder::new(
        "qa-g142-replay",
        MultiplayerFormat::FreeForAllCommander,
        42,
        2,
        seats,
        initial_state,
    )
    .expect("builder init");

    for idx in 1..=6u64 {
        let seat_id = ((idx - 1) % 4) as u8;
        builder
            .push_delta(ReplayDelta {
                tick: idx * 10,
                seq: idx,
                actor_seat: seat_id,
                ops: vec![ReplayDeltaKind::LifeChange {
                    seat_id: (seat_id + 1) % 4,
                    delta: -1,
                }],
            })
            .expect("push delta");
    }

    builder.build().expect("build archive")
}

#[test]
fn replay_scrubber_seek_parity_bounds_and_showcase_digest_determinism() {
    let report_a = run_replay_theater_showcase();
    let report_b = run_replay_theater_showcase();
    assert_eq!(report_a, report_b);

    let archive = build_test_archive();
    let parity = verify_all_ticks_seek_parity(&archive).expect("seek parity");
    assert!(parity.all_exact_matches);

    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");
    let frame_count = archive.deltas.len();
    assert!(matches!(
        scrubber.seek_frame(frame_count + 10),
        Err(ReplayTheaterError::FrameIndexOutOfRange { .. })
    ));

    let last_idx = frame_count - 1;
    let end = scrubber.seek_frame(last_idx).expect("seek to end");
    let stepped_back = scrubber.step_backward(last_idx).expect("step back");
    assert_eq!(stepped_back.state.tick, archive.deltas[0].tick);
    let stepped_fwd = scrubber.step_forward(last_idx).expect("step forward");
    assert_eq!(stepped_fwd.state, end.state);

    let redacted = redact_state(
        &end.state,
        &archive.seats,
        ReplayViewScope::BroadcastSpectator,
        false,
    )
    .expect("redact spectator view");
    assert!(verify_no_hidden_leak(&redacted, &end.state).is_ok());
}
