#![forbid(unsafe_code)]

use ef_roguelike_pvpve::{
    BetrayalWindowError, RAID_SEAT_COUNT, RaidSafetyError, RaidSeatOutcome, RaidSeatVaultState,
    settle_four_seat_raid, split_loot_exact_conserved, tick_extraction_timer_pure,
};

#[test]
fn four_seat_raid_settlement_guarantees_starter_and_design_immunity() {
    let mut s0 = RaidSeatVaultState::new(0, 3).with_learned_design(5);
    s0.banked_materials = 100;
    s0.pending_raid_materials = 40;

    let mut s1 = RaidSeatVaultState::new(1, 2).with_learned_design(12);
    s1.banked_materials = 200;
    s1.pending_raid_materials = 60;

    let mut s2 = RaidSeatVaultState::new(2, 4).with_learned_design(0);
    s2.banked_materials = 50;
    s2.pending_raid_materials = 75;

    let mut s3 = RaidSeatVaultState::new(3, 1).with_learned_design(63);
    s3.banked_materials = 0;
    s3.pending_raid_materials = 25;

    let report = settle_four_seat_raid(
        [s0, s1, s2, s3],
        [
            RaidSeatOutcome::Extracted,
            RaidSeatOutcome::Eliminated,
            RaidSeatOutcome::Betrayed,
            RaidSeatOutcome::Extracted,
        ],
    )
    .expect("settlement succeeds");

    assert_eq!(report.starters_lost, 0);
    assert_eq!(report.learned_designs_lost, 0);
    assert_eq!(report.total_materials_banked, 65);
    assert_eq!(report.total_materials_forfeited, 135);
    assert_eq!(report.seats[0].banked_materials, 140);
    assert_eq!(report.seats[1].banked_materials, 200);
    assert_eq!(report.seats[2].banked_materials, 50);
    assert_eq!(report.seats[3].banked_materials, 25);
    assert!(report.seats.iter().all(|s| s.pending_raid_materials == 0));

    // Reject duplicate seat index and out-of-range design slot.
    let dup = settle_four_seat_raid(
        [s0, s0, s2, s3],
        [RaidSeatOutcome::Extracted; RAID_SEAT_COUNT],
    );
    assert!(matches!(
        dup,
        Err(RaidSafetyError::DuplicateSeatIndex { seat_index: 0 })
    ));
    assert!(matches!(
        s0.try_with_learned_design(64),
        Err(RaidSafetyError::DesignSlotOutOfRange { slot: 64 })
    ));
}

#[test]
fn loot_split_and_extraction_timer_conserve_exact_totals() {
    let shares = split_loot_exact_conserved(1_000, [1, 2, 3, 4]).expect("split");
    assert_eq!(shares.iter().sum::<u64>(), 1_000);

    let odd_shares = split_loot_exact_conserved(u64::MAX, [1, 1, 1, 0]).expect("u64 max split");
    assert_eq!(
        odd_shares.iter().map(|&v| u128::from(v)).sum::<u128>(),
        u128::from(u64::MAX)
    );
    assert_eq!(
        split_loot_exact_conserved(500, [0, 0, 0, 0]),
        Err(BetrayalWindowError::ZeroTotalWeights)
    );

    let (rem, elapsed) = tick_extraction_timer_pure(90, 0, 120);
    assert_eq!(rem, 0);
    assert_eq!(elapsed, 90);
    assert_eq!(rem + elapsed, 90);
}
