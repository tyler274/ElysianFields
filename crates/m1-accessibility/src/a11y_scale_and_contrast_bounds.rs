//! Pure-integer font-scale basis-point clamping (`7_500..=25_000`), integer
//! WCAG luminance contrast-ratio threshold validation (AA/AAA, zero floats),
//! and touch-target minimum size clamping (`>= 44` dp) for `m1-accessibility`.

/// Minimum allowed font scale in basis points (`75%`).
pub const MIN_FONT_SCALE_BPS: u32 = 7_500;

/// Default font scale in basis points (`100%`).
pub const DEFAULT_FONT_SCALE_BPS: u32 = 10_000;

/// Maximum allowed font scale in basis points (`250%`).
pub const MAX_FONT_SCALE_BPS: u32 = 25_000;

/// Minimum accessible touch-target size in density-independent pixels.
pub const MIN_TOUCH_TARGET_DP: u16 = 44;

/// Maximum clamped touch-target size in density-independent pixels.
pub const MAX_TOUCH_TARGET_DP: u16 = 256;

/// Normalized milli-luminance upper bound (`1.000`).
pub const MAX_LUMINANCE_MILLI: u32 = 1_000;

/// WCAG 2.1 AA large-text minimum contrast ratio scaled by 100 (`3.00:1`).
pub const WCAG_AA_LARGE_CONTRAST_X100: u32 = 300;

/// WCAG 2.1 AA normal-text minimum contrast ratio scaled by 100 (`4.50:1`).
pub const WCAG_AA_NORMAL_CONTRAST_X100: u32 = 450;

/// WCAG 2.1 AAA large-text minimum contrast ratio scaled by 100 (`4.50:1`).
pub const WCAG_AAA_LARGE_CONTRAST_X100: u32 = 450;

/// WCAG 2.1 AAA normal-text minimum contrast ratio scaled by 100 (`7.00:1`).
pub const WCAG_AAA_NORMAL_CONTRAST_X100: u32 = 700;

/// Number of unconditional Kani proof harnesses in this module.
pub const A11Y_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// WCAG 2.1 contrast conformance tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContrastTier {
    /// AA large text (`>= 3.00:1`).
    AaLarge,
    /// AA normal text (`>= 4.50:1`).
    AaNormal,
    /// AAA large text (`>= 4.50:1`).
    AaaLarge,
    /// AAA normal text (`>= 7.00:1`).
    AaaNormal,
}

impl ContrastTier {
    /// Returns the required minimum contrast ratio scaled by 100.
    #[must_use]
    pub const fn threshold_x100(self) -> u32 {
        match self {
            Self::AaLarge => WCAG_AA_LARGE_CONTRAST_X100,
            Self::AaNormal => WCAG_AA_NORMAL_CONTRAST_X100,
            Self::AaaLarge => WCAG_AAA_LARGE_CONTRAST_X100,
            Self::AaaNormal => WCAG_AAA_NORMAL_CONTRAST_X100,
        }
    }
}

/// Validation errors returned by bounded accessibility checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yBoundsError {
    /// Font scale fell outside `7_500..=25_000` bps.
    FontScaleOutOfRange {
        /// Rejected basis-point scale.
        scale_bps: u32,
    },
    /// Touch-target dimension fell below `MIN_TOUCH_TARGET_DP` (`44` dp).
    TouchTargetBelowMinimum {
        /// Rejected size in dp.
        size_dp: u16,
    },
    /// Computed contrast ratio failed the requested WCAG tier threshold.
    ContrastBelowThreshold {
        /// Computed integer contrast ratio scaled by 100.
        ratio_x100: u32,
        /// Required tier threshold scaled by 100.
        required_x100: u32,
    },
}

/// Clamps font scale basis points into
/// `[MIN_FONT_SCALE_BPS, MAX_FONT_SCALE_BPS]` (`7_500..=25_000`).
#[must_use]
pub const fn clamp_font_scale_bps_pure(raw_bps: u32) -> u32 {
    if raw_bps < MIN_FONT_SCALE_BPS {
        MIN_FONT_SCALE_BPS
    } else if raw_bps > MAX_FONT_SCALE_BPS {
        MAX_FONT_SCALE_BPS
    } else {
        raw_bps
    }
}

/// Validates that font scale lies strictly within `7_500..=25_000` bps.
///
/// # Errors
///
/// Returns [`A11yBoundsError::FontScaleOutOfRange`] if outside bounds.
pub const fn validate_font_scale_bps_pure(scale_bps: u32) -> Result<u32, A11yBoundsError> {
    if scale_bps < MIN_FONT_SCALE_BPS || scale_bps > MAX_FONT_SCALE_BPS {
        return Err(A11yBoundsError::FontScaleOutOfRange { scale_bps });
    }
    Ok(scale_bps)
}

