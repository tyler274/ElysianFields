use std::collections::BTreeMap;

use ef_design_workbench::{
    BPS_MAX, ColorPieStats, ManaCurveStats, WORKBENCH_BOUNDS_KANI_HARNESS_COUNT,
    WorkbenchBoundsError, clamp_balance_bps_pure, clamp_color_pie_shares_bps, color_share_bps_pure,
    validate_curve_conservation_pure, validate_mana_curve_stats,
};

#[test]
fn curve_conservation_and_overflow_guards() {
    assert_eq!(WORKBENCH_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        validate_curve_conservation_pure([1, 3, 5, 4, 2, 1, 0], 16),
        Ok(16)
    );
    assert_eq!(
        validate_curve_conservation_pure([1, 3, 5, 4, 2, 1, 0], 15),
        Err(WorkbenchBoundsError::CurveSumMismatch {
            bucket_sum: 16,
            total_nonlands: 15,
        })
    );
    assert_eq!(
        validate_curve_conservation_pure([u32::MAX, 1, 0, 0, 0, 0, 0], u32::MAX),
        Err(WorkbenchBoundsError::CounterOverflow)
    );

    let mut curve_counts = BTreeMap::new();
    curve_counts.insert(1, 4);
    curve_counts.insert(2, 6);
    curve_counts.insert(3, 5);
    let stats = ManaCurveStats {
        curve_counts,
        total_nonland_cards: 15,
        avg_mana_value_x100: 206,
    };
    assert_eq!(validate_mana_curve_stats(&stats), Ok(15));
}

#[test]
fn color_balance_basis_points_clamp_and_fail_closed() {
    assert_eq!(clamp_balance_bps_pure(0), 0);
    assert_eq!(clamp_balance_bps_pure(5_250), 5_250);
    assert_eq!(clamp_balance_bps_pure(99_999), BPS_MAX);

    assert_eq!(
        color_share_bps_pure(1, 0),
        Err(WorkbenchBoundsError::ZeroColorTotal)
    );
    assert_eq!(color_share_bps_pure(2, 5), Ok(4_000));
    assert_eq!(color_share_bps_pure(8, 5), Ok(BPS_MAX));

    let mut shares_bps = BTreeMap::new();
    shares_bps.insert("U".to_owned(), 12_500);
    shares_bps.insert("W".to_owned(), 3_500);
    let pie = ColorPieStats {
        counts: BTreeMap::new(),
        shares_bps,
        colorless_count: 0,
        multicolor_count: 0,
        imbalance_warnings: Vec::new(),
    };
    assert_eq!(
        clamp_color_pie_shares_bps(&pie),
        vec![("U".to_owned(), BPS_MAX), ("W".to_owned(), 3_500)]
    );
}
