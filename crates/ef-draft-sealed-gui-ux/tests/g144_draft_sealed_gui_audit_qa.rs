//! G144.65 QA audit suite for `ef-draft-sealed-gui-ux`:
//! - Pick countdown monotonic clamping and timeout invariants
//! - Exact booster pack conservation (`picked + remaining == pack_size`) and invalid balance rejection
//! - Bounded autopick index and pass-target seat wraparound safety

#![forbid(unsafe_code)]

use ef_draft_sealed_engine::PassDirection;
use ef_draft_sealed_gui_ux::{
    DraftBoundsError, DraftPackBalance, MAX_DRAFT_PACK_SIZE, MAX_PICK_WINDOW_MS,
    MIN_PICK_WINDOW_MS, clamp_pick_window_ms_pure, new_pack_balance_pure,
    next_pass_seat_bounded_pure, record_pick_pure, resolve_autopick_index_pure,
    tick_pick_countdown_pure,
};

#[test]
fn draft_countdown_and_pack_conservation_fail_closed() {
    assert_eq!(clamp_pick_window_ms_pure(0), MIN_PICK_WINDOW_MS);
    assert_eq!(clamp_pick_window_ms_pure(u32::MAX), MAX_PICK_WINDOW_MS);

    let (rem, timed_out) = tick_pick_countdown_pure(45_000, 999_999, 10_000);
    assert_eq!(rem, 35_000);
    assert!(!timed_out);

    let (rem_zero, done) = tick_pick_countdown_pure(45_000, 5_000, u32::MAX);
    assert_eq!(rem_zero, 0);
    assert!(done);

    let mut bal = new_pack_balance_pure(999);
    assert_eq!(bal.pack_size, MAX_DRAFT_PACK_SIZE);
    for _ in 0..MAX_DRAFT_PACK_SIZE {
        bal = record_pick_pure(bal).expect("pick conserved");
        assert!(bal.is_conserved());
    }
    assert!(matches!(
        record_pick_pure(bal),
        Err(DraftBoundsError::PackEmpty)
    ));
    assert!(matches!(
        record_pick_pure(DraftPackBalance {
            pack_size: 15,
            picked: 10,
            remaining: 10,
        }),
        Err(DraftBoundsError::InvalidPackBalance)
    ));
}

#[test]
fn draft_autopick_and_pass_seat_stay_in_bounds() {
    assert!(matches!(
        resolve_autopick_index_pure(0, Some(0), 0),
        Err(DraftBoundsError::NoCardsAvailable)
    ));
    assert_eq!(resolve_autopick_index_pure(5, Some(3), 1), Ok(3));
    assert_eq!(resolve_autopick_index_pure(5, Some(99), 7), Ok(2));

    assert_eq!(next_pass_seat_bounded_pure(5, 0, PassDirection::Left), 0);
    assert!(next_pass_seat_bounded_pure(99, 8, PassDirection::Left) < 8);
    assert!(next_pass_seat_bounded_pure(0, 8, PassDirection::Right) < 8);
}