/// Clamps touch-target size into
/// `[MIN_TOUCH_TARGET_DP, MAX_TOUCH_TARGET_DP]` (`44..=256` dp).
#[must_use]
pub const fn clamp_touch_target_dp_pure(raw_dp: u16) -> u16 {
    if raw_dp < MIN_TOUCH_TARGET_DP {
        MIN_TOUCH_TARGET_DP
    } else if raw_dp > MAX_TOUCH_TARGET_DP {
        MAX_TOUCH_TARGET_DP
    } else {
        raw_dp
    }
}

/// Validates that a touch target meets the `44` dp accessible floor.
///
/// # Errors
///
/// Returns [`A11yBoundsError::TouchTargetBelowMinimum`] when `size_dp < 44`.
pub const fn validate_touch_target_dp_pure(size_dp: u16) -> Result<u16, A11yBoundsError> {
    if size_dp < MIN_TOUCH_TARGET_DP {
        return Err(A11yBoundsError::TouchTargetBelowMinimum { size_dp });
    }
    Ok(size_dp)
}

/// Computes symmetric pure-integer WCAG contrast ratio scaled by 100 from two
/// milli-luminance values clamped to `0..=1_000`.
///
/// Uses `floor(((max(la, lb) + 50) * 100) / (min(la, lb) + 50))`, bounded
/// strictly inside `[100, 2_100]` (`1.00:1` .. `21.00:1`).
#[must_use]
pub const fn contrast_ratio_x100_pure(lum_a_milli: u32, lum_b_milli: u32) -> u32 {
    let la = if lum_a_milli > MAX_LUMINANCE_MILLI {
        MAX_LUMINANCE_MILLI
    } else {
        lum_a_milli
    };
    let lb = if lum_b_milli > MAX_LUMINANCE_MILLI {
        MAX_LUMINANCE_MILLI
    } else {
        lum_b_milli
    };
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    ((hi + 50) * 100) / (lo + 50)
}

/// Validates a pair of milli-luminance values against a WCAG AA/AAA tier.
///
/// # Errors
///
/// Returns [`A11yBoundsError::ContrastBelowThreshold`] when the ratio falls
/// below `tier.threshold_x100()`.
pub const fn validate_contrast_tier_pure(
    lum_a_milli: u32,
    lum_b_milli: u32,
    tier: ContrastTier,
) -> Result<u32, A11yBoundsError> {
    let ratio_x100 = contrast_ratio_x100_pure(lum_a_milli, lum_b_milli);
    let required_x100 = tier.threshold_x100();
    if ratio_x100 >= required_x100 {
        Ok(ratio_x100)
    } else {
        Err(A11yBoundsError::ContrastBelowThreshold {
            ratio_x100,
            required_x100,
        })
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_font_scale_and_touch_target_bounds() {
        let raw_bps: u32 = kani::any();
        let clamped_bps = clamp_font_scale_bps_pure(raw_bps);
        assert!(clamped_bps >= MIN_FONT_SCALE_BPS);
        assert!(clamped_bps <= MAX_FONT_SCALE_BPS);
        assert_eq!(clamp_font_scale_bps_pure(clamped_bps), clamped_bps);

        match validate_font_scale_bps_pure(raw_bps) {
            Ok(out) => {
                assert!(out >= MIN_FONT_SCALE_BPS && out <= MAX_FONT_SCALE_BPS);
                assert_eq!(out, raw_bps);
            }
            Err(A11yBoundsError::FontScaleOutOfRange { scale_bps }) => {
                assert_eq!(scale_bps, raw_bps);
                assert!(raw_bps < MIN_FONT_SCALE_BPS || raw_bps > MAX_FONT_SCALE_BPS);
            }
            Err(_) => unreachable!(),
        }

        let raw_dp: u16 = kani::any();
        let clamped_dp = clamp_touch_target_dp_pure(raw_dp);
        assert!(clamped_dp >= MIN_TOUCH_TARGET_DP);
        assert!(clamped_dp <= MAX_TOUCH_TARGET_DP);
        assert_eq!(clamp_touch_target_dp_pure(clamped_dp), clamped_dp);
    }

    #[kani::proof]
    fn kani_integer_contrast_ratio_symmetric_and_threshold_exact() {
        let a: u32 = kani::any();
        let b: u32 = kani::any();
        let tag: u8 = kani::any();

        let ab = contrast_ratio_x100_pure(a, b);
        let ba = contrast_ratio_x100_pure(b, a);
        assert_eq!(ab, ba);
        assert!(ab >= 100);
        assert!(ab <= 2_100);

        let tier = match tag % 4 {
            0 => ContrastTier::AaLarge,
            1 => ContrastTier::AaNormal,
            2 => ContrastTier::AaaLarge,
            _ => ContrastTier::AaaNormal,
        };
        let req = tier.threshold_x100();
        match validate_contrast_tier_pure(a, b, tier) {
            Ok(ratio) => {
                assert_eq!(ratio, ab);
                assert!(ratio >= req);
            }
            Err(A11yBoundsError::ContrastBelowThreshold {
                ratio_x100,
                required_x100,
            }) => {
                assert_eq!(ratio_x100, ab);
                assert_eq!(required_x100, req);
                assert!(ab < req);
            }
            Err(_) => unreachable!(),
        }
    }
}
