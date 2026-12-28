#![forbid(unsafe_code)]
//! Integration tests for 4-seat PvPvE extraction raid settlement preserving
//! starter decks, banked stash, and permanently learned gem designs.

use ef_roguelike_pvpve::{
    RAID_SAFETY_KANI_HARNESS_COUNT, RaidSafetyError, RaidSeatOutcome, RaidSeatVaultState,
    settle_four_seat_raid,
};

#[test]
fn four_seat_pvpve_raid_preserves_starters_banked_stash_and_designs_across_outcomes() {
    assert_eq!(RAID_SAFETY_KANI_HARNESS_COUNT, 2);
    let seats = [
        RaidSeatVaultState {
            pending_raid_materials: 50,
            banked_materials: 100,
            ..RaidSeatVaultState::new(0, 4).with_learned_design(3)
        },
        RaidSeatVaultState {
            pending_raid_materials: 35,
            banked_materials: 80,
            ..RaidSeatVaultState::new(1, 3).with_learned_design(5)
        },
        RaidSeatVaultState {
            pending_raid_materials: 20,
            banked_materials: 60,
            ..RaidSeatVaultState::new(2, 5).with_learned_design(9)
        },
        RaidSeatVaultState {
            pending_raid_materials: 15,
            banked_materials: 40,
            ..RaidSeatVaultState::new(3, 2).with_learned_design(12)
        },
    ];
    let outcomes = [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Betrayed,
        RaidSeatOutcome::Extracted,
    ];

    let r1 = settle_four_seat_raid(seats, outcomes).expect("distinct seats settle cleanly");
    let r2 = settle_four_seat_raid(seats, outcomes).expect("deterministic repeat settlement");
    assert_eq!(r1, r2);
    assert_eq!(r1.starters_lost, 0);
    assert_eq!(r1.learned_designs_lost, 0);
    assert_eq!(r1.total_materials_banked, 65);
    assert_eq!(r1.total_materials_forfeited, 55);
    assert_eq!(r1.settlement_digest_hex.len(), 16);

    assert_eq!(r1.seats[0].banked_materials, 150);
    assert_eq!(r1.seats[1].banked_materials, 80);
    assert_eq!(r1.seats[1].forfeited_raid_materials, 35);
    assert_eq!(r1.seats[2].banked_materials, 60);
    assert_eq!(r1.seats[2].forfeited_raid_materials, 20);
    assert_eq!(r1.seats[3].banked_materials, 55);

    for (after, before) in r1.seats.iter().zip(seats.iter()) {
        assert_eq!(after.starter_decks_count, before.starter_decks_count);
        assert_eq!(after.learned_design_mask, before.learned_design_mask);
        assert_eq!(after.pending_raid_materials, 0);
    }
}

#[test]
fn raid_safety_rejects_out_of_range_design_slot_and_duplicate_or_oob_seats() {
    let base = RaidSeatVaultState::new(0, 2);
    assert_eq!(
        base.try_with_learned_design(64),
        Err(RaidSafetyError::DesignSlotOutOfRange { slot: 64 })
    );
    assert_eq!(
        base.try_with_learned_design(255),
        Err(RaidSafetyError::DesignSlotOutOfRange { slot: 255 })
    );
    let learned = base
        .try_with_learned_design(63)
        .expect("slot 63 is valid in u64 mask");
    assert_eq!(learned.learned_design_count(), 1);

    let outcomes = [RaidSeatOutcome::Extracted; 4];
    let dup_seats = [
        RaidSeatVaultState::new(0, 1),
        RaidSeatVaultState::new(1, 1),
        RaidSeatVaultState::new(1, 1),
        RaidSeatVaultState::new(3, 1),
    ];
    assert_eq!(
        settle_four_seat_raid(dup_seats, outcomes),
        Err(RaidSafetyError::DuplicateSeatIndex { seat_index: 1 })
    );

    let oob_seats = [
        RaidSeatVaultState::new(0, 1),
        RaidSeatVaultState::new(1, 1),
        RaidSeatVaultState::new(2, 1),
        RaidSeatVaultState::new(4, 1),
    ];
    assert_eq!(
        settle_four_seat_raid(oob_seats, outcomes),
        Err(RaidSafetyError::SeatIndexOutOfRange { seat_index: 4 })
    );
}
