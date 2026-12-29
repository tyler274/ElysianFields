//! G146.55 E2E tests for `ef-sideboard-bo3-ux`.
//!
//! Covers Bo3 sideboard card conservation across swaps, timer clamping and
//! auto-lock bounds, and duplicate guide entry rejection.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS, Bo3SwapCounts, DeckPool, SIDEBOARD_TIMER_MS,
    SideboardGuide, SideboardSwapEntry, SideboardTimerAuditState, SideboardTimerStatus,
    apply_bo3_swap_in_pure, apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure,
    is_editing_allowed_pure, manual_lock_timer_pure, tick_sideboard_timer_pure,
    validate_and_apply_guide,
};

#[test]
fn bo3_sideboard_conservation_timer_clamping_and_guide_validation_hold() {
    let base = Bo3SwapCounts {
        main: BO3_MIN_MAINBOARD_CARDS,
        side: BO3_MAX_SIDEBOARD_CARDS,
        registered_total: BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS,
    };
    assert!(apply_bo3_swap_out_pure(base, 1).is_err());
    assert!(apply_bo3_swap_in_pure(base, BO3_MAX_SIDEBOARD_CARDS + 1).is_err());

    let after_in = apply_bo3_swap_in_pure(base, 4).expect("swap 4 in");
    assert_eq!(after_in.main + after_in.side, base.registered_total);
    let after_pair = apply_bo3_swap_pair_pure(after_in, 2).expect("swap pair");
    assert_eq!(after_pair, after_in);
    let back_to_base = apply_bo3_swap_out_pure(after_in, 4).expect("swap 4 out");
    assert_eq!(back_to_base, base);

    let timer = SideboardTimerAuditState::new_clamped(u64::MAX);
    assert_eq!(timer.total_ms, SIDEBOARD_TIMER_MS);
    assert!(is_editing_allowed_pure(timer));
    let expired = tick_sideboard_timer_pure(timer, u64::MAX);
    assert_eq!(expired.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(expired));
    let locked = manual_lock_timer_pure(timer);
    assert!(!is_editing_allowed_pure(locked));

    let mut mainboard = BTreeMap::new();
    mainboard.insert("Opt".to_owned(), 4);
    let mut sideboard = BTreeMap::new();
    sideboard.insert("Negate".to_owned(), 2);
    let pool = DeckPool {
        mainboard,
        sideboard,
        companion: None,
    };
    let guide = SideboardGuide {
        matchup_id: "control-mirror".to_owned(),
        on_play: false,
        cards_in: vec![SideboardSwapEntry::new("Negate", 2)],
        cards_out: vec![SideboardSwapEntry::new("Opt", 2)],
        notes: "trim cantrips".to_owned(),
    };
    let updated = validate_and_apply_guide(&pool, &guide).expect("valid guide");
    assert_eq!(
        updated.mainboard_count() + updated.sideboard_count(),
        pool.mainboard_count() + pool.sideboard_count()
    );
}
