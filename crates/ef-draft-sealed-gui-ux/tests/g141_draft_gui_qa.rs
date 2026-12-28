#![forbid(unsafe_code)]
//! QA tests for draft pick timer clamping, pack-card conservation, autopick
//! index fallback bounds, seat ring wraparound, and GUI showcase determinism
//! in `ef-draft-sealed-gui-ux`.

use ef_draft_sealed_gui_ux::{
    DEFAULT_PICK_WINDOW_MS, DraftBoundsError, DraftPackBalance, MAX_DRAFT_PACK_SIZE,
    MAX_PICK_WINDOW_MS, MIN_PICK_WINDOW_MS, PassDirection, STANDARD_DRAFT_PACK_SIZE,
    clamp_pack_size_pure, clamp_pick_window_ms_pure, clamp_remaining_ms_pure,
    new_pack_balance_pure, next_pass_seat_bounded_pure, record_pick_pure,
    resolve_autopick_index_pure, tick_pick_countdown_pure, try_showcase_draft_sealed_gui_ux,
};

#[test]
fn timer_autopick_pack_balance_and_pass_seat_bounds_hold() {
    // Pick window clamping.
    assert_eq!(clamp_pick_window_ms_pure(0), MIN_PICK_WINDOW_MS);
    assert_eq!(
        clamp_pick_window_ms_pure(DEFAULT_PICK_WINDOW_MS),
        DEFAULT_PICK_WINDOW_MS
    );
    assert_eq!(clamp_pick_window_ms_pure(u32::MAX), MAX_PICK_WINDOW_MS);
    assert_eq!(
        clamp_remaining_ms_pure(DEFAULT_PICK_WINDOW_MS, u32::MAX),
        DEFAULT_PICK_WINDOW_MS
    );

    // Monotonic countdown and timeout saturation.
    let (rem, expired) = tick_pick_countdown_pure(DEFAULT_PICK_WINDOW_MS, 5_000, 1_500);
    assert_eq!(rem, 3_500);
    assert!(!expired);
    let (rem_done, expired_done) =
        tick_pick_countdown_pure(DEFAULT_PICK_WINDOW_MS, 5_000, u32::MAX);
    assert_eq!(rem_done, 0);
    assert!(expired_done);

    // Pack balance conservation through exhaustion and invalid balance rejection.
    assert_eq!(clamp_pack_size_pure(0), 1);
    assert_eq!(clamp_pack_size_pure(u16::MAX), MAX_DRAFT_PACK_SIZE);
    let mut bal = new_pack_balance_pure(STANDARD_DRAFT_PACK_SIZE);
    for _ in 0..STANDARD_DRAFT_PACK_SIZE {
        assert!(bal.is_conserved());
        bal = record_pick_pure(bal).expect("pick within pack");
    }
    assert_eq!(bal.remaining, 0);
    assert_eq!(bal.picked, STANDARD_DRAFT_PACK_SIZE);
    assert_eq!(record_pick_pure(bal), Err(DraftBoundsError::PackEmpty));

    let tampered = DraftPackBalance {
        pack_size: 15,
        picked: 10,
        remaining: 10,
    };
    assert!(!tampered.is_conserved());
    assert_eq!(
        record_pick_pure(tampered),
        Err(DraftBoundsError::InvalidPackBalance)
    );

    // Autopick fallback prefers valid reserved index, wraps invalid/missing, rejects 0 cards.
    assert_eq!(
        resolve_autopick_index_pure(0, Some(0), 0),
        Err(DraftBoundsError::NoCardsAvailable)
    );
    assert_eq!(resolve_autopick_index_pure(5, Some(3), 0), Ok(3));
    assert_eq!(resolve_autopick_index_pure(5, Some(99), 7), Ok(2));
    assert_eq!(resolve_autopick_index_pure(5, None, 12), Ok(2));

    // Bounded pass target seat handles arbitrary seat counts safely including 0.
    assert_eq!(next_pass_seat_bounded_pure(7, 0, PassDirection::Left), 0);
    assert_eq!(next_pass_seat_bounded_pure(7, 8, PassDirection::Left), 0);
    assert_eq!(next_pass_seat_bounded_pure(0, 8, PassDirection::Right), 7);
    assert_eq!(next_pass_seat_bounded_pure(99, 8, PassDirection::Left), 4);
}

#[test]
fn gui_showcase_is_deterministic_and_conserves_pod_cards() {
    let a = try_showcase_draft_sealed_gui_ux().expect("gui showcase a");
    let b = try_showcase_draft_sealed_gui_ux().expect("gui showcase b");
    assert_eq!(a.report_hash, b.report_hash);
    assert_eq!(a.total_pod_cards, 360);
    assert_eq!(a.human_picks_count, 45);
    assert!(a.redaction_verified);
    assert!(a.timeout_auto_pick_verified);
    assert!(a.sealed_deck_legal);
}
