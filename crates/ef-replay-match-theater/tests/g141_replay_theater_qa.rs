#![forbid(unsafe_code)]
//! Integration QA covering timeline scrub/rewind bounds, anti-tamper archive
//! integrity, hidden-zone spectator redaction, and deterministic replay digests
//! for `ef-replay-match-theater`.

use ef_replay_match_theater::{
    BoundedScrubCursor, PerspectiveMode, PlaybackCursor, ReplayAuthoritativeSeat,
    ReplayTheaterError, ScrubFowError, ScrubReplayFrame, ScrubSeatSnapshot, THEATER_HEADER_LEN,
    TheaterGuardError, build_replay_ante_integrity_header, clamp_scrub_index,
    encode_signed_theater_payload, project_frame_fow, project_replay_seat, resolve_seek_index,
    run_and_verify_commander_gauntlet, verify_commander_gauntlet_archive,
    verify_signed_theater_payload,
};

fn sample_scrub_frame() -> ScrubReplayFrame {
    let mk = |seat_index: u8| ScrubSeatSnapshot {
        seat_index,
        life: 40,
        hand_cards: vec![format!("SecretHandSeat{seat_index}")],
        public_permanents: vec![format!("PublicSolRingSeat{seat_index}")],
        library_count: 85,
    };
    ScrubReplayFrame {
        frame_index: 1,
        tick: 25,
        tokens_wiped: 0,
        stack_depth: 0,
        max_commander_damage: 0,
        game_won_by_seat: None,
        seats: [mk(0), mk(1), mk(2), mk(3)],
    }
}

#[test]
fn timeline_scrub_rewind_and_seek_bounds_never_overflow_or_escape() {
    assert_eq!(resolve_seek_index(0, 0), None);
    assert_eq!(resolve_seek_index(5, 5), None);
    assert_eq!(resolve_seek_index(usize::MAX, 5), None);
    assert_eq!(resolve_seek_index(4, 5), Some(4));

    assert_eq!(clamp_scrub_index(i64::MIN, 2, 0), None);
    assert_eq!(clamp_scrub_index(i64::MIN, 2, 5), Some(0));
    assert_eq!(clamp_scrub_index(i64::MAX, 2, 5), Some(4));
    assert_eq!(clamp_scrub_index(i64::MAX, usize::MAX, 5), Some(4));

    let mut cursor = PlaybackCursor::new(vec![10, 20, 30], vec![1, 2, 3]).expect("valid cursor");
    assert_eq!(cursor.scrub(i64::MAX), 2);
    assert_eq!(cursor.current_tick(), 30);
    assert_eq!(cursor.rewind(usize::MAX), 0);
    assert_eq!(cursor.current_tick(), 10);
    assert!(matches!(
        cursor.seek(3),
        Err(TheaterGuardError::SeekOutOfBounds {
            target_idx: 3,
            frame_count: 3,
        })
    ));
    assert_eq!(cursor.current_idx(), 0);
    assert_eq!(cursor.step_forward(), Ok(1));
    assert_eq!(cursor.step_forward(), Ok(2));
    assert!(matches!(
        cursor.step_forward(),
        Err(TheaterGuardError::SeekOutOfBounds { .. })
    ));

    let mut scrub = BoundedScrubCursor::new(4).expect("valid scrub cursor");
    assert_eq!(scrub.scrub_by(i64::MIN), 0);
    assert_eq!(scrub.scrub_by(i64::MAX), 3);
}

