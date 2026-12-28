use ef_draft_sealed_gui_ux::{
    DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT, DraftBoundsError, DraftPackBalance, MAX_DRAFT_PACK_SIZE,
    MAX_PICK_WINDOW_MS, MIN_PICK_WINDOW_MS, PassDirection, STANDARD_DRAFT_PACK_SIZE,
    clamp_pack_size_pure, clamp_pick_window_ms_pure, new_pack_balance_pure,
    next_pass_seat_bounded_pure, record_pick_pure, resolve_autopick_index_pure,
    tick_pick_countdown_pure,
};

#[test]
fn pick_countdown_clamps_and_ticks_monotonically() {
    assert_eq!(clamp_pick_window_ms_pure(0), MIN_PICK_WINDOW_MS);
    assert_eq!(clamp_pick_window_ms_pure(u32::MAX), MAX_PICK_WINDOW_MS);
    assert_eq!(DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT, 2);

    assert_eq!(
        tick_pick_countdown_pure(45_000, 99_999, 5_000),
        (40_000, false)
    );
    assert_eq!(tick_pick_countdown_pure(45_000, 40_000, 40_000), (0, true));
    assert_eq!(tick_pick_countdown_pure(45_000, 5_000, 12_000), (0, true));
}

#[test]
fn pack_conservation_autopick_and_pass_seat_bounds() {
    assert_eq!(clamp_pack_size_pure(0), 1);
    assert_eq!(clamp_pack_size_pure(999), MAX_DRAFT_PACK_SIZE);

    let mut balance = new_pack_balance_pure(STANDARD_DRAFT_PACK_SIZE);
    assert!(balance.is_conserved());
    for _ in 0..STANDARD_DRAFT_PACK_SIZE {
        balance = record_pick_pure(balance).expect("pick should conserve pack balance");
        assert!(balance.is_conserved());
    }
    assert_eq!(balance.picked, STANDARD_DRAFT_PACK_SIZE);
    assert_eq!(balance.remaining, 0);
    assert_eq!(record_pick_pure(balance), Err(DraftBoundsError::PackEmpty));

    let corrupt = DraftPackBalance {
        pack_size: 15,
        picked: 10,
        remaining: 10,
    };
    assert_eq!(
        record_pick_pure(corrupt),
        Err(DraftBoundsError::InvalidPackBalance)
    );

    assert_eq!(
        resolve_autopick_index_pure(0, Some(0), 0),
        Err(DraftBoundsError::NoCardsAvailable)
    );
    assert_eq!(resolve_autopick_index_pure(5, Some(3), 1), Ok(3));
    assert_eq!(resolve_autopick_index_pure(5, Some(9), 7), Ok(2));
    assert_eq!(resolve_autopick_index_pure(5, None, 11), Ok(1));

    assert_eq!(next_pass_seat_bounded_pure(7, 8, PassDirection::Left), 0);
    assert_eq!(next_pass_seat_bounded_pure(0, 8, PassDirection::Right), 7);
    assert_eq!(next_pass_seat_bounded_pure(4, 0, PassDirection::Left), 0);
}
