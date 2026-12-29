//! G148.41 E2E tests for `ef-draft-sealed-gui-ux`: draft pick balance,
//! timer expiry auto-pick bounds, pass wrap-around, and showcase determinism.

#![forbid(unsafe_code)]

use ef_draft_sealed_gui_ux::{
    DEFAULT_PICK_WINDOW_MS, DraftBoundsError, PassDirection, STANDARD_DRAFT_PACK_SIZE,
    new_pack_balance_pure, next_pass_seat_bounded_pure, record_pick_pure,
    resolve_autopick_index_pure, showcase_draft_sealed_gui_ux, tick_pick_countdown_pure,
};

#[test]
fn draft_pack_balance_timer_expiry_and_autopick_bounds_hold() {
    let mut bal = new_pack_balance_pure(STANDARD_DRAFT_PACK_SIZE);
    for _ in 0..STANDARD_DRAFT_PACK_SIZE {
        bal = record_pick_pure(bal).expect("conserved pick");
        assert!(bal.is_conserved());
    }
    assert_eq!(record_pick_pure(bal), Err(DraftBoundsError::PackEmpty));

    let (rem, expired) = tick_pick_countdown_pure(DEFAULT_PICK_WINDOW_MS, 5_000, 10_000);
    assert_eq!(rem, 0);
    assert!(expired);

    assert_eq!(
        resolve_autopick_index_pure(0, None, 0),
        Err(DraftBoundsError::NoCardsAvailable)
    );
    assert_eq!(resolve_autopick_index_pure(5, Some(3), 0), Ok(3));
    assert_eq!(resolve_autopick_index_pure(5, Some(9), 2), Ok(2));

    assert!(next_pass_seat_bounded_pure(0, 8, PassDirection::Left) < 8);
    assert!(next_pass_seat_bounded_pure(7, 8, PassDirection::Right) < 8);
    assert_eq!(next_pass_seat_bounded_pure(5, 0, PassDirection::Left), 0);
}

#[test]
fn draft_sealed_gui_showcase_is_deterministic() {
    let s1 = showcase_draft_sealed_gui_ux();
    let s2 = showcase_draft_sealed_gui_ux();
    assert_eq!(s1.draft_seat_count, 8);
    assert_eq!(s1.pass_codes_observed, vec!["P1L", "P2R", "P3L"]);
    assert_eq!(s1.human_picks_count, 45);
    assert_eq!(s1.report_hash, s2.report_hash);
}
