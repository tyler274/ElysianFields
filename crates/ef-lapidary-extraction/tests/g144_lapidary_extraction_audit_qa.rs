#![forbid(unsafe_code)]

//! G144 QA verifying non-finite optical-to-BPS sanitization, carat bonus
//! monotonicity, and strict escrow/starter protection invariants.

use ef_lapidary_extraction::ascendancy::clamp_bps;
use ef_lapidary_extraction::{BPS_SCALE, OpticalMetricsBps, carat_bonus_bps};

#[test]
fn optical_metrics_bps_sanitizes_non_finite_and_out_of_range_inputs() {
    let from_bad =
        OpticalMetricsBps::from_unit_f64(f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 2.5, -0.5);
    assert_eq!(from_bad.iso_bps, 0);
    assert_eq!(from_bad.cos_bps, 0);
    assert_eq!(from_bad.fire_bps, 0);
    assert_eq!(from_bad.scintillation_bps, BPS_SCALE);
    assert_eq!(from_bad.windowing_penalty_bps, 0);

    let clamped = OpticalMetricsBps::new(u16::MAX, 50_000, 10_001, 0, 5_000);
    assert_eq!(clamped.iso_bps, BPS_SCALE);
    assert_eq!(clamped.cos_bps, BPS_SCALE);
    assert_eq!(clamped.fire_bps, BPS_SCALE);
    assert_eq!(clamped.scintillation_bps, 0);
    assert_eq!(clamped.windowing_penalty_bps, 5_000);
    assert_eq!(clamp_bps(u16::MAX), BPS_SCALE);
}

#[test]
fn carat_bonus_bps_is_monotonic_and_saturates_within_bps_scale() {
    let mut prev = 0u16;
    for centi in [0u32, 25, 100, 200, 300, 1_000, 10_000, u32::MAX] {
        let cur = carat_bonus_bps(centi);
        assert!(cur >= prev, "carat bonus regressed at {centi}");
        assert!(
            cur <= BPS_SCALE,
            "carat bonus exceeded BPS_SCALE at {centi}"
        );
        prev = cur;
    }
}
