#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    BO3_AUDIT_KANI_HARNESS_COUNT, BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS,
    BO3_TOTAL_POOL_MAX_CARDS, Bo3AuditError, Bo3SwapCounts, CardMeta, DeckPool, LegalityConfig,
    PostSideboardAuditReport, PostSideboardVerdict, SIDEBOARD_TIMER_MS, SIDEBOARD_TIMER_SECS,
    SideboardBo3Showcase, SideboardTimerAuditState, SideboardTimerStatus, apply_bo3_swap_in_pure,
    apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure, audit_post_sideboard_deck,
    bo3_counts_digest, diff_against_registered, fnv1a_64, is_editing_allowed_pure, json_digest,
    manual_lock_timer_pure, showcase_sideboard_bo3_ux, showcase_sideboard_bo3_ux_json,
    tick_sideboard_timer_pure, validate_bo3_pool_counts_pure,
};

fn basic_pool(main_plains: u32, side_plains: u32) -> DeckPool {
    let mut mainboard = BTreeMap::new();
    let mut sideboard = BTreeMap::new();
    if main_plains > 0 {
        let _ = mainboard.insert("Plains".to_owned(), main_plains);
    }
    if side_plains > 0 {
        let _ = sideboard.insert("Plains".to_owned(), side_plains);
    }
    DeckPool {
        mainboard,
        sideboard,
        companion: None,
    }
}

#[test]
fn bo3_pool_ceiling_and_swap_overflow_guards_fail_closed() {
    assert_eq!(BO3_AUDIT_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        BO3_TOTAL_POOL_MAX_CARDS,
        BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS
    );

    assert_eq!(
        validate_bo3_pool_counts_pure(BO3_MIN_MAINBOARD_CARDS, BO3_MAX_SIDEBOARD_CARDS, 75),
        Ok(())
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(59, 15, 74),
        Err(Bo3AuditError::MainboardBelowMinimum {
            actual: 59,
            min: BO3_MIN_MAINBOARD_CARDS,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(60, 16, 76),
        Err(Bo3AuditError::SideboardAboveMaximum {
            actual: 16,
            max: BO3_MAX_SIDEBOARD_CARDS,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(60, 10, 75),
        Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: 75,
            actual_total: 70,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(u32::MAX, 1, 75),
        Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: 75,
            actual_total: u32::MAX,
        })
    );

    let counts = Bo3SwapCounts {
        main: 62,
        side: 13,
        registered_total: 75,
    };
    assert_eq!(
        apply_bo3_swap_in_pure(counts, 14),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: 14,
            available: 13,
        })
    );
    assert_eq!(
        apply_bo3_swap_out_pure(counts, 63),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: 63,
            available: 62,
        })
    );
    assert_eq!(
        apply_bo3_swap_out_pure(counts, 3),
        Err(Bo3AuditError::MainboardBelowMinimum {
            actual: 59,
            min: BO3_MIN_MAINBOARD_CARDS,
        })
    );
    assert_eq!(
        apply_bo3_swap_pair_pure(counts, 14),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: 14,
            available: 13,
        })
    );
    assert_eq!(
        apply_bo3_swap_pair_pure(counts, u32::MAX),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: u32::MAX,
            available: 62,
        })
    );

    // JSON round-trip preserves counts and digest.
    let json = serde_json::to_string(&counts).unwrap();
    let rt: Bo3SwapCounts = serde_json::from_str(&json).unwrap();
    assert_eq!(rt, counts);
    assert_eq!(bo3_counts_digest(rt), bo3_counts_digest(counts));
}

