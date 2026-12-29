//! Regression QA suite for `ef-replay-match-theater` covering Book 1-4B spoiler
//! scrubbing (including Unicode confusables and bidi flip), Ante header integrity,
//! constant-time anti-tamper archive checks, and perspective redaction matrix.

#![forbid(unsafe_code)]

use ef_replay_match_theater::{
    HighlightKind, MAX_BOOKMARK_LABEL_LEN, PerspectiveMode, PlaybackCursor, REPLAY_BOOK_5A_INDEX,
    REPLAY_BOOKMARK_SPOILER_MARKER, REPLAY_POD_SEATS, ReplayAuthoritativeSeat, TheaterGuardError,
    TheaterSeatRecord, build_commander_replay_bookmark_bundle, build_replay_ante_integrity_header,
    constant_time_eq_bytes, constant_time_eq_u64, encode_signed_theater_payload,
    project_guarded_theater_seat, scrub_replay_bookmark_label, showcase_replay_match_theater,
    theater_perspective_exposure, verify_signed_theater_payload,
};

#[test]
fn bookmark_spoiler_scrub_blocks_homoglyphs_bidi_and_truncates_ascii() {
    let plain = concat!("ni", "hilux");
    let leet = format!("n1h1{}", "lux");
    let cyrillic = "\u{043F}\u{0456}\u{04BB}\u{0456}\u{04CF}\u{0438}\u{0445}";
    let fullwidth = "\u{FF4E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}";
    let zwsp = format!("n\u{200B}i\u{200C}h\u{200D}i{}", "lux");
    let bidi_rev = format!("\u{202E}{}", "xulihin");

    for payload in [
        plain,
        leet.as_str(),
        cyrillic,
        fullwidth,
        zwsp.as_str(),
        bidi_rev.as_str(),
    ] {
        let (scrubbed, redacted) = scrub_replay_bookmark_label(payload, REPLAY_BOOK_5A_INDEX - 1);
        assert!(redacted, "expected redaction for obfuscated token");
        assert_eq!(scrubbed, REPLAY_BOOKMARK_SPOILER_MARKER);
        assert!(scrubbed.is_ascii());
    }

    let (_post_reveal, redacted_post) = scrub_replay_bookmark_label(plain, REPLAY_BOOK_5A_INDEX);
    assert!(!redacted_post);

    let long_input = format!("Turn\n1\t{}", "A".repeat(MAX_BOOKMARK_LABEL_LEN + 40));
    let (cleaned, redacted_clean) = scrub_replay_bookmark_label(&long_input, 0);
    assert!(!redacted_clean);
    assert_eq!(cleaned.len(), MAX_BOOKMARK_LABEL_LEN);
    assert!(cleaned.is_ascii());
    assert!(!cleaned.chars().any(|c| c.is_ascii_control()));
}

#[test]
fn replay_ante_header_and_archive_constant_time_guards() {
    let header = build_replay_ante_integrity_header(true, 4, 12, u32::MAX, 10, 3);
    assert_eq!(header.starters_remaining, 4);
    assert_eq!(header.starters_lost, 0);
    assert_eq!(header.designs_remaining, 12);
    assert_eq!(header.designs_lost, 0);
    assert_eq!(header.blocked_illegal_attempts, u32::MAX);
    assert!(header.integrity_verified);

    assert!(constant_time_eq_u64(0x1234_5678, 0x1234_5678));
    assert!(!constant_time_eq_u64(0x1234_5678, 0x1234_5679));
    assert!(constant_time_eq_bytes(b"efmt", b"efmt"));
    assert!(!constant_time_eq_bytes(b"efmt", b"efm"));
    assert!(!constant_time_eq_bytes(b"efmt", b"efmX"));

    assert_eq!(
        PlaybackCursor::new(vec![], vec![]),
        Err(TheaterGuardError::EmptyTimeline)
    );
    assert!(matches!(
        PlaybackCursor::new(vec![1, 2], vec![1]),
        Err(TheaterGuardError::TimelineLengthMismatch { .. })
    ));
    assert!(matches!(
        PlaybackCursor::new(vec![5, 4], vec![1, 2]),
        Err(TheaterGuardError::NonMonotonicTick { .. })
    ));
    assert!(matches!(
        PlaybackCursor::new(vec![1, 2], vec![5, 5]),
        Err(TheaterGuardError::NonIncreasingSeq { .. })
    ));

    let mut archive = encode_signed_theater_payload(7, b"{\"turn\":1}");
    let (flags, payload) = verify_signed_theater_payload(&archive).expect("valid archive");
    assert_eq!(flags, 7);
    assert_eq!(payload, b"{\"turn\":1}");

    let last = archive.len() - 1;
    archive[last] ^= 0x01;
    assert_eq!(
        verify_signed_theater_payload(&archive),
        Err(TheaterGuardError::DigestMismatch)
    );
}

