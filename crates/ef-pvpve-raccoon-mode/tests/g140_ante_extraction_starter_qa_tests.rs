//! Integration QA for extraction pool conservation, betrayal cooldown/stack caps,
//! Ante-style non-starter wager gating, and unconditional starter-deck protection
//! in `ef-pvpve-raccoon-mode`.

use ef_pvpve_raccoon_mode::{
    BetrayalGuard, BetrayalResponse, DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS,
    DEFAULT_MIN_BETRAYAL_TURN, DEFAULT_MIN_VAULT_FRAGMENTS, ExtractionPoolState,
    MAX_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_STACK_CAP, RACCOON_BOUNDS_KANI_HARNESS_COUNT,
    RaccoonBoundsError, RaccoonRaidSession, RaidError, SeatId, SeatSetup, TrashPandaAgenda,
    can_forfeit_deck_item, can_forfeit_starter_deck, can_trigger_betrayal_pure,
    clamp_betrayal_cooldown_pure, clamp_betrayal_stacks_pure, showcase_pvpve_raccoon_mode,
    tick_betrayal_cooldown_pure,
};

#[test]
fn extraction_pool_conserves_totals_and_fails_closed_on_invalid_transitions() {
    let mut pool = ExtractionPoolState::new(1_000);
    assert!(pool.is_conserved());
    assert_eq!(pool.extracted, 0);
    assert_eq!(pool.forfeited, 0);
    assert_eq!(pool.remaining, 1_000);

    // Chain alternating extractions and non-starter forfeitures.
    let steps = [
        (true, 125_u64),
        (false, 75_u64),
        (true, 300_u64),
        (false, 200_u64),
        (true, 300_u64),
    ];
    for (is_extract, amount) in steps {
        pool = if is_extract {
            pool.extract_checked(amount).expect("valid extract")
        } else {
            pool.forfeit_checked(amount, false)
                .expect("valid non-starter forfeit")
        };
        assert!(pool.is_conserved());
        assert_eq!(
            u128::from(pool.extracted) + u128::from(pool.forfeited) + u128::from(pool.remaining),
            u128::from(pool.total)
        );
    }

    assert_eq!(pool.extracted, 725);
    assert_eq!(pool.forfeited, 275);
    assert_eq!(pool.remaining, 0);

    // Over-drawing an exhausted pool fails closed.
    assert_eq!(
        pool.extract_checked(1),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 1,
            remaining: 0,
        })
    );
    assert_eq!(
        pool.forfeit_checked(1, false),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 1,
            remaining: 0,
        })
    );

    // Corrupted / unconserved pool fails closed on both paths.
    let broken = ExtractionPoolState {
        total: 100,
        extracted: 60,
        forfeited: 25,
        remaining: 25,
    };
    assert!(!broken.is_conserved());
    assert_eq!(
        broken.extract_checked(1),
        Err(RaccoonBoundsError::PoolConservationMismatch {
            accounted: 110,
            total: 100,
        })
    );
    assert_eq!(
        broken.forfeit_checked(1, false),
        Err(RaccoonBoundsError::PoolConservationMismatch {
            accounted: 110,
            total: 100,
        })
    );

    // Large pools near u64::MAX preserve exact conservation without wrapping.
    let huge = ExtractionPoolState::new(u64::MAX);
    let huge_after = huge
        .extract_checked(u64::MAX - 500)
        .expect("extract near u64 max");
    assert!(huge_after.is_conserved());
    let huge_final = huge_after
        .forfeit_checked(500, false)
        .expect("forfeit remainder");
    assert_eq!(huge_final.extracted, u64::MAX - 500);
    assert_eq!(huge_final.forfeited, 500);
    assert_eq!(huge_final.remaining, 0);
    assert!(huge_final.is_conserved());
}

