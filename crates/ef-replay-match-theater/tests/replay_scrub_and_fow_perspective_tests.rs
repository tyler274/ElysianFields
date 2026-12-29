//! Integration tests for bounded replay frame scrubbing, strict per-seat
//! Fog-of-War perspective projection, and automatic Commander highlight bookmarks.

use ef_replay_match_theater::{
    AutoBookmarkKind, BOOKMARK_DEEP_STACK_THRESHOLD, BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD,
    BOOKMARK_TOKEN_WIPE_THRESHOLD, BoundedScrubCursor, PerspectiveMode,
    REPLAY_SCRUB_FOW_KANI_HARNESS_COUNT, ScrubFowError, ScrubReplayFrame, ScrubSeatSnapshot,
    collect_auto_bookmarks, project_frame_fow,
};

fn sample_frame(
    frame_index: usize,
    tick: u64,
    tokens_wiped: u32,
    stack_depth: u32,
    max_commander_damage: u32,
    game_won_by_seat: Option<u8>,
) -> ScrubReplayFrame {
    let mk = |seat_index: u8| ScrubSeatSnapshot {
        seat_index,
        life: 40,
        hand_cards: vec![format!("Seat{seat_index}SecretCard")],
        public_permanents: vec![format!("Seat{seat_index}SolRing")],
        library_count: 85,
    };
    ScrubReplayFrame {
        frame_index,
        tick,
        tokens_wiped,
        stack_depth,
        max_commander_damage,
        game_won_by_seat,
        seats: [mk(0), mk(1), mk(2), mk(3)],
    }
}

#[test]
fn bounded_scrub_cursor_seeks_steps_and_clamps_safely() {
    assert_eq!(REPLAY_SCRUB_FOW_KANI_HARNESS_COUNT, 2);
    assert!(matches!(
        BoundedScrubCursor::new(0),
        Err(ScrubFowError::EmptyTimeline)
    ));

    let mut cursor = BoundedScrubCursor::new(5).expect("valid cursor");
    assert_eq!(cursor.current_index(), 0);
    assert_eq!(cursor.step_backward(), 0);
    assert_eq!(cursor.seek(3), Ok(3));
    assert_eq!(cursor.step_forward(), 4);
    assert_eq!(cursor.step_forward(), 4);
    assert_eq!(cursor.scrub_by(-100), 0);
    assert_eq!(cursor.scrub_by(i64::MAX), 4);
    assert!(matches!(
        cursor.seek(5),
        Err(ScrubFowError::SeekOutOfBounds {
            target: 5,
            frame_count: 5
        })
    ));
}

#[test]
fn fow_projection_isolates_seat_hands_and_blocks_omniscient_while_live() {
    let frame = sample_frame(2, 42, 0, 0, 0, None);

    // Live match strictly forbids Omniscient.
    assert!(matches!(
        project_frame_fow(&frame, PerspectiveMode::Omniscient, false),
        Err(ScrubFowError::OmniscientDisallowedWhileLive)
    ));
    assert!(matches!(
        project_frame_fow(&frame, PerspectiveMode::Seat(4), false),
        Err(ScrubFowError::InvalidSeat { seat: 4 })
    ));

    // SpectatorPublic hides all hands.
    let spec = project_frame_fow(&frame, PerspectiveMode::SpectatorPublic, false)
        .expect("spectator allowed");
    assert!(spec.seats.iter().all(|s| s.visible_hand_cards.is_empty()));
    assert_ne!(spec.digest, 0);

    // Seat(1) sees ONLY Seat(1)'s hand.
    let seat1 = project_frame_fow(&frame, PerspectiveMode::Seat(1), false).expect("seat1 allowed");
    assert!(seat1.seats[0].visible_hand_cards.is_empty());
    assert_eq!(
        seat1.seats[1].visible_hand_cards,
        vec!["Seat1SecretCard".to_owned()]
    );
    assert!(seat1.seats[2].visible_hand_cards.is_empty());
    assert!(seat1.seats[3].visible_hand_cards.is_empty());

    // Finalized replay unlocks Omniscient.
    let omni =
        project_frame_fow(&frame, PerspectiveMode::Omniscient, true).expect("finalized omniscient");
    assert!(omni.seats.iter().all(|s| s.visible_hand_cards.len() == 1));
}

#[test]
fn auto_bookmarks_fire_at_exact_thresholds() {
    let frames = vec![
        sample_frame(
            0,
            10,
            BOOKMARK_TOKEN_WIPE_THRESHOLD - 1,
            BOOKMARK_DEEP_STACK_THRESHOLD - 1,
            BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD - 1,
            None,
        ),
        sample_frame(1, 20, BOOKMARK_TOKEN_WIPE_THRESHOLD, 0, 0, None),
        sample_frame(2, 30, 0, BOOKMARK_DEEP_STACK_THRESHOLD, 0, None),
        sample_frame(3, 40, 0, 0, BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD, Some(2)),
    ];
    let bookmarks = collect_auto_bookmarks(&frames);
    let kinds: Vec<(usize, AutoBookmarkKind)> =
        bookmarks.iter().map(|b| (b.frame_index, b.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            (1, AutoBookmarkKind::TokenWipe),
            (2, AutoBookmarkKind::DeepStack),
            (3, AutoBookmarkKind::LethalCommanderDamage),
            (3, AutoBookmarkKind::GameWin),
        ]
    );
}