#[test]
fn signed_theater_archive_rejects_truncation_version_length_and_tamper() {
    let payload = b"efreplay-deterministic-payload";
    let archive = encode_signed_theater_payload(7, payload);
    let (flags, decoded) = verify_signed_theater_payload(&archive).expect("valid archive");
    assert_eq!(flags, 7);
    assert_eq!(decoded, payload);

    assert!(matches!(
        verify_signed_theater_payload(&archive[..THEATER_HEADER_LEN - 1]),
        Err(TheaterGuardError::TruncatedHeader { .. })
    ));

    let mut bad_magic = archive.clone();
    bad_magic[0] ^= 0xFF;
    assert_eq!(
        verify_signed_theater_payload(&bad_magic),
        Err(TheaterGuardError::BadHeaderMagic)
    );

    let mut bad_version = archive.clone();
    bad_version[4] = 9;
    assert!(matches!(
        verify_signed_theater_payload(&bad_version),
        Err(TheaterGuardError::UnsupportedVersion { .. })
    ));

    let mut bad_len = archive.clone();
    bad_len.push(0);
    assert!(matches!(
        verify_signed_theater_payload(&bad_len),
        Err(TheaterGuardError::PayloadLengthMismatch { .. })
    ));

    let mut tampered = archive;
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    assert_eq!(
        verify_signed_theater_payload(&tampered),
        Err(TheaterGuardError::DigestMismatch)
    );
}

#[test]
fn replay_hidden_zone_redaction_and_ante_integrity_hold() {
    let frame = sample_scrub_frame();
    assert!(matches!(
        project_frame_fow(&frame, PerspectiveMode::Omniscient, false),
        Err(ScrubFowError::OmniscientDisallowedWhileLive)
    ));
    let spectator =
        project_frame_fow(&frame, PerspectiveMode::SpectatorPublic, false).expect("spectator ok");
    assert!(
        spectator
            .seats
            .iter()
            .all(|s| s.visible_hand_cards.is_empty())
    );

    let auth_seat = ReplayAuthoritativeSeat {
        seat: 1,
        public_cards: vec!["Sol Ring".to_owned()],
        hand_cards: vec!["CANARY_HAND_1".to_owned()],
        library_order: vec!["CANARY_LIB_1".to_owned()],
        face_down_cards: vec!["CANARY_EXILE_1".to_owned()],
        private_decklist: vec!["CANARY_DECK_1".to_owned()],
    };
    let canaries = [
        "CANARY_HAND_1",
        "CANARY_LIB_1",
        "CANARY_EXILE_1",
        "CANARY_DECK_1",
    ];
    let spec_view = project_replay_seat(&auth_seat, None, false);
    assert!(!spec_view.leaks_any_canary(&canaries));
    assert!(spec_view.hidden_redacted);
    assert!(spec_view.decklist_redacted);

    let other_seat_view = project_replay_seat(&auth_seat, Some(0), false);
    assert!(!other_seat_view.leaks_any_canary(&canaries));

    let self_view = project_replay_seat(&auth_seat, Some(1), false);
    assert_eq!(self_view.hand_cards, vec!["CANARY_HAND_1".to_owned()]);
    assert!(!self_view.hidden_redacted);
    assert!(!self_view.decklist_redacted);

    let ante = build_replay_ante_integrity_header(true, 4, 12, 3, 5, 2);
    assert_eq!(ante.starters_remaining, 4);
    assert_eq!(ante.starters_lost, 0);
    assert_eq!(ante.designs_remaining, 12);
    assert_eq!(ante.designs_lost, 0);
    assert_eq!(ante.blocked_illegal_attempts, 8);
    assert!(ante.integrity_verified);
}

#[test]
fn commander_gauntlet_replay_digests_are_deterministic_and_tamper_evident() {
    let run_a =
        run_and_verify_commander_gauntlet(0xCAFE_BABE, "qa-determinism", 8, &[], 2).expect("run a");
    let run_b =
        run_and_verify_commander_gauntlet(0xCAFE_BABE, "qa-determinism", 8, &[], 2).expect("run b");
    assert_eq!(run_a.jsonl, run_b.jsonl);
    assert_eq!(
        run_a.integrity.recorded_final_digest,
        run_b.integrity.recorded_final_digest
    );

    let (proof, audit) =
        verify_commander_gauntlet_archive(&run_a.jsonl, run_a.integrity.recorded_final_digest, 2)
            .expect("verify ok");
    assert!(proof.matches_bit_identically);
    assert!(audit.is_clean());

    let err = verify_commander_gauntlet_archive(
        &run_a.jsonl,
        run_a.integrity.recorded_final_digest ^ 1,
        2,
    )
    .expect_err("flipped digest must fail closed");
    assert!(matches!(err, ReplayTheaterError::DigestMismatch { .. }));
}
