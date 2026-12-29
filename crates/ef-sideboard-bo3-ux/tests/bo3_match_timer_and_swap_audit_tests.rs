//! Integration tests for Bo3 sideboard timer auto-lock, Companion post-sideboard
//! legality checking, and exact 60-min main / 15-max side conservation.

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS, Bo3AuditError, Bo3SwapCounts, CardMeta,
    CardSupertype, CardType, CompanionKind, DeckPool, LegalityConfig, PostSideboardVerdict,
    SIDEBOARD_TIMER_MS, SIDEBOARD_TIMER_SECS, SideboardTimerAuditState, SideboardTimerStatus,
    apply_bo3_swap_in_pure, apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure,
    audit_post_sideboard_deck, bo3_counts_digest, is_editing_allowed_pure, manual_lock_timer_pure,
    tick_sideboard_timer_pure,
};

fn build_lurrus_catalog() -> BTreeMap<String, CardMeta> {
    let mut catalog = BTreeMap::new();
    let _ = catalog.insert(
        "Plains".to_owned(),
        CardMeta {
            name: "Plains".to_owned(),
            mana_value: 0,
            mana_cost: String::new(),
            card_types: vec![CardType::Land],
            supertypes: vec![CardSupertype::Basic],
            subtypes: vec!["Plains".to_owned()],
            has_activated_ability: false,
            allow_any_number: true,
        },
    );
    let _ = catalog.insert(
        "Cheap Bear".to_owned(),
        CardMeta {
            name: "Cheap Bear".to_owned(),
            mana_value: 2,
            mana_cost: "{1}{W}".to_owned(),
            card_types: vec![CardType::Creature],
            supertypes: vec![],
            subtypes: vec!["Bear".to_owned()],
            has_activated_ability: false,
            allow_any_number: false,
        },
    );
    let _ = catalog.insert(
        "Heavy Angel".to_owned(),
        CardMeta {
            name: "Heavy Angel".to_owned(),
            mana_value: 4,
            mana_cost: "{2}{W}{W}".to_owned(),
            card_types: vec![CardType::Creature],
            supertypes: vec![],
            subtypes: vec!["Angel".to_owned()],
            has_activated_ability: false,
            allow_any_number: false,
        },
    );
    let _ = catalog.insert(
        "Lurrus of the Dream-Den".to_owned(),
        CardMeta {
            name: "Lurrus of the Dream-Den".to_owned(),
            mana_value: 3,
            mana_cost: "{1}{W/B}{W/B}".to_owned(),
            card_types: vec![CardType::Creature],
            supertypes: vec![CardSupertype::Legendary],
            subtypes: vec!["Cat".to_owned(), "Nightmare".to_owned()],
            has_activated_ability: false,
            allow_any_number: false,
        },
    );
    catalog
}

fn build_lurrus_deck(include_heavy_angel_main: bool) -> DeckPool {
    let mut main = BTreeMap::new();
    let mut side = BTreeMap::new();
    let _ = main.insert("Plains".to_owned(), 56);
    if include_heavy_angel_main {
        let _ = main.insert("Cheap Bear".to_owned(), 3);
        let _ = main.insert("Heavy Angel".to_owned(), 1);
        let _ = side.insert("Cheap Bear".to_owned(), 1);
    } else {
        let _ = main.insert("Cheap Bear".to_owned(), 4);
        let _ = side.insert("Heavy Angel".to_owned(), 1);
    }
    let _ = side.insert("Lurrus of the Dream-Den".to_owned(), 1);
    DeckPool {
        mainboard: main,
        sideboard: side,
        companion: Some("Lurrus of the Dream-Den".to_owned()),
    }
}