#[test]
fn starter_deck_protection_and_ante_wager_gating_always_fail_closed() {
    assert!(!can_forfeit_starter_deck());
    assert!(!can_forfeit_deck_item(true));
    assert!(can_forfeit_deck_item(false));

    // Starter-deck forfeiture is blocked regardless of amount or pool state.
    let valid_pool = ExtractionPoolState::new(250);
    for amount in [0_u64, 1, 100, 250, 500, u64::MAX] {
        assert_eq!(
            valid_pool.forfeit_checked(amount, true),
            Err(RaccoonBoundsError::StarterDeckProtected)
        );
    }

    // Even on an unconserved pool, starter-deck protection triggers first.
    let corrupted_pool = ExtractionPoolState {
        total: 10,
        extracted: 9,
        forfeited: 9,
        remaining: 9,
    };
    assert_eq!(
        corrupted_pool.forfeit_checked(1, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );

    // Non-starter Ante wager items are allowed only when conserved and covered.
    let after_wager = valid_pool
        .forfeit_checked(75, false)
        .expect("non-starter wager succeeds");
    assert_eq!(after_wager.forfeited, 75);
    assert_eq!(after_wager.remaining, 175);
    assert!(after_wager.is_conserved());

    // Saturated forfeited counter with zero remaining fails closed without wrapping.
    let saturated_forfeit = ExtractionPoolState {
        total: u64::MAX,
        extracted: 0,
        forfeited: u64::MAX,
        remaining: 0,
    };
    assert_eq!(
        saturated_forfeit.forfeit_checked(1, false),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 1,
            remaining: 0,
        })
    );
}

#[test]
fn betrayal_cooldown_stack_caps_and_live_raid_conservation_hold() {
    assert_eq!(RACCOON_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Cooldown clamping stays within [default, max].
    for raw in [0_u32, 1, 5, MAX_BETRAYAL_COOLDOWN_TURNS, 500, u32::MAX] {
        let clamped = clamp_betrayal_cooldown_pure(raw);
        assert!(clamped >= DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS);
        assert!(clamped <= MAX_BETRAYAL_COOLDOWN_TURNS);
        let ticked = tick_betrayal_cooldown_pure(clamped, 1);
        assert!(ticked < clamped);
        assert_eq!(tick_betrayal_cooldown_pure(clamped, u32::MAX), 0);
    }

    // Stack cap never exceeds MAX_BETRAYAL_STACK_CAP.
    for raw_stacks in [0_u8, 1, 3, MAX_BETRAYAL_STACK_CAP, 99, u8::MAX] {
        assert!(clamp_betrayal_stacks_pure(raw_stacks) <= MAX_BETRAYAL_STACK_CAP);
    }

    // Exact boundary matrix for can_trigger_betrayal_pure.
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN - 1,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS - 1,
        0,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        1,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        MAX_BETRAYAL_STACK_CAP
    ));
    assert!(can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        MAX_BETRAYAL_STACK_CAP - 1
    ));

    // Verify end-to-end showcase raid conservation and turn-1 guard.
    let showcase = showcase_pvpve_raccoon_mode();
    assert!(showcase.turn_one_betrayal_blocked);
    assert!(showcase.conservation.conserved);
    assert!(showcase.conservation.all_curios_unique);
    assert_eq!(
        showcase.conservation.expected_fragments,
        showcase.conservation.actual_fragments
    );
    assert_eq!(
        showcase.conservation.expected_curios,
        showcase.conservation.actual_curios
    );

    // Explicit 2-player raid verifying empty-vault guard and loyalist fortify conservation.
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 20,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 20,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
    ];
    let mut session = RaccoonRaidSession::new(
        "g140-qa-ante-extraction",
        setups,
        "Vault Warden",
        60,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid 2-player raid");

    assert!(matches!(
        session.trigger_betrayal(SeatId(0)),
        Err(RaidError::BetrayalTooEarly { .. })
    ));
    session.advance_turn().expect("advance to turn 2");
    assert!(matches!(
        session.trigger_betrayal(SeatId(0)),
        Err(RaidError::VaultEmptyForBetrayal { .. })
    ));

    let _ = session
        .deposit_loot(100, Some(("Amber Relic".to_owned(), "Stellar".to_owned())))
        .expect("deposit loot");
    assert!(session.verify_loot_conservation().conserved);

    let _ = session
        .trigger_betrayal(SeatId(0))
        .expect("trigger betrayal on turn 2");
    session
        .respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify response");
    let _ = session
        .finalize_betrayal_window()
        .expect("finalize betrayal window");

    let report = session.verify_loot_conservation();
    assert!(report.conserved);
    assert!(report.all_curios_unique);
    assert_eq!(report.expected_fragments, report.actual_fragments);
    assert_eq!(report.expected_curios, report.actual_curios);
}
