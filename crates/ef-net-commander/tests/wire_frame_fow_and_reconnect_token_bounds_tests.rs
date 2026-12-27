//! Integration tests for Commander wire-frame bounds, fog-of-war cross-seat leak
//! checks, and constant-time reconnect token comparison.

use ef_mtg_politics::{RedactedGameView, RedactedPlayerView, RedactedZoneView};
use ef_mtg_rules::{ObjectId, PlayerId, PlayerStatus};
use ef_net_commander::{
    MAX_COMMANDER_WIRE_FRAME_BYTES, MAX_POD_SEATS, RECONNECT_TOKEN_LEN, SeatPrivateSnapshot,
    WireFrameBoundsError, WireSequenceTracker, check_wire_frame_pure,
    constant_time_token_eq_32_pure, constant_time_token_eq_pure, validate_wire_frame_pure,
    verify_reconnect_token, verify_snapshot_zero_cross_seat_leak,
};

fn sample_snapshot(
    viewer: PlayerId,
    opp_hand: RedactedZoneView,
    opp_lib: RedactedZoneView,
) -> SeatPrivateSnapshot {
    SeatPrivateSnapshot {
        viewer,
        mtg_view: RedactedGameView {
            viewer,
            active_player: PlayerId(1),
            priority_player: Some(PlayerId(1)),
            stack: Vec::new(),
            battlefield: Vec::new(),
            players: vec![
                RedactedPlayerView {
                    player: PlayerId(1),
                    life: 40,
                    status: PlayerStatus::Active,
                    hand: RedactedZoneView::Public(vec![ObjectId(101)]),
                    library: RedactedZoneView::HiddenCount(90),
                    graveyard: RedactedZoneView::Public(Vec::new()),
                    exile: RedactedZoneView::Public(Vec::new()),
                    command: RedactedZoneView::Public(Vec::new()),
                },
                RedactedPlayerView {
                    player: PlayerId(2),
                    life: 40,
                    status: PlayerStatus::Active,
                    hand: opp_hand,
                    library: opp_lib,
                    graveyard: RedactedZoneView::Public(Vec::new()),
                    exile: RedactedZoneView::Public(Vec::new()),
                    command: RedactedZoneView::Public(Vec::new()),
                },
            ],
        },
        pvpve_view: None,
    }
}

#[test]
fn wire_frame_cap_and_monotonic_sequence_tracker_enforce_bounds() {
    assert!(check_wire_frame_pure(1, 0, 1));
    assert!(check_wire_frame_pure(
        MAX_COMMANDER_WIRE_FRAME_BYTES,
        10,
        11
    ));
    assert!(!check_wire_frame_pure(0, 0, 1));
    assert!(!check_wire_frame_pure(
        MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
        0,
        1
    ));
    assert!(!check_wire_frame_pure(64, 5, 5));
    assert!(!check_wire_frame_pure(64, 5, 4));

    assert_eq!(
        validate_wire_frame_pure(0, 0, 1),
        Err(WireFrameBoundsError::EmptyFrame)
    );
    assert!(matches!(
        validate_wire_frame_pure(MAX_COMMANDER_WIRE_FRAME_BYTES + 1, 0, 1),
        Err(WireFrameBoundsError::FrameTooLarge { .. })
    ));
    assert!(matches!(
        validate_wire_frame_pure(128, 7, 7),
        Err(WireFrameBoundsError::NonMonotonicSequence { .. })
    ));

    let mut tracker = WireSequenceTracker::new();
    assert!(tracker.validate_and_advance(0, 128, 1).is_ok());
    assert!(tracker.validate_and_advance(0, 128, 2).is_ok());
    assert!(matches!(
        tracker.validate_and_advance(0, 128, 2),
        Err(WireFrameBoundsError::NonMonotonicSequence { .. })
    ));
    assert!(matches!(
        tracker.validate_and_advance(0, 128, 1),
        Err(WireFrameBoundsError::NonMonotonicSequence { .. })
    ));
    // Independent seat sequence remains untouched.
    assert_eq!(tracker.last_seq(1), Ok(0));
    assert!(tracker.validate_and_advance(1, 256, 1).is_ok());
    assert!(matches!(
        tracker.validate_and_advance(MAX_POD_SEATS, 64, 1),
        Err(WireFrameBoundsError::InvalidSeatIndex { .. })
    ));
}

#[test]
fn fow_verifier_blocks_cross_seat_hand_and_library_leaks() {
    let clean = sample_snapshot(
        PlayerId(1),
        RedactedZoneView::HiddenCount(7),
        RedactedZoneView::HiddenCount(88),
    );
    assert!(verify_snapshot_zero_cross_seat_leak(&clean).is_ok());

    let hand_leak = sample_snapshot(
        PlayerId(1),
        RedactedZoneView::Public(vec![ObjectId(201)]),
        RedactedZoneView::HiddenCount(88),
    );
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&hand_leak),
        Err(WireFrameBoundsError::CrossSeatHandLeak {
            viewer: 1,
            leaked_seat: 2,
        })
    );

    let lib_leak = sample_snapshot(
        PlayerId(1),
        RedactedZoneView::HiddenCount(7),
        RedactedZoneView::Public(vec![ObjectId(250)]),
    );
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&lib_leak),
        Err(WireFrameBoundsError::LibraryLeak { leaked_seat: 2 })
    );

    let mut mismatch = clean;
    mismatch.viewer = PlayerId(3);
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&mismatch),
        Err(WireFrameBoundsError::ViewerMismatch {
            wrapper: 3,
            inner: 1,
        })
    );
}

#[test]
fn constant_time_reconnect_token_checks_exact_bytes_and_length() {
    let token = [0xA5u8; RECONNECT_TOKEN_LEN];
    let mut altered = token;
    altered[RECONNECT_TOKEN_LEN - 1] ^= 0x01;

    assert!(constant_time_token_eq_32_pure(&token, &token));
    assert!(!constant_time_token_eq_32_pure(&token, &altered));
    assert!(constant_time_token_eq_pure(&token, &token));
    assert!(!constant_time_token_eq_pure(&token, &altered));
    assert!(!constant_time_token_eq_pure(&token[..16], &token[..16]));

    assert!(verify_reconnect_token(&token, &token).is_ok());
    assert_eq!(
        verify_reconnect_token(&token, &altered),
        Err(WireFrameBoundsError::TokenMismatch)
    );
    assert_eq!(
        verify_reconnect_token(&token, &token[..10]),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: 10,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
}
