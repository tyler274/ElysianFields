//! Integration tests for replay frame-sequence strict monotonicity, non-decreasing
//! timestamps, closed-decklist / hidden-hand privacy redaction, and Book 1-4B spoiler scrubbing.

use ef_core::spoiler_norm::SPOILER_SCRUB_MARKER;
use ef_replay_theater_format::{
    ClosedDecklistSeatSnapshot, CommentarySpoilerMode, FrameGuardError, FrameStepVerdict,
    ReplayFrameEnvelope, ReplayFrameGuard, ReplayViewScope, check_frame_step,
    project_closed_decklist_seat, sanitize_replay_commentary,
};

fn frame(seq: u64, ts_ms: u64, commentary: Option<&str>) -> ReplayFrameEnvelope {
    ReplayFrameEnvelope {
        frame_seq: seq,
        timestamp_ms: ts_ms,
        active_seat: 0,
        commentary: commentary.map(str::to_owned),
    }
}

fn closed_seat_sample() -> ClosedDecklistSeatSnapshot {
    ClosedDecklistSeatSnapshot {
        seat_id: 1,
        public_commanders: vec!["Public Commander".to_owned()],
        public_graveyard: vec!["Spent Removal".to_owned()],
        hand: vec!["Secret Counterspell".to_owned()],
        library_order: vec!["Topdeck Tutor Target".to_owned()],
        decklist_closed: true,
        decklist_cards: vec![
            "Hidden Tech Card".to_owned(),
            "Secret Counterspell".to_owned(),
        ],
    }
}

#[test]
fn frame_guard_enforces_strict_seq_monotonicity_nondecreasing_ts_and_bounds() {
    assert_eq!(
        ReplayFrameGuard::new(0, 0, CommentarySpoilerMode::Scrub),
        Err(FrameGuardError::InvalidMaxFrames)
    );
    assert_eq!(
        check_frame_step(false, 0, 0, 1, 1, 0, 0),
        FrameStepVerdict::InvalidLimit
    );

    let mut guard = ReplayFrameGuard::new(3, 0, CommentarySpoilerMode::Scrub).expect("guard");
    let f1 = guard
        .push_frame(&frame(10, 1000, Some("Opening keep")))
        .expect("f1");
    // Same timestamp allowed when sequence strictly advances.
    let f2 = guard.push_frame(&frame(11, 1000, None)).expect("f2");
    assert_ne!(f1.stream_digest_hex, f2.stream_digest_hex);
    assert_eq!(f1.stream_digest_hex.len(), 16);

    // Duplicate sequence rejected without advancing state.
    assert_eq!(
        guard.push_frame(&frame(11, 1050, None)),
        Err(FrameGuardError::NonIncreasingFrameSeq {
            prev_seq: 11,
            got_seq: 11,
        })
    );
    // Out-of-order sequence rejected.
    assert_eq!(
        guard.push_frame(&frame(9, 1050, None)),
        Err(FrameGuardError::NonIncreasingFrameSeq {
            prev_seq: 11,
            got_seq: 9,
        })
    );
    // Backward timestamp rejected.
    assert_eq!(
        guard.push_frame(&frame(12, 999, None)),
        Err(FrameGuardError::BackwardTimestamp {
            prev_ts_ms: 1000,
            got_ts_ms: 999,
        })
    );
    assert_eq!(guard.accepted_count(), 2);

    let _f3 = guard
        .push_frame(&frame(12, 1200, Some("Turn two land")))
        .expect("f3");
    assert_eq!(guard.accepted_count(), 3);

    // Fourth frame exceeds max_frames == 3.
    assert_eq!(
        guard.push_frame(&frame(13, 1300, None)),
        Err(FrameGuardError::FrameCountExceeded {
            attempted: 4,
            max_frames: 3,
        })
    );
}

