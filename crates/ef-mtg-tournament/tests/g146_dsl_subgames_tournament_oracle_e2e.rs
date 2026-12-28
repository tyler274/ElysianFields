//! G146 E2E coverage for `ef-mtg-tournament`: tiebreaker clamping,
//! bye count math, and repeat-pair guard invariants.

#![forbid(unsafe_code)]

use ef_mtg_tournament::{
    TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS, average_opponent_tiebreaker_bps,
    clamp_tiebreaker_bps_pure, expected_bye_count_pure, is_repeat_pair_pure,
    win_percentage_bps_clamped_pure,
};

#[test]
fn tournament_tiebreakers_and_bye_counts_stay_bounded() {
    assert_eq!(clamp_tiebreaker_bps_pure(0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(clamp_tiebreaker_bps_pure(u16::MAX), TIEBREAKER_CEIL_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(
        win_percentage_bps_clamped_pure(u32::MAX, 1),
        TIEBREAKER_CEIL_BPS
    );
    assert_eq!(expected_bye_count_pure(8), 0);
    assert_eq!(expected_bye_count_pure(7), 1);
    assert!(is_repeat_pair_pure(1 << 2, 2));
    assert!(!is_repeat_pair_pure(1 << 2, 3));
    assert!(average_opponent_tiebreaker_bps(&[]) >= TIEBREAKER_FLOOR_BPS);
}
