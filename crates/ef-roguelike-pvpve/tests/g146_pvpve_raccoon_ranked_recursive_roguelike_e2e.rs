//! G146 E2E coverage for `ef-roguelike-pvpve`: exact `u128` loot split
//! conservation and extraction timer conservation invariants.

#![forbid(unsafe_code)]

use ef_roguelike_pvpve::{split_loot_exact_conserved, tick_extraction_timer_pure};

#[test]
fn roguelike_pvpve_loot_split_and_timer_conserve_exact_totals() {
    assert!(split_loot_exact_conserved(1_000, [0, 0, 0, 0]).is_err());
    for total in [0_u64, 1, 99, 1_000_003, u64::MAX] {
        let shares = split_loot_exact_conserved(total, [1, 2, 3, 5]).expect("valid split");
        let sum: u128 = shares.iter().map(|&s| u128::from(s)).sum();
        assert_eq!(sum, u128::from(total));
    }

    let (rem, elap) = tick_extraction_timer_pure(100, 20, u32::MAX);
    assert_eq!(rem, 0);
    assert_eq!(elap, 120);
}