#[test]
fn closed_decklist_and_hidden_hand_redaction_isolate_non_owners_and_spectators() {
    let snap = closed_seat_sample();

    let spec = project_closed_decklist_seat(&snap, ReplayViewScope::BroadcastSpectator, false)
        .expect("spectator view");
    assert_eq!(spec.hand_count, 1);
    assert_eq!(spec.library_count, 1);
    assert_eq!(spec.decklist_size, 2);
    assert_eq!(spec.visible_hand, None);
    assert_eq!(spec.visible_library_order, None);
    assert_eq!(spec.visible_decklist, None);
    assert!(!spec.exposes_private_card("Secret Counterspell"));
    assert!(!spec.exposes_private_card("Topdeck Tutor Target"));
    assert!(!spec.exposes_private_card("Hidden Tech Card"));

    let opp = project_closed_decklist_seat(&snap, ReplayViewScope::Seat(2), false)
        .expect("opponent view");
    assert_eq!(opp.visible_hand, None);
    assert_eq!(opp.visible_library_order, None);
    assert_eq!(opp.visible_decklist, None);

    // Owner sees own hand & own decklist, NEVER library order.
    let owner =
        project_closed_decklist_seat(&snap, ReplayViewScope::Seat(1), false).expect("owner view");
    assert!(owner.visible_hand.is_some());
    assert!(owner.visible_decklist.is_some());
    assert_eq!(owner.visible_library_order, None);
    assert!(!owner.exposes_private_card("Topdeck Tutor Target"));

    // PostGameJudge blocked while match is active, allowed once finished.
    assert_eq!(
        project_closed_decklist_seat(&snap, ReplayViewScope::PostGameJudge, false),
        Err(FrameGuardError::JudgeViewBeforeMatchEnd)
    );
    let judge = project_closed_decklist_seat(&snap, ReplayViewScope::PostGameJudge, true)
        .expect("post game judge");
    assert!(judge.visible_hand.is_some());
    assert!(judge.visible_library_order.is_some());
    assert!(judge.visible_decklist.is_some());

    // Open decklists remain visible to spectators/opponents while hand/library stay hidden.
    let mut open_snap = snap;
    open_snap.decklist_closed = false;
    let open_spec =
        project_closed_decklist_seat(&open_snap, ReplayViewScope::BroadcastSpectator, false)
            .expect("open spec");
    assert_eq!(open_spec.visible_hand, None);
    assert_eq!(open_spec.visible_library_order, None);
    assert!(open_spec.visible_decklist.is_some());
}

#[test]
fn book_1_4b_commentary_spoiler_firewall_scrubs_and_blocks_obfuscated_tokens() {
    let token = concat!("ni", "hilux");
    let fullwidth = "\u{FF2E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}";
    let bidi_rev = format!("\u{202E}{}", token.chars().rev().collect::<String>());
    let math_bold = "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}";

    let mut scrub_guard = ReplayFrameGuard::new(10, 4, CommentarySpoilerMode::Scrub).expect("g");
    for (idx, sample) in [token, fullwidth, bidi_rev.as_str(), math_bold]
        .iter()
        .enumerate()
    {
        let seq = (idx as u64) + 1;
        let out = scrub_guard
            .push_frame(&frame(seq, seq * 100, Some(sample)))
            .expect("scrubbed");
        assert!(out.commentary_scrubbed, "expected scrub on sample {idx}");
        assert_eq!(out.commentary.as_deref(), Some(SPOILER_SCRUB_MARKER));
    }
    assert_eq!(scrub_guard.scrubbed_commentary_count(), 4);

    let mut block_guard = ReplayFrameGuard::new(10, 0, CommentarySpoilerMode::Block).expect("g");
    let err = block_guard
        .push_frame(&frame(1, 100, Some(fullwidth)))
        .expect_err("blocked");
    assert_eq!(err, FrameGuardError::SpoilerBlocked { book_index: 0 });
    assert!(!err.to_string().to_ascii_lowercase().contains(token));
    assert_eq!(block_guard.accepted_count(), 0);

    let (unlocked_text, scrubbed) = sanitize_replay_commentary(
        token,
        ReplayFrameGuard::BOOK_5A_UNLOCK_INDEX,
        CommentarySpoilerMode::Block,
    )
    .expect("book 5a unlocked");
    assert!(!scrubbed);
    assert_eq!(unlocked_text, token);
}

#[test]
fn replay_frame_guard_stream_digest_is_deterministic() {
    let mut g1 = ReplayFrameGuard::new(8, 0, CommentarySpoilerMode::Scrub).expect("g1");
    let mut g2 = ReplayFrameGuard::new(8, 0, CommentarySpoilerMode::Scrub).expect("g2");

    let frames = [
        frame(1, 100, Some("Draw step")),
        frame(2, 150, None),
        frame(5, 250, Some("Combat declared")),
    ];
    for f in &frames {
        let _a = g1.push_frame(f).expect("a");
        let _b = g2.push_frame(f).expect("b");
    }
    assert_eq!(g1.stream_digest_hex(), g2.stream_digest_hex());
}