#[test]
fn timer_edge_cases_and_post_sideboard_verdict_transitions() {
    let min_clamped = SideboardTimerAuditState::new_clamped(0);
    assert_eq!(min_clamped.total_ms, 1_000);
    assert_eq!(min_clamped.remaining_ms, 1_000);
    assert!(is_editing_allowed_pure(min_clamped));

    let max_clamped = SideboardTimerAuditState::new_clamped(u64::MAX);
    assert_eq!(max_clamped.total_ms, SIDEBOARD_TIMER_MS);
    assert_eq!(max_clamped.remaining_ms, SIDEBOARD_TIMER_MS);

    let zero_tick = tick_sideboard_timer_pure(max_clamped, 0);
    assert_eq!(zero_tick.remaining_ms, SIDEBOARD_TIMER_MS);
    assert_eq!(zero_tick.ticks_processed, 1);
    assert_eq!(zero_tick.status, SideboardTimerStatus::Active);

    let timeout = tick_sideboard_timer_pure(zero_tick, u64::MAX);
    assert_eq!(timeout.remaining_ms, 0);
    assert_eq!(timeout.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(timeout));
    // Manual lock on auto-locked timer does not alter status.
    assert_eq!(manual_lock_timer_pure(timeout), timeout);

    let catalog = BTreeMap::new();
    let registered = basic_pool(60, 15);
    let over_side = basic_pool(59, 16);
    let active = SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS).unwrap();

    let needs_fix = audit_post_sideboard_deck(
        active,
        &registered,
        &over_side,
        &catalog,
        None,
        LegalityConfig::default(),
    );
    assert!(!needs_fix.counts_conserved);
    assert!(needs_fix.editing_allowed);
    assert_eq!(needs_fix.verdict, PostSideboardVerdict::IllegalNeedsFix);

    let forced_revert = audit_post_sideboard_deck(
        timeout,
        &registered,
        &over_side,
        &catalog,
        None,
        LegalityConfig::default(),
    );
    assert!(!forced_revert.counts_conserved);
    assert!(!forced_revert.editing_allowed);
    assert_eq!(forced_revert.verdict, PostSideboardVerdict::RevertOnTimeout);

    let rep_json = serde_json::to_string(&forced_revert).unwrap();
    let rep_rt: PostSideboardAuditReport = serde_json::from_str(&rep_json).unwrap();
    assert_eq!(rep_rt, forced_revert);
}

#[test]
fn game1_reset_diff_is_clean_and_digests_are_sensitive() {
    let mut catalog = BTreeMap::new();
    let _ = catalog.insert("Plains".to_owned(), CardMeta::basic_land("Plains"));
    let reg = basic_pool(60, 15);
    let diff = diff_against_registered(&reg, &reg);
    assert!(diff.is_exact_match);
    assert!(diff.mainboard_deltas.is_empty());
    assert!(diff.sideboard_deltas.is_empty());

    let d1 = bo3_counts_digest(Bo3SwapCounts {
        main: 60,
        side: 15,
        registered_total: 75,
    });
    let d2 = bo3_counts_digest(Bo3SwapCounts {
        main: 61,
        side: 14,
        registered_total: 75,
    });
    let d3 = bo3_counts_digest(Bo3SwapCounts {
        main: 60,
        side: 15,
        registered_total: 76,
    });
    assert_ne!(d1, d2);
    assert_ne!(d1, d3);
    assert_ne!(d2, d3);
}

#[test]
fn showcase_game1_reset_lurrus_and_digest_determinism() {
    let s1 = showcase_sideboard_bo3_ux();
    let s2 = showcase_sideboard_bo3_ux();
    assert_eq!(s1, s2);
    assert!(s1.reverted_cleanly);
    assert!(s1.lurrus_still_legal);
    assert!(!s1.state_digest.is_empty());
    assert!(!s1.showcase_digest.is_empty());

    let mut zeroed = s1.clone();
    zeroed.showcase_digest.clear();
    assert_eq!(json_digest(&zeroed), s1.showcase_digest);

    let j1 = showcase_sideboard_bo3_ux_json();
    let j2 = showcase_sideboard_bo3_ux_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert_eq!(fnv1a_64(j1.as_bytes()), fnv1a_64(j2.as_bytes()));

    let decoded: SideboardBo3Showcase = serde_json::from_str(&j1).unwrap();
    assert_eq!(decoded, s1);
}