#[test]
fn sideboard_timer_caps_at_120s_and_autolocks_idempotently() {
    assert_eq!(
        SideboardTimerAuditState::new(0),
        Err(Bo3AuditError::TimerDurationOutOfBounds {
            secs: 0,
            max: SIDEBOARD_TIMER_SECS,
        })
    );
    assert_eq!(
        SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS + 1),
        Err(Bo3AuditError::TimerDurationOutOfBounds {
            secs: SIDEBOARD_TIMER_SECS + 1,
            max: SIDEBOARD_TIMER_SECS,
        })
    );

    let clamped = SideboardTimerAuditState::new_clamped(999);
    assert_eq!(clamped.total_ms, SIDEBOARD_TIMER_MS);
    assert!(is_editing_allowed_pure(clamped));

    let mid = tick_sideboard_timer_pure(clamped, 50_000);
    assert_eq!(mid.remaining_ms, 70_000);
    assert_eq!(mid.status, SideboardTimerStatus::Active);
    assert!(is_editing_allowed_pure(mid));

    let expired = tick_sideboard_timer_pure(mid, 100_000);
    assert_eq!(expired.remaining_ms, 0);
    assert_eq!(expired.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(expired));

    // Subsequent ticks after expiry are strictly idempotent.
    let expired_again = tick_sideboard_timer_pure(expired, 10_000);
    assert_eq!(expired_again, expired);

    // Manual lock prevents further ticking or editing.
    let manual = manual_lock_timer_pure(mid);
    assert_eq!(manual.status, SideboardTimerStatus::LockedManual);
    assert!(!is_editing_allowed_pure(manual));
    assert_eq!(tick_sideboard_timer_pure(manual, 5_000), manual);
}

#[test]
fn bo3_swap_conservation_and_companion_recheck_after_sideboarding() {
    let counts = Bo3SwapCounts {
        main: BO3_MIN_MAINBOARD_CARDS,
        side: BO3_MAX_SIDEBOARD_CARDS,
        registered_total: BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS,
    };

    // Cannot swap out below 60 main / above 15 side.
    assert_eq!(
        apply_bo3_swap_out_pure(counts, 1),
        Err(Bo3AuditError::MainboardBelowMinimum {
            actual: 59,
            min: BO3_MIN_MAINBOARD_CARDS,
        })
    );

    // Swap in 3 -> main 63, side 12, total still 75.
    let after_in = apply_bo3_swap_in_pure(counts, 3).expect("valid swap in");
    assert_eq!(after_in.main, 63);
    assert_eq!(after_in.side, 12);
    assert_eq!(after_in.registered_total, 75);
    assert_ne!(bo3_counts_digest(counts), bo3_counts_digest(after_in));

    // 1-for-1 pair swap preserves counts identically.
    let after_pair = apply_bo3_swap_pair_pure(after_in, 2).expect("valid pair swap");
    assert_eq!(after_pair, after_in);

    // Cannot swap out more than leaves 60 main.
    assert_eq!(
        apply_bo3_swap_out_pure(after_in, 4),
        Err(Bo3AuditError::MainboardBelowMinimum {
            actual: 59,
            min: BO3_MIN_MAINBOARD_CARDS,
        })
    );

    // Swap back out 3 -> restored to 60/15/75.
    let restored = apply_bo3_swap_out_pure(after_in, 3).expect("valid restore swap");
    assert_eq!(restored, counts);
    assert_eq!(bo3_counts_digest(restored), bo3_counts_digest(counts));

    // Post-sideboard Companion legality check + timeout forced revert flag.
    let catalog = build_lurrus_catalog();
    let registered = build_lurrus_deck(false);
    let illegal_sideboarded = build_lurrus_deck(true);
    let active_timer = SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS).expect("valid timer");
    let expired_timer = tick_sideboard_timer_pure(active_timer, SIDEBOARD_TIMER_MS);

    let ok_report = audit_post_sideboard_deck(
        active_timer,
        &registered,
        &registered,
        &catalog,
        Some(CompanionKind::Lurrus),
        LegalityConfig::default(),
    );
    assert!(ok_report.counts_conserved);
    assert!(ok_report.companion_legal);
    assert_eq!(ok_report.verdict, PostSideboardVerdict::Legal);

    let bad_timeout = audit_post_sideboard_deck(
        expired_timer,
        &registered,
        &illegal_sideboarded,
        &catalog,
        Some(CompanionKind::Lurrus),
        LegalityConfig::default(),
    );
    assert!(bad_timeout.counts_conserved);
    assert!(!bad_timeout.companion_legal);
    assert!(!bad_timeout.editing_allowed);
    assert_eq!(bad_timeout.verdict, PostSideboardVerdict::RevertOnTimeout);
    assert_ne!(ok_report.audit_digest_u64, bad_timeout.audit_digest_u64);
}
