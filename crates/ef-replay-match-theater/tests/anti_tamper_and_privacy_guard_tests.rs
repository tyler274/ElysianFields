//! Integration tests for replay match theater playback cursor bounds, constant-time
//! anti-tamper digest verification, and hidden-info / closed-decklist projection guard.

use ef_replay_match_theater::{
    PerspectiveMode, PlaybackCursor, THEATER_HEADER_LEN, TheaterGuardError, TheaterSeatRecord,
    clamp_scrub_index, constant_time_eq_bytes, constant_time_eq_u64, encode_signed_theater_payload,
    project_guarded_theater_seat, resolve_seek_index, verify_signed_theater_payload,
};

#[test]
fn playback_cursor_enforces_monotonic_timeline_and_safe_seek_scrub_rewind() {
    assert_eq!(
        PlaybackCursor::new(vec![], vec![]),
        Err(TheaterGuardError::EmptyTimeline)
    );
    assert_eq!(
        PlaybackCursor::new(vec![10, 20], vec![1]),
        Err(TheaterGuardError::TimelineLengthMismatch { ticks: 2, seqs: 1 })
    );
    assert_eq!(
        PlaybackCursor::new(vec![10, 9], vec![1, 2]),
        Err(TheaterGuardError::NonMonotonicTick {
            prev_tick: 10,
            got_tick: 9,
        })
    );
    assert_eq!(
        PlaybackCursor::new(vec![10, 10], vec![2, 2]),
        Err(TheaterGuardError::NonIncreasingSeq {
            prev_seq: 2,
            got_seq: 2,
        })
    );

    let mut cursor =
        PlaybackCursor::new(vec![100, 100, 250, 400], vec![1, 2, 3, 4]).expect("cursor");
    assert_eq!(cursor.frame_count(), 4);
    assert_eq!(cursor.current_idx(), 0);
    assert_eq!(cursor.current_tick(), 100);
    assert_eq!(cursor.current_seq(), 1);

    assert_eq!(cursor.step_forward(), Ok(1));
    assert_eq!(cursor.seek(3), Ok(3));
    assert_eq!(cursor.current_tick(), 400);
    assert_eq!(
        cursor.step_forward(),
        Err(TheaterGuardError::SeekOutOfBounds {
            target_idx: 4,
            frame_count: 4,
        })
    );
    assert_eq!(cursor.current_idx(), 3);

    // Extreme scrub deltas clamp cleanly without panic or overflow.
    assert_eq!(cursor.scrub(i64::MAX), 3);
    assert_eq!(cursor.scrub(i64::MIN), 0);
    assert_eq!(cursor.scrub(2), 2);
    assert_eq!(cursor.rewind(99), 0);

    assert_eq!(resolve_seek_index(0, 0), None);
    assert_eq!(clamp_scrub_index(-5, 0, 0), None);
    assert_eq!(resolve_seek_index(3, 4), Some(3));
    assert_eq!(resolve_seek_index(4, 4), None);
}

