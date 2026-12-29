//! G145.18 QA suite for `ef-sideboard-bo3-ux`:
//! - Swap cardinality conservation (main + side unchanged)
//! - Timer bounds, expiry auto-lock, and post-lock edit rejection

#![forbid(unsafe_code)]

use ef_sideboard_bo3_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS, Bo3AuditError, Bo3SwapCounts,
    SIDEBOARD_TIMER_SECS, SideboardTimerAuditState, SideboardTimerStatus, apply_bo3_swap_in_pure,
    apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure, is_editing_allowed_pure,
    manual_lock_timer_pure, tick_sideboard_timer_pure, validate_bo3_pool_counts_pure,
};

#[test]
fn bo3_swap_cardinality_and_bounds_conserve_total_pool() {
    let base = Bo3SwapCounts {
        main: BO3_MIN_MAINBOARD_CARDS,
        side: BO3_MAX_SIDEBOARD_CARDS,
        registered_total: BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS,
    };
    assert!(validate_bo3_pool_counts_pure(base.main, base.side, base.registered_total).is_ok());

    let paired = apply_bo3_swap_pair_pure(base, 3).expect("legal 3-for-3 swap");
    assert_eq!(paired.main, base.main);
    assert_eq!(paired.side, base.side);
    assert_eq!(paired.registered_total, base.registered_total);

    assert!(matches!(
        apply_bo3_swap_out_pure(base, 1),
        Err(Bo3AuditError::MainboardBelowMinimum { .. })
    ));
    let bigger = Bo3SwapCounts {
        main: 62,
        side: 13,
        registered_total: 75,
    };
    let after_in = apply_bo3_swap_in_pure(bigger, 2).expect("swap 2 in");
    assert_eq!(after_in.main, 64);
    assert_eq!(after_in.side, 11);
    assert!(matches!(
        apply_bo3_swap_in_pure(bigger, 14),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: 14,
            available: 13
        })
    ));
}

#[test]
fn bo3_sideboard_timer_clamps_bounds_and_auto_locks_on_expiry() {
    assert!(matches!(
        SideboardTimerAuditState::new(0),
        Err(Bo3AuditError::TimerDurationOutOfBounds { .. })
    ));
    assert!(matches!(
        SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS + 1),
        Err(Bo3AuditError::TimerDurationOutOfBounds { .. })
    ));

    let clamped = SideboardTimerAuditState::new_clamped(u64::MAX);
    assert_eq!(clamped.total_ms, SIDEBOARD_TIMER_SECS * 1_000);
    assert!(is_editing_allowed_pure(clamped));

    let expired = tick_sideboard_timer_pure(clamped, u64::MAX);
    assert_eq!(expired.remaining_ms, 0);
    assert_eq!(expired.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(expired));

    let manual = manual_lock_timer_pure(clamped);
    assert_eq!(manual.status, SideboardTimerStatus::LockedManual);
    assert!(!is_editing_allowed_pure(manual));
}
