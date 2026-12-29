//! Integration QA for `ef-replay-match-theater`: bounded scrub cursors and
//! monotonic timelines, strict per-seat Fog-of-War isolation, constant-time
//! anti-tamper envelope verification, and deterministic showcase/bookmark digests.

#![forbid(unsafe_code)]

use ef_replay_match_theater::{
    AutoBookmarkKind, BOOKMARK_DEEP_STACK_THRESHOLD, BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD,
    BOOKMARK_TOKEN_WIPE_THRESHOLD, BoundedScrubCursor, PerspectiveMode, PlaybackCursor,
    ScrubFowError, ScrubReplayFrame, ScrubSeatSnapshot, THEATER_HEADER_LEN, TheaterGuardError,
    clamp_scrub_index, collect_auto_bookmarks, constant_time_eq_bytes, constant_time_eq_u64,
    encode_signed_theater_payload, project_frame_fow, resolve_seek_index,
    showcase_replay_match_theater, showcase_replay_match_theater_json,
    verify_signed_theater_payload,
};

fn make_frame(
    frame_index: usize,
    tick: u64,
    tokens_wiped: u32,
    stack_depth: u32,
    max_commander_damage: u32,
    game_won_by_seat: Option<u8>,
) -> ScrubReplayFrame {
    let seat = |seat_index: u8| ScrubSeatSnapshot {
        seat_index,
        life: 40,
        hand_cards: vec![format!("Seat{seat_index}HiddenCard")],
        public_permanents: vec![format!("Seat{seat_index}CommandTower")],
        library_count: 80,
    };
    ScrubReplayFrame {
        frame_index,
        tick,
        tokens_wiped,
        stack_depth,
        max_commander_damage,
        game_won_by_seat,
        seats: [seat(0), seat(1), seat(2), seat(3)],
    }
}

#[test]
fn scrub_cursors_enforce_monotonic_timelines_and_safe_clamping() {
    assert!(matches!(
        BoundedScrubCursor::new(0),
        Err(ScrubFowError::EmptyTimeline)
    ));
    let mut bounded = BoundedScrubCursor::new(6).expect("valid bounded cursor");
    assert_eq!(bounded.current_index(), 0);
    assert_eq!(bounded.step_backward(), 0);
    assert_eq!(bounded.seek(4), Ok(4));
    assert_eq!(bounded.scrub_by(i64::MAX), 5);
    assert_eq!(bounded.scrub_by(i64::MIN), 0);
    assert!(matches!(
        bounded.seek(6),
        Err(ScrubFowError::SeekOutOfBounds {
            target: 6,
            frame_count: 6,
        })
    ));

    // PlaybackCursor enforces non-decreasing ticks and strictly increasing seqs.
    assert_eq!(
        PlaybackCursor::new(vec![], vec![]),
        Err(TheaterGuardError::EmptyTimeline)
    );
    assert_eq!(
        PlaybackCursor::new(vec![10, 9], vec![1, 2]),
        Err(TheaterGuardError::NonMonotonicTick {
            prev_tick: 10,
            got_tick: 9,
        })
    );
    assert_eq!(
        PlaybackCursor::new(vec![10, 10], vec![5, 5]),
        Err(TheaterGuardError::NonIncreasingSeq {
            prev_seq: 5,
            got_seq: 5,
        })
    );

    let mut cursor =
        PlaybackCursor::new(vec![100, 100, 200, 350], vec![1, 2, 3, 4]).expect("playback cursor");
    assert_eq!(cursor.step_forward(), Ok(1));
    assert_eq!(cursor.seek(3), Ok(3));
    assert_eq!(cursor.scrub(i64::MAX), 3);
    assert_eq!(cursor.scrub(i64::MIN), 0);
    assert_eq!(cursor.rewind(999), 0);
    assert_eq!(resolve_seek_index(3, 4), Some(3));
    assert_eq!(resolve_seek_index(4, 4), None);
    assert_eq!(clamp_scrub_index(-5, 0, 0), None);
}

