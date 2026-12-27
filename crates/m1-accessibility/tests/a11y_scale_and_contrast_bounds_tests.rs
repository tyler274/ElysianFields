use m1_accessibility::{
    A11Y_BOUNDS_KANI_HARNESS_COUNT, A11yBoundsError, ContrastTier, DEFAULT_FONT_SCALE_BPS,
    MAX_FONT_SCALE_BPS, MAX_TOUCH_TARGET_DP, MIN_FONT_SCALE_BPS, MIN_TOUCH_TARGET_DP,
    clamp_font_scale_bps_pure, clamp_touch_target_dp_pure, contrast_ratio_x100_pure,
    validate_contrast_tier_pure, validate_font_scale_bps_pure, validate_touch_target_dp_pure,
};

#[test]
fn font_scale_and_touch_target_bounds_enforced() {
    assert_eq!(A11Y_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_font_scale_bps_pure(0), MIN_FONT_SCALE_BPS);
    assert_eq!(
        clamp_font_scale_bps_pure(DEFAULT_FONT_SCALE_BPS),
        DEFAULT_FONT_SCALE_BPS
    );
    assert_eq!(clamp_font_scale_bps_pure(u32::MAX), MAX_FONT_SCALE_BPS);
    assert_eq!(
        validate_font_scale_bps_pure(5_000),
        Err(A11yBoundsError::FontScaleOutOfRange { scale_bps: 5_000 })
    );
    assert_eq!(validate_font_scale_bps_pure(12_500), Ok(12_500));

    assert_eq!(clamp_touch_target_dp_pure(12), MIN_TOUCH_TARGET_DP);
    assert_eq!(clamp_touch_target_dp_pure(999), MAX_TOUCH_TARGET_DP);
    assert_eq!(
        validate_touch_target_dp_pure(43),
        Err(A11yBoundsError::TouchTargetBelowMinimum { size_dp: 43 })
    );
    assert_eq!(validate_touch_target_dp_pure(44), Ok(44));
}

#[test]
fn integer_contrast_ratio_and_wcag_tiers() {
    assert_eq!(contrast_ratio_x100_pure(1_000, 0), 2_100);
    assert_eq!(contrast_ratio_x100_pure(0, 1_000), 2_100);
    assert_eq!(contrast_ratio_x100_pure(500, 500), 100);
    assert_eq!(
        validate_contrast_tier_pure(1_000, 0, ContrastTier::AaaNormal),
        Ok(2_100)
    );
    assert_eq!(
        validate_contrast_tier_pure(300, 100, ContrastTier::AaNormal),
        Err(A11yBoundsError::ContrastBelowThreshold {
            ratio_x100: 233,
            required_x100: 450,
        })
    );
}
