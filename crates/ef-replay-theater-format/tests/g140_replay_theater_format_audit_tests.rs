#![forbid(unsafe_code)]

use ef_replay_theater_format::{
    MAX_CHUNK_PAYLOAD_BYTES, REPLAY_CHUNK_CURRENT_VERSION, ReplayChunkError, ReplayChunkHeader,
    ReplayChunkSequenceTracker, ReplaySeat, ReplayState, ReplayTheaterError, ReplayViewScope,
    SeatState, build_replay_chunk_header_pure, crc32_ieee_pure, redact_state,
    validate_chunk_step_pure, verify_no_hidden_leak,
};
use ef_spectator_broadcast_ui::SpectatorOverlayMode;

fn sample_seat_meta() -> Vec<ReplaySeat> {
    vec![
        ReplaySeat {
            seat_id: 0,
            display_name: "Alice".to_owned(),
            commander_name: Some("Cmdr A".to_owned()),
            team_id: None,
        },
        ReplaySeat {
            seat_id: 1,
            display_name: "Bob".to_owned(),
            commander_name: Some("Cmdr B".to_owned()),
            team_id: None,
        },
    ]
}

fn sample_state() -> ReplayState {
    ReplayState {
        tick: 10,
        seq: 1,
        active_seat: 0,
        turn_number: 1,
        phase_label: "Main1".to_owned(),
        stack: Vec::new(),
        seats: vec![
            SeatState {
                seat_id: 0,
                life: 40,
                commander_damage_taken: 0,
                poison: 0,
                eliminated: false,
                battlefield: vec!["Plains".to_owned()],
                graveyard: Vec::new(),
                exile_face_up: Vec::new(),
                command_zone: vec!["Cmdr A".to_owned()],
                hand: vec!["OwnSecretCard".to_owned()],
                library: vec!["TopLibSecret".to_owned(), String::new()],
                exile_face_down: vec!["OwnExileSecret".to_owned()],
            },
            SeatState {
                seat_id: 1,
                life: 40,
                commander_damage_taken: 0,
                poison: 0,
                eliminated: false,
                battlefield: vec!["Island".to_owned()],
                graveyard: Vec::new(),
                exile_face_up: Vec::new(),
                command_zone: vec!["Cmdr B".to_owned()],
                hand: vec!["OppSecretCard".to_owned(), String::new()],
                library: vec!["OppTopLibSecret".to_owned()],
                exile_face_down: vec!["OppExileSecret".to_owned()],
            },
        ],
        win_prob_bps: vec![5_000, 5_000],
        camera_shot: None,
        music_state_hint: None,
    }
}

#[test]
fn redaction_enforces_scope_blocks_pre_conclusion_judge_and_ignores_empty_cards() {
    let meta = sample_seat_meta();
    let state = sample_state();

    // Post-game judge view is blocked before match concludes.
    assert!(matches!(
        redact_state(&state, &meta, ReplayViewScope::PostGameJudge, false),
        Err(ReplayTheaterError::ForbiddenRedactionLeak { .. })
    ));

    // Invalid seat fails closed.
    assert!(matches!(
        redact_state(&state, &meta, ReplayViewScope::Seat(9), false),
        Err(ReplayTheaterError::InvalidSeatId {
            seat_id: 9,
            seat_count: 2,
        })
    ));

    // Spectator sees zero private zones and broadcast overlay stays redacted.
    let spec = redact_state(&state, &meta, ReplayViewScope::BroadcastSpectator, false)
        .expect("spectator frame");
    assert!(!spec.has_any_revealed_hand());
    assert!(!spec.has_any_revealed_library());
    verify_no_hidden_leak(&spec, &state).expect("spectator leak check");
    let broadcast = spec
        .to_broadcast_frame(&meta, 2, SpectatorOverlayMode::DelayRedacted, None)
        .expect("broadcast frame");
    assert!(broadcast.seats.iter().all(|s| s.revealed_hand.is_none()));

    // Seat(0) sees own hand/exile, never libraries or Seat(1) secrets; empty card entries do not false-positive.
    let seat0 = redact_state(&state, &meta, ReplayViewScope::Seat(0), false).expect("seat 0 frame");
    assert!(seat0.exposes_in_private_zone("OwnSecretCard"));
    assert!(seat0.exposes_in_private_zone("OwnExileSecret"));
    assert!(!seat0.exposes_in_private_zone("TopLibSecret"));
    assert!(!seat0.exposes_in_private_zone("OppSecretCard"));
    assert!(!seat0.exposes_in_private_zone("OppExileSecret"));
    verify_no_hidden_leak(&seat0, &state).expect("seat 0 leak check must ignore empty card names");

    // Post-game judge view unlocks once match concludes.
    let judge = redact_state(&state, &meta, ReplayViewScope::PostGameJudge, true)
        .expect("post-game judge frame");
    assert!(judge.has_any_revealed_library());
    assert!(judge.exposes_in_private_zone("OppTopLibSecret"));
}

#[test]
fn chunk_header_crc32_version_cap_and_monotonic_sequence_fail_closed() {
    assert_eq!(crc32_ieee_pure(b"123456789"), 0xCBF4_3926);

    let payload = b"replay-delta-bytes";
    let hdr = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 1, payload)
        .expect("valid header");
    let t1 = validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), hdr, payload)
        .expect("accept seq 1");
    assert!(t1.has_seen_chunk);
    assert_eq!(t1.last_sequence, 1);
    assert_eq!(t1.chunks_accepted, 1);
    assert_eq!(t1.total_payload_bytes, payload.len() as u64);

    // Non-monotonic sequence rejected without mutating tracker.
    assert_eq!(
        validate_chunk_step_pure(t1, hdr, payload),
        Err(ReplayChunkError::SequenceNotMonotonic {
            last_seq: 1,
            got_seq: 1,
        })
    );

    // Bad version rejected.
    assert!(matches!(
        build_replay_chunk_header_pure(u16::MAX, 2, payload),
        Err(ReplayChunkError::VersionOutOfBounds { .. })
    ));

    // Oversized payload length rejected.
    let too_big = ReplayChunkHeader {
        sequence: 2,
        payload_len: MAX_CHUNK_PAYLOAD_BYTES + 1,
        ..hdr
    };
    assert_eq!(
        validate_chunk_step_pure(t1, too_big, payload),
        Err(ReplayChunkError::PayloadTooLarge {
            len: MAX_CHUNK_PAYLOAD_BYTES + 1,
            max: MAX_CHUNK_PAYLOAD_BYTES,
        })
    );

    // Corrupted payload rejected by CRC-32.
    let bad_payload = b"replay-delta-byteX";
    let next_hdr = ReplayChunkHeader { sequence: 2, ..hdr };
    assert!(matches!(
        validate_chunk_step_pure(t1, next_hdr, bad_payload),
        Err(ReplayChunkError::ChecksumMismatch { .. })
    ));
}
