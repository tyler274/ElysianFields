#![forbid(unsafe_code)]
//! QA tests for BO3 sideboard swap conservation, timer auto-lock bounds,
//! duplicate-copy rejection, and wishboard singleton rules in `ef-sideboard-bo3-ux`.

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS, Bo3AuditError, Bo3SwapCounts, CardMeta,
    CardSupertype, CardType, CommanderWishboard, DeckPool, SIDEBOARD_TIMER_SECS, SideboardGuide,
    SideboardSwapEntry, SideboardTimerAuditState, SideboardTimerStatus, TournamentClockError,
    WishboardMode, apply_bo3_swap_in_pure, apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure,
    bo3_counts_digest, execute_wish_swap, is_editing_allowed_pure, manual_lock_timer_pure,
    tick_sideboard_timer_pure, validate_and_apply_guide, validate_bo3_pool_counts_pure,
};

fn make_meta(name: &str, mv: u32, is_basic: bool, card_types: Vec<CardType>) -> CardMeta {
    CardMeta {
        name: name.to_owned(),
        mana_value: mv,
        mana_cost: format!("{{{mv}}}"),
        card_types,
        supertypes: if is_basic {
            vec![CardSupertype::Basic]
        } else {
            Vec::new()
        },
        subtypes: Vec::new(),
        has_activated_ability: false,
        allow_any_number: false,
    }
}

#[test]
fn bo3_swap_conservation_timer_lock_and_digest_determinism() {
    let counts = Bo3SwapCounts {
        main: BO3_MIN_MAINBOARD_CARDS,
        side: BO3_MAX_SIDEBOARD_CARDS,
        registered_total: BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS,
    };
    assert_eq!(
        validate_bo3_pool_counts_pure(counts.main, counts.side, counts.registered_total),
        Ok(())
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(BO3_MIN_MAINBOARD_CARDS - 1, BO3_MAX_SIDEBOARD_CARDS, 74),
        Err(Bo3AuditError::MainboardBelowMinimum {
            actual: 59,
            min: BO3_MIN_MAINBOARD_CARDS,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(BO3_MIN_MAINBOARD_CARDS, BO3_MAX_SIDEBOARD_CARDS + 1, 76),
        Err(Bo3AuditError::SideboardAboveMaximum {
            actual: 16,
            max: BO3_MAX_SIDEBOARD_CARDS,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(u32::MAX, 1, u32::MAX),
        Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: u32::MAX,
            actual_total: u32::MAX,
        })
    );
    assert_eq!(
        validate_bo3_pool_counts_pure(u32::MAX, 10, u32::MAX),
        Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: u32::MAX,
            actual_total: u32::MAX,
        })
    );

    let after_in = apply_bo3_swap_in_pure(counts, 4).expect("swap in 4");
    assert_eq!(after_in.main, 64);
    assert_eq!(after_in.side, 11);
    let after_out = apply_bo3_swap_out_pure(after_in, 4).expect("swap out 4");
    assert_eq!(after_out, counts);
    let after_pair = apply_bo3_swap_pair_pure(counts, 3).expect("pair swap 3/3");
    assert_eq!(after_pair, counts);
    assert_eq!(bo3_counts_digest(after_pair), bo3_counts_digest(counts));
    assert!(matches!(
        apply_bo3_swap_in_pure(counts, 16),
        Err(Bo3AuditError::SwapCountExceedsSource {
            requested: 16,
            available: 15,
        })
    ));

    // Timer validation, manual lock, and timeout auto-lock.
    assert!(matches!(
        SideboardTimerAuditState::new(0),
        Err(Bo3AuditError::TimerDurationOutOfBounds { secs: 0, .. })
    ));
    assert!(matches!(
        SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS + 1),
        Err(Bo3AuditError::TimerDurationOutOfBounds { .. })
    ));
    let timer = SideboardTimerAuditState::new(SIDEBOARD_TIMER_SECS).expect("valid 120s timer");
    assert!(is_editing_allowed_pure(timer));
    let locked = manual_lock_timer_pure(timer);
    assert_eq!(locked.status, SideboardTimerStatus::LockedManual);
    assert!(!is_editing_allowed_pure(locked));
    let timed_out = tick_sideboard_timer_pure(timer, u64::MAX);
    assert_eq!(timed_out.remaining_ms, 0);
    assert_eq!(timed_out.status, SideboardTimerStatus::AutoLockedTimeout);
    assert!(!is_editing_allowed_pure(timed_out));
}

#[test]
fn sideboard_guide_rejects_excess_and_wishboard_preserves_singleton() {
    let pool = DeckPool {
        mainboard: BTreeMap::from([("Island".to_owned(), 56), ("Delver".to_owned(), 4)]),
        sideboard: BTreeMap::from([("Pyroblast".to_owned(), 2)]),
        companion: None,
    };

    let bad_guide = SideboardGuide {
        matchup_id: "over-in".to_owned(),
        on_play: false,
        cards_in: vec![SideboardSwapEntry::new("Pyroblast", 3)],
        cards_out: vec![SideboardSwapEntry::new("Delver", 3)],
        notes: String::new(),
    };
    assert_eq!(
        validate_and_apply_guide(&pool, &bad_guide),
        Err(TournamentClockError::InsufficientCopies {
            card: "Pyroblast".to_owned(),
            zone: "sideboard",
            need: 3,
            have: 2,
        })
    );

    let ok_guide = SideboardGuide {
        matchup_id: "balanced".to_owned(),
        on_play: true,
        cards_in: vec![SideboardSwapEntry::new("Pyroblast", 2)],
        cards_out: vec![SideboardSwapEntry::new("Delver", 2)],
        notes: String::new(),
    };
    let next = validate_and_apply_guide(&pool, &ok_guide).expect("valid guide");
    assert_eq!(next.mainboard_count(), 60);
    assert_eq!(next.sideboard_count(), 2);

    // Wishboard enforces non-basic singleton across swap.
    let catalog = BTreeMap::from([
        (
            "Mana Vault".to_owned(),
            make_meta("Mana Vault", 1, false, vec![CardType::Artifact]),
        ),
        (
            "Sol Ring".to_owned(),
            make_meta("Sol Ring", 1, false, vec![CardType::Artifact]),
        ),
    ]);
    let mut main_99 = BTreeMap::from([("Mana Vault".to_owned(), 1)]);
    let mut wb = CommanderWishboard {
        mode: WishboardMode::Rule0TenCardWishboard,
        commander_color_identity_mask: 0b11111,
        cards: BTreeMap::from([("Mana Vault".to_owned(), 1), ("Sol Ring".to_owned(), 1)]),
        companion: None,
    };
    assert_eq!(
        execute_wish_swap(
            &mut main_99,
            &mut wb,
            "Mana Vault",
            "Sol Ring",
            &catalog,
            0,
            2,
        ),
        Err(TournamentClockError::WishboardNotSingleton {
            card: "Mana Vault".to_owned(),
            qty: 2,
        })
    );
}