#[test]
fn replay_fow_exposure_matrix_and_showcase_determinism() {
    let record = TheaterSeatRecord {
        seat: 1,
        public_commanders: vec!["Sol Ring Commander".to_owned()],
        public_graveyard: vec!["Opt".to_owned()],
        hand: vec!["SECRET_HAND_CARD".to_owned()],
        library: vec!["SECRET_LIBRARY_TOP".to_owned()],
        decklist_closed: true,
        decklist: vec!["SECRET_TECH_SLOT".to_owned()],
    };

    assert_eq!(
        theater_perspective_exposure(PerspectiveMode::SpectatorPublic, 1, true),
        (false, false, false)
    );
    assert_eq!(
        theater_perspective_exposure(PerspectiveMode::SpectatorPublic, 1, false),
        (false, false, true)
    );
    assert_eq!(
        theater_perspective_exposure(PerspectiveMode::Seat(1), 1, true),
        (true, false, true)
    );
    assert_eq!(
        theater_perspective_exposure(PerspectiveMode::Seat(2), 1, true),
        (false, false, false)
    );
    assert_eq!(
        theater_perspective_exposure(PerspectiveMode::Omniscient, 1, true),
        (true, true, true)
    );

    let spec = project_guarded_theater_seat(&record, PerspectiveMode::SpectatorPublic);
    assert!(!spec.exposes_private_card("SECRET_HAND_CARD"));
    assert!(!spec.exposes_private_card("SECRET_LIBRARY_TOP"));
    assert!(!spec.exposes_private_card("SECRET_TECH_SLOT"));

    let owner = project_guarded_theater_seat(&record, PerspectiveMode::Seat(1));
    assert!(owner.exposes_private_card("SECRET_HAND_CARD"));
    assert!(!owner.exposes_private_card("SECRET_LIBRARY_TOP"));
    assert!(owner.exposes_private_card("SECRET_TECH_SLOT"));

    let auth_seats: [ReplayAuthoritativeSeat; REPLAY_POD_SEATS] =
        std::array::from_fn(|idx| ReplayAuthoritativeSeat {
            seat: idx as u8,
            public_cards: vec!["Cmdr".to_owned()],
            hand_cards: vec![format!("HAND_{idx}")],
            library_order: vec![format!("LIB_{idx}")],
            face_down_cards: vec![format!("FACE_DOWN_{idx}")],
            private_decklist: vec![format!("DECK_{idx}")],
        });
    let ante = build_replay_ante_integrity_header(true, 4, 4, 0, 0, 0);
    let bookmarks = [
        (20, 2, 0, HighlightKind::LethalCombat, "Turn 2 play"),
        (10, 1, 1, HighlightKind::BoardWipe, concat!("ni", "hilux")),
    ];
    let bundle_a =
        build_commander_replay_bookmark_bundle(None, false, 1, ante, &auth_seats, &bookmarks);
    let bundle_b =
        build_commander_replay_bookmark_bundle(None, false, 1, ante, &auth_seats, &bookmarks);
    assert_eq!(bundle_a.digest_fnv1a64, bundle_b.digest_fnv1a64);
    assert_eq!(bundle_a.bookmarks[0].label, REPLAY_BOOKMARK_SPOILER_MARKER);
    assert!(bundle_a.bookmarks[0].spoiler_redacted);
    for seat in &bundle_a.seats {
        assert!(!seat.leaks_any_canary(&["HAND_", "LIB_", "FACE_DOWN_", "DECK_"]));
    }

    let s1 = showcase_replay_match_theater();
    let s2 = showcase_replay_match_theater();
    assert_eq!(s1.analytics_digest, s2.analytics_digest);
}
