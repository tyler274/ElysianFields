#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS, Bo3SwapCounts, DeckPool, LegalityConfig,
    SIDEBOARD_TIMER_MS, SideboardGuide, SideboardSwapEntry, SideboardTimerAuditState,
    SideboardTimerStatus, apply_bo3_swap_in_pure, apply_bo3_swap_out_pure,
    apply_bo3_swap_pair_pure, is_editing_allowed_pure, manual_lock_timer_pure,
    tick_sideboard_timer_pure, validate_and_apply_guide,
};

#[test]
fn bo3_swap_conservation_and_timer_clamping_hold_under_extremes() {
    let clamped = SideboardTimerAuditState::new_clamped(u64::MAX);
    assert_eq!(clamped.total_ms, SIDEBOARD_TIMER_MS);
    assert!(is_editing_allowed_pure(clamped));

    let zero_clamped = SideboardTimerAuditState::new_clamped(0);
    assert_eq!(zero_clamped.total_ms, 1_000);

    let expired = tick_sideboard_timer_pure(clamped, u64::MAX);
    assert_eq!(expired.remaining_ms, 0);
    assert_eq!(expired.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(expired));

    let locked = manual_lock_timer_pure(clamped);
    assert!(!is_editing_allowed_pure(locked));
    assert_eq!(tick_sideboard_timer_pure(locked, 5_000), locked);

    let base = Bo3SwapCounts {
        main: BO3_MIN_MAINBOARD_CARDS,
        side: BO3_MAX_SIDEBOARD_CARDS,
        registered_total: BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS,
    };
    assert!(apply_bo3_swap_out_pure(base, 1).is_err());
    assert!(apply_bo3_swap_in_pure(base, 16).is_err());
    let moved_in = apply_bo3_swap_in_pure(base, 3).expect("valid swap in");
    assert_eq!(moved_in.main, 63);
    assert_eq!(moved_in.side, 12);
    assert_eq!(moved_in.main + moved_in.side, base.registered_total);
    let moved_pair = apply_bo3_swap_pair_pure(moved_in, 2).expect("valid swap pair");
    assert_eq!(moved_pair, moved_in);
}

#[test]
fn sideboard_guide_blocks_duplicate_cards_in_fabrication() {
    let mut mainboard = BTreeMap::new();
    mainboard.insert("Lightning Bolt".to_owned(), 4);
    let mut sideboard = BTreeMap::new();
    sideboard.insert("Pyroblast".to_owned(), 1);
    let pool = DeckPool {
        mainboard,
        sideboard,
        companion: None,
    };
    let guide = SideboardGuide {
        matchup_id: "dup-in".to_owned(),
        on_play: true,
        cards_in: vec![
            SideboardSwapEntry::new("Pyroblast", 1),
            SideboardSwapEntry::new("Pyroblast", 1),
        ],
        cards_out: vec![SideboardSwapEntry::new("Lightning Bolt", 2)],
        notes: String::new(),
    };
    assert!(validate_and_apply_guide(&pool, &guide).is_err());
    assert_eq!(LegalityConfig::default().min_mainboard_size, 60);
    assert_eq!(LegalityConfig::default().max_sideboard_size, 15);
}
