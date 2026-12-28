#![forbid(unsafe_code)]

use ef_mtg_tournament::{
    MIN_MWP_FLOOR, SwissTournamentConfig, TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS,
    TournamentFormat, average_two_opponents_bps_pure, clamp_tiebreaker_bps_pure,
    run_swiss_tournament, win_percentage_bps_clamped_pure,
};

#[test]
fn g144_swiss_tiebreaker_bounds_and_deterministic_standings() {
    assert_eq!(clamp_tiebreaker_bps_pure(0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(clamp_tiebreaker_bps_pure(u16::MAX), TIEBREAKER_CEIL_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(5, 3), TIEBREAKER_CEIL_BPS);
    let avg = average_two_opponents_bps_pure(u16::MAX, 0);
    assert!((TIEBREAKER_FLOOR_BPS..=TIEBREAKER_CEIL_BPS).contains(&avg));

    let cfg = SwissTournamentConfig {
        format: TournamentFormat::DuelCommander1v1,
        player_count: 8,
        rounds: 3,
        seed: 0x1440_0040,
    };
    let r1 = run_swiss_tournament(&cfg).expect("swiss 1");
    let r2 = run_swiss_tournament(&cfg).expect("swiss 2");
    assert_eq!(r1, r2);
    assert!(r1.passed);
    assert!(r1.invariant_violations.is_empty());
    for row in &r1.standings {
        assert!(row.omw_pct.is_finite());
        assert!((MIN_MWP_FLOOR - 1e-5..=1.0 + 1e-5).contains(&row.omw_pct));
    }
}
