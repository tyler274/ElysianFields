#![forbid(unsafe_code)]

use ef_draft_sealed_gui_ux::{
    DraftBoundsError, DraftPackBalance, MAX_DRAFT_PACK_SIZE, MAX_PICK_WINDOW_MS,
    MIN_PICK_WINDOW_MS, PassDirection, STANDARD_DRAFT_PACK_SIZE, clamp_pack_size_pure,
    clamp_pick_window_ms_pure, clamp_remaining_ms_pure, new_pack_balance_pure,
    next_pass_seat_bounded_pure, record_pick_pure, resolve_autopick_index_pure,
    showcase_draft_sealed_gui_ux, showcase_draft_sealed_gui_ux_json, tick_pick_countdown_pure,
};

#[test]
fn g143_pick_timer_clamping_and_monotonic_countdown() {
    assert_eq!(clamp_pick_window_ms_pure(0), MIN_PICK_WINDOW_MS);
    assert_eq!(clamp_pick_window_ms_pure(u32::MAX), MAX_PICK_WINDOW_MS);
    assert_eq!(clamp_remaining_ms_pure(10_000, 99_999), 10_000);

    let (rem1, timed_out1) = tick_pick_countdown_pure(30_000, 30_000, 12_500);
    assert_eq!(rem1, 17_500);
    assert!(!timed_out1);

    let (rem2, timed_out2) = tick_pick_countdown_pure(30_000, rem1, u32::MAX);
    assert_eq!(rem2, 0);
    assert!(timed_out2);
}

#[test]
fn g143_pack_conservation_autopick_and_pass_seat_bounds() {
    assert_eq!(clamp_pack_size_pure(0), 1);
    assert_eq!(clamp_pack_size_pure(u16::MAX), MAX_DRAFT_PACK_SIZE);

    let mut balance = new_pack_balance_pure(STANDARD_DRAFT_PACK_SIZE);
    assert!(balance.is_conserved());
    for _ in 0..STANDARD_DRAFT_PACK_SIZE {
        balance = record_pick_pure(balance).expect("record pick");
        assert!(balance.is_conserved());
    }
    assert_eq!(balance.picked, STANDARD_DRAFT_PACK_SIZE);
    assert_eq!(balance.remaining, 0);
    assert_eq!(record_pick_pure(balance), Err(DraftBoundsError::PackEmpty));

    let bad = DraftPackBalance {
        pack_size: 15,
        picked: 8,
        remaining: 8,
    };
    assert!(!bad.is_conserved());
    assert_eq!(
        record_pick_pure(bad),
        Err(DraftBoundsError::InvalidPackBalance)
    );

    assert_eq!(
        resolve_autopick_index_pure(0, Some(0), 0),
        Err(DraftBoundsError::NoCardsAvailable)
    );
    assert_eq!(resolve_autopick_index_pure(5, Some(3), 1), Ok(3));
    assert_eq!(resolve_autopick_index_pure(5, Some(9), 7), Ok(2));

    assert_eq!(next_pass_seat_bounded_pure(3, 0, PassDirection::Left), 0);
    assert!(next_pass_seat_bounded_pure(7, 8, PassDirection::Left) < 8);
    assert!(next_pass_seat_bounded_pure(0, 8, PassDirection::Right) < 8);
}

#[test]
fn g143_showcase_deterministic_redacted_and_ascii() {
    let r1 = showcase_draft_sealed_gui_ux();
    let r2 = showcase_draft_sealed_gui_ux();
    assert_eq!(r1.report_hash, r2.report_hash);
    assert_eq!(r1.draft_seat_count, 8);
    assert_eq!(r1.human_picks_count, 45);
    assert_eq!(r1.total_pod_cards, 360);
    assert!(r1.redaction_verified);
    assert!(r1.timeout_auto_pick_verified);
    assert!(r1.sealed_deck_legal);
    assert!(r1.sample_signal_hint.is_ascii());

    let json = showcase_draft_sealed_gui_ux_json();
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}
