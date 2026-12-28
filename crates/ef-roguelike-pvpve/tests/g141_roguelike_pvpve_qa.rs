#![forbid(unsafe_code)]
//! Wave G141.51 QA suite for `ef-roguelike-pvpve`.
//!
//! Covers:
//! - Betrayal extraction FSM phase gating, seat bounds, duplicate betrayal rejection
//! - Extraction timer clamping and exact conservation (`remaining + elapsed == total`)
//! - Exact `u128` remainder-distributed loot split conservation including huge totals
//! - 4-seat raid settlement isolating pending satchel loot from starters/designs/banked stash
//! - Duplicate/out-of-range seat rejection and deterministic FNV-1a settlement digests

use ef_roguelike_pvpve::{
    BetrayalExtractionState, BetrayalWindowError, BetrayalWindowPhase, MAX_EXTRACTION_TIMER_SECS,
    MIN_EXTRACTION_TIMER_SECS, RAID_SEAT_COUNT, RaidSafetyError, RaidSeatOutcome,
    RaidSeatVaultState, clamp_extraction_timer_secs, settle_four_seat_raid,
    settle_raider_with_starter_immunity, split_loot_exact_conserved, tick_extraction_timer_pure,
};

#[test]
fn betrayal_window_fsm_timer_conservation_and_loot_split_hold() {
    assert_eq!(clamp_extraction_timer_secs(0), MIN_EXTRACTION_TIMER_SECS);
    assert_eq!(
        clamp_extraction_timer_secs(u32::MAX),
        MAX_EXTRACTION_TIMER_SECS
    );

    let (rem, el) = tick_extraction_timer_pure(30, 10, u32::MAX);
    assert_eq!(rem, 0);
    assert_eq!(el, 40);

    let mut fsm = BetrayalExtractionState::new(60);
    assert_eq!(fsm.phase, BetrayalWindowPhase::LockedCoOp);
    assert!(fsm.is_timer_conserved());

    // Cannot betray or extract in LockedCoOp.
    assert_eq!(
        fsm.declare_betrayal(0),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    );
    assert_eq!(
        fsm.start_extraction(),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    );

    fsm.open_betrayal_window().expect("open");
    assert_eq!(
        fsm.declare_betrayal(RAID_SEAT_COUNT as u8),
        Err(BetrayalWindowError::SeatOutOfBounds {
            seat: RAID_SEAT_COUNT as u8
        })
    );
    fsm.declare_betrayal(2).expect("seat 2 betrays");
    assert_eq!(
        fsm.declare_betrayal(2),
        Err(BetrayalWindowError::AlreadyBetrayed { seat: 2 })
    );
    fsm.start_extraction().expect("start extraction");
    let d1 = fsm.digest_u64();
    fsm.tick_extraction(25).expect("tick 25");
    assert!(fsm.is_timer_conserved());
    assert_eq!(fsm.remaining_secs, 35);
    assert_eq!(fsm.elapsed_secs, 25);
    assert_ne!(fsm.digest_u64(), d1);

    fsm.tick_extraction(100).expect("overshoot tick");
    assert!(fsm.is_timer_conserved());
    assert_eq!(fsm.phase, BetrayalWindowPhase::Resolved);
    assert_eq!(fsm.remaining_secs, 0);
    assert_eq!(fsm.elapsed_secs, 60);

    // Zero total weights fails closed.
    assert_eq!(
        split_loot_exact_conserved(1_000, [0, 0, 0, 0]),
        Err(BetrayalWindowError::ZeroTotalWeights)
    );
    // Odd total & huge u64::MAX conserve sum exactly with zero overflow/loss.
    for (total, weights) in [
        (101u64, [1, 2, 3, 4]),
        (u64::MAX, [1, 1, 1, 1]),
        (u64::MAX, [1, 0, 2, 0]),
        (7u64, [3, 3, 3, 0]),
    ] {
        let shares = split_loot_exact_conserved(total, weights).expect("split");
        let sum: u128 = shares.iter().map(|&s| u128::from(s)).sum();
        assert_eq!(sum, u128::from(total));
    }
}

#[test]
fn four_seat_raid_settlement_protects_starters_designs_and_determinism() {
    let mut s0 = RaidSeatVaultState::new(0, 2)
        .try_with_learned_design(0)
        .expect("slot 0");
    s0.banked_materials = 50;
    s0.pending_raid_materials = 25;

    assert_eq!(
        s0.try_with_learned_design(64),
        Err(RaidSafetyError::DesignSlotOutOfRange { slot: 64 })
    );

    let mut s1 = RaidSeatVaultState::new(1, 1)
        .try_with_learned_design(5)
        .expect("slot 5");
    s1.banked_materials = 100;
    s1.pending_raid_materials = 40;

    let mut s2 = RaidSeatVaultState::new(2, 3)
        .try_with_learned_design(63)
        .expect("slot 63");
    s2.banked_materials = 10;
    s2.pending_raid_materials = 15;

    let mut s3 = RaidSeatVaultState::new(3, 1);
    s3.banked_materials = 0;
    s3.pending_raid_materials = u64::MAX;

    let seats = [s0, s1, s2, s3];
    let outcomes = [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Betrayed,
        RaidSeatOutcome::Extracted,
    ];

    // Duplicate and out-of-range seats fail closed.
    let mut dup = seats;
    dup[1].seat_index = 0;
    assert_eq!(
        settle_four_seat_raid(dup, outcomes),
        Err(RaidSafetyError::DuplicateSeatIndex { seat_index: 0 })
    );
    let mut oob = seats;
    oob[3].seat_index = 4;
    assert_eq!(
        settle_four_seat_raid(oob, outcomes),
        Err(RaidSafetyError::SeatIndexOutOfRange { seat_index: 4 })
    );

    let rep_a = settle_four_seat_raid(seats, outcomes).expect("settle a");
    let rep_b = settle_four_seat_raid(seats, outcomes).expect("settle b");
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.starters_lost, 0);
    assert_eq!(rep_a.learned_designs_lost, 0);
    assert_eq!(rep_a.seats[0].banked_materials, 75);
    assert_eq!(rep_a.seats[1].banked_materials, 100);
    assert_eq!(rep_a.seats[1].forfeited_raid_materials, 40);
    assert_eq!(rep_a.seats[2].banked_materials, 10);
    assert_eq!(rep_a.seats[2].forfeited_raid_materials, 15);
    assert_eq!(rep_a.seats[3].banked_materials, u64::MAX);
    for (idx, seat) in rep_a.seats.iter().enumerate() {
        assert_eq!(seat.pending_raid_materials, 0);
        assert_eq!(seat.starter_decks_count, seats[idx].starter_decks_count);
        assert_eq!(seat.learned_design_mask, seats[idx].learned_design_mask);
    }

    let (_, immune) = settle_raider_with_starter_immunity(s1, RaidSeatOutcome::Betrayed);
    assert!(immune);
}