#[test]
fn anti_tamper_envelope_verifies_valid_payload_and_fails_closed_on_tampering() {
    let payload = b"commander-turn-1-canonical-transcript";
    let encoded = encode_signed_theater_payload(0x0003, payload);
    assert_eq!(encoded.len(), THEATER_HEADER_LEN + payload.len());

    let (flags, decoded) = verify_signed_theater_payload(&encoded).expect("valid envelope");
    assert_eq!(flags, 0x0003);
    assert_eq!(decoded, payload);

    // Truncated header rejected.
    assert_eq!(
        verify_signed_theater_payload(&encoded[..THEATER_HEADER_LEN - 1]),
        Err(TheaterGuardError::TruncatedHeader {
            actual_len: THEATER_HEADER_LEN - 1,
            min_len: THEATER_HEADER_LEN,
        })
    );

    // Bad magic rejected.
    let mut bad_magic = encoded.clone();
    bad_magic[0] ^= 0x01;
    assert_eq!(
        verify_signed_theater_payload(&bad_magic),
        Err(TheaterGuardError::BadHeaderMagic)
    );

    // Unsupported version rejected.
    let mut bad_ver = encoded.clone();
    bad_ver[4] = 9;
    assert_eq!(
        verify_signed_theater_payload(&bad_ver),
        Err(TheaterGuardError::UnsupportedVersion {
            expected: 1,
            got: 9,
        })
    );

    // Payload length mismatch rejected.
    let mut bad_len = encoded.clone();
    bad_len.push(b'!');
    assert_eq!(
        verify_signed_theater_payload(&bad_len),
        Err(TheaterGuardError::PayloadLengthMismatch {
            header_len: payload.len() as u64,
            actual_len: payload.len() + 1,
        })
    );

    // Single bit flip in payload rejected with non-leaking digest error.
    let mut flipped_body = encoded.clone();
    let last = flipped_body.len() - 1;
    flipped_body[last] ^= 0x80;
    assert_eq!(
        verify_signed_theater_payload(&flipped_body),
        Err(TheaterGuardError::DigestMismatch)
    );

    // Single bit flip in digest header rejected.
    let mut flipped_digest = encoded;
    flipped_digest[16] ^= 0x01;
    assert_eq!(
        verify_signed_theater_payload(&flipped_digest),
        Err(TheaterGuardError::DigestMismatch)
    );

    assert!(constant_time_eq_u64(42, 42));
    assert!(!constant_time_eq_u64(42, 43));
    assert!(constant_time_eq_bytes(b"abc", b"abc"));
    assert!(!constant_time_eq_bytes(b"abc", b"abd"));
    assert!(!constant_time_eq_bytes(b"ab", b"abc"));
}

#[test]
fn theater_projection_guard_isolates_hidden_zones_and_closed_decklists() {
    let record = TheaterSeatRecord {
        seat: 2,
        public_commanders: vec!["Public Commander".to_owned()],
        public_graveyard: vec!["Used Spell".to_owned()],
        hand: vec!["Private Removal".to_owned()],
        library: vec!["Top Library Card".to_owned()],
        decklist_closed: true,
        decklist: vec!["Closed Deck Tech".to_owned(), "Private Removal".to_owned()],
    };

    let spec = project_guarded_theater_seat(&record, PerspectiveMode::SpectatorPublic);
    assert_eq!(spec.visible_hand, None);
    assert_eq!(spec.visible_library, None);
    assert_eq!(spec.visible_decklist, None);
    assert!(!spec.exposes_private_card("Private Removal"));
    assert!(!spec.exposes_private_card("Top Library Card"));
    assert!(!spec.exposes_private_card("Closed Deck Tech"));

    let opp = project_guarded_theater_seat(&record, PerspectiveMode::Seat(0));
    assert_eq!(opp.visible_hand, None);
    assert_eq!(opp.visible_library, None);
    assert_eq!(opp.visible_decklist, None);

    let owner = project_guarded_theater_seat(&record, PerspectiveMode::Seat(2));
    assert!(owner.visible_hand.is_some());
    assert_eq!(owner.visible_library, None);
    assert!(owner.visible_decklist.is_some());
    assert!(!owner.exposes_private_card("Top Library Card"));

    let omni = project_guarded_theater_seat(&record, PerspectiveMode::Omniscient);
    assert!(omni.visible_hand.is_some());
    assert!(omni.visible_library.is_some());
    assert!(omni.visible_decklist.is_some());

    // Open decklists remain visible to spectators while hand and library stay redacted.
    let mut open_record = record;
    open_record.decklist_closed = false;
    let open_spec = project_guarded_theater_seat(&open_record, PerspectiveMode::SpectatorPublic);
    assert_eq!(open_spec.visible_hand, None);
    assert_eq!(open_spec.visible_library, None);
    assert!(open_spec.visible_decklist.is_some());
}
