#![forbid(unsafe_code)]
//! G144.92 QA suite for `m1-accessibility`.
//!
//! Covers WCAG contrast zero-div safety, integer/float palette conformance,
//! text-scale rejection on non-finite values, and reduced-motion clamping.

use m1_accessibility::{
    A11yBoundsError, ContrastTier, MAX_FONT_SCALE_BPS, MAX_TOUCH_TARGET_DP, MIN_FONT_SCALE_BPS,
    MIN_TOUCH_TARGET_DP, MotionPolicy, PaletteTheme, ReducedMotion, SrgbColor, TextScale,
    TextScaleError, clamp_font_scale_bps_pure, clamp_touch_target_dp_pure, contrast_ratio,
    contrast_ratio_x100_pure, elysian_palette, validate_contrast_tier_pure, verify_palette_wcag_aa,
};

#[test]
fn contrast_ratios_and_palettes_stay_bounded_and_aa_compliant() {
    let black = SrgbColor::rgb(0, 0, 0);
    let white = SrgbColor::rgb(255, 255, 255);
    assert!((contrast_ratio(black, black) - 1.0).abs() < 1e-6);
    assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-6);
    assert_eq!(contrast_ratio_x100_pure(0, 0), 100);
    assert_eq!(contrast_ratio_x100_pure(0, 1_000), 2_100);
    assert_eq!(contrast_ratio_x100_pure(u32::MAX, u32::MAX), 100);
    assert!(matches!(
        validate_contrast_tier_pure(500, 500, ContrastTier::AaNormal),
        Err(A11yBoundsError::ContrastBelowThreshold { .. })
    ));

    assert!(verify_palette_wcag_aa(elysian_palette(PaletteTheme::Light)).is_ok());
    assert!(verify_palette_wcag_aa(elysian_palette(PaletteTheme::Dark)).is_ok());
}

#[test]
fn text_scale_touch_target_and_reduced_motion_clamp_cleanly() {
    assert_eq!(TextScale::new(f32::NAN), Err(TextScaleError::NonFinite));
    assert_eq!(
        TextScale::new(f32::INFINITY),
        Err(TextScaleError::NonFinite)
    );
    assert!(matches!(
        TextScale::new(0.5),
        Err(TextScaleError::OutOfRange { .. })
    ));
    assert!(matches!(
        TextScale::new(3.0),
        Err(TextScaleError::OutOfRange { .. })
    ));

    assert_eq!(clamp_font_scale_bps_pure(0), MIN_FONT_SCALE_BPS);
    assert_eq!(clamp_font_scale_bps_pure(u32::MAX), MAX_FONT_SCALE_BPS);
    assert_eq!(clamp_touch_target_dp_pure(0), MIN_TOUCH_TARGET_DP);
    assert_eq!(clamp_touch_target_dp_pure(u16::MAX), MAX_TOUCH_TARGET_DP);

    let reduced = MotionPolicy::for_preference(ReducedMotion::Reduce);
    assert!(!reduced.allows_non_essential_motion());
    assert!((reduced.modal_progress(0) - 1.0).abs() < 1e-6);
}