#[test]
fn fow_perspectives_isolate_private_hands_and_gate_omniscient_mode() {
    let frame = make_frame(1, 50, 0, 0, 0, None);

    // Live match strictly blocks Omniscient mode and invalid seats.
    assert!(matches!(
        project_frame_fow(&frame, PerspectiveMode::Omniscient, false),
        Err(ScrubFowError::OmniscientDisallowedWhileLive)
    ));
    assert!(matches!(
        project_frame_fow(&frame, PerspectiveMode::Seat(4), false),
        Err(ScrubFowError::InvalidSeat { seat: 4 })
    ));

    // Spectator view exposes zero private hands and carries a deterministic non-zero digest.
    let spec_a = project_frame_fow(&frame, PerspectiveMode::SpectatorPublic, false)
        .expect("spectator allowed");
    let spec_b = project_frame_fow(&frame, PerspectiveMode::SpectatorPublic, false)
        .expect("spectator repeat");
    assert_eq!(spec_a.digest, spec_b.digest);
    assert_ne!(spec_a.digest, 0);
    assert!(spec_a.seats.iter().all(|s| s.visible_hand_cards.is_empty()));

    // Every seat view reveals strictly its own hand and zero opponent hands.
    for owner in 0..4_u8 {
        let view = project_frame_fow(&frame, PerspectiveMode::Seat(owner), false)
            .expect("seat projection");
        for seat in 0..4_u8 {
            if seat == owner {
                assert_eq!(
                    view.seats[seat as usize].visible_hand_cards,
                    vec![format!("Seat{owner}HiddenCard")]
                );
            } else {
                assert!(view.seats[seat as usize].visible_hand_cards.is_empty());
            }
        }
    }

    // Finalized replay unlocks Omniscient visibility across all 4 seats.
    let omni =
        project_frame_fow(&frame, PerspectiveMode::Omniscient, true).expect("finalized omniscient");
    assert!(omni.seats.iter().all(|s| s.visible_hand_cards.len() == 1));
}

#[test]
fn anti_tamper_envelope_auto_bookmarks_and_showcase_digest_hold() {
    let payload = b"commander-match-replay-frame-001";
    let envelope = encode_signed_theater_payload(0x0007, payload);
    assert_eq!(envelope.len(), THEATER_HEADER_LEN + payload.len());

    let (flags, decoded) = verify_signed_theater_payload(&envelope).expect("valid envelope");
    assert_eq!(flags, 0x0007);
    assert_eq!(decoded, payload);

    // Constant-time comparisons match exact equality.
    assert!(constant_time_eq_bytes(payload, decoded));
    assert!(!constant_time_eq_bytes(payload, b"different"));
    assert!(constant_time_eq_u64(0x1234_5678, 0x1234_5678));
    assert!(!constant_time_eq_u64(0x1234_5678, 0x1234_5679));

    // Bit-flip, truncation, and bad header magic all fail closed.
    let mut flipped = envelope.clone();
    let tail = flipped.len() - 1;
    flipped[tail] ^= 0x01;
    assert!(verify_signed_theater_payload(&flipped).is_err());
    assert!(matches!(
        verify_signed_theater_payload(&envelope[..THEATER_HEADER_LEN - 1]),
        Err(TheaterGuardError::TruncatedHeader { .. })
    ));
    let mut bad_magic = envelope;
    bad_magic[0] ^= 0xFF;
    assert_eq!(
        verify_signed_theater_payload(&bad_magic),
        Err(TheaterGuardError::BadHeaderMagic)
    );

    // Auto-bookmarks fire strictly at exact thresholds.
    let frames = vec![
        make_frame(
            0,
            10,
            BOOKMARK_TOKEN_WIPE_THRESHOLD - 1,
            BOOKMARK_DEEP_STACK_THRESHOLD - 1,
            BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD - 1,
            None,
        ),
        make_frame(1, 20, BOOKMARK_TOKEN_WIPE_THRESHOLD, 0, 0, None),
        make_frame(2, 30, 0, BOOKMARK_DEEP_STACK_THRESHOLD, 0, None),
        make_frame(3, 40, 0, 0, BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD, Some(1)),
    ];
    let kinds: Vec<(usize, AutoBookmarkKind)> = collect_auto_bookmarks(&frames)
        .into_iter()
        .map(|b| (b.frame_index, b.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (1, AutoBookmarkKind::TokenWipe),
            (2, AutoBookmarkKind::DeepStack),
            (3, AutoBookmarkKind::LethalCommanderDamage),
            (3, AutoBookmarkKind::GameWin),
        ]
    );

    // Showcase is deterministic and pure ASCII.
    let first = showcase_replay_match_theater();
    let second = showcase_replay_match_theater();
    assert_eq!(first, second);
    let json = showcase_replay_match_theater_json();
    assert!(json.is_ascii() && !json.is_empty());
}
