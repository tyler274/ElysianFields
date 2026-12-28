//! Pure-integer safe-area viewport inset clamping, accessible thumb-target floor
//! enforcement, and monotonic thermal/battery FPS cap downgrade tiers.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum accessible touch thumb-target size in logical pixels.
pub const MIN_THUMB_TARGET_PX: u32 = 44;
/// Maximum touch thumb-target size clamp in logical pixels.
pub const MAX_THUMB_TARGET_PX: u32 = 256;
/// Maximum valid battery percentage.
pub const MAX_BATTERY_PCT: u8 = 100;
/// Full frame-rate ceiling when thermals are nominal and battery is healthy.
pub const FULL_BATTERY_FPS_CAP: u16 = 120;
/// Balanced frame-rate ceiling.
pub const BALANCED_FPS_CAP: u16 = 60;
/// Power-saver frame-rate ceiling.
pub const SAVER_FPS_CAP: u16 = 30;
/// Critical thermal/battery fallback frame-rate ceiling.
pub const CRITICAL_FPS_CAP: u16 = 15;
/// Number of unconditional Kani proof harnesses in this module.
pub const MOBILE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Device thermal state ordered from coolest (`Nominal`) to hottest (`Critical`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileThermalTier {
    /// Normal operating temperature.
    Nominal,
    /// Mildly elevated temperature.
    Fair,
    /// Heavy thermal pressure requiring throttling.
    Serious,
    /// Critical thermal limit; lowest FPS cap enforced.
    Critical,
}

impl MobileThermalTier {
    /// Numeric severity rank (`0..=3`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Nominal => 0,
            Self::Fair => 1,
            Self::Serious => 2,
            Self::Critical => 3,
        }
    }
}

/// Safe-area inset margins in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SafeAreaInsetsPx {
    /// Top inset (notch / status bar).
    pub top: u32,
    /// Right inset (landscape cutout).
    pub right: u32,
    /// Bottom inset (home indicator).
    pub bottom: u32,
    /// Left inset (landscape cutout).
    pub left: u32,
}

/// Pixel-conserving inner usable viewport after applying clamped safe-area insets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InnerViewportPx {
    /// Usable inner width in logical pixels.
    pub width: u32,
    /// Usable inner height in logical pixels.
    pub height: u32,
    /// Horizontal inset pixels actually subtracted (`left + right` clamped to `outer_width`).
    pub inset_horizontal_used: u32,
    /// Vertical inset pixels actually subtracted (`top + bottom` clamped to `outer_height`).
    pub inset_vertical_used: u32,
}

/// Errors emitted by fail-closed mobile viewport and power-tier validators.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MobileBoundsError {
    /// Battery percentage exceeded `MAX_BATTERY_PCT`.
    #[error("invalid battery percentage {battery_pct}; expected 0..={MAX_BATTERY_PCT}")]
    InvalidBatteryPercent {
        /// Provided battery percentage.
        battery_pct: u8,
    },
    /// Outer viewport had zero width or zero height.
    #[error("viewport dimensions must be non-zero, got {width}x{height}")]
    ZeroViewportDimension {
        /// Outer viewport width.
        width: u32,
        /// Outer viewport height.
        height: u32,
    },
    /// Touch target fell below `MIN_THUMB_TARGET_PX`.
    #[error("thumb target {requested_px}px is below minimum accessible floor {min_px}px")]
    ThumbTargetTooSmall {
        /// Requested target size in logical pixels.
        requested_px: u32,
        /// Accessible minimum floor.
        min_px: u32,
    },
}

/// Computes a non-negative, pixel-conserving inner viewport after clamping safe-area insets.
///
/// Guarantees:
/// - `result.width + result.inset_horizontal_used == width`
/// - `result.height + result.inset_vertical_used == height`
#[must_use]
pub const fn compute_inner_viewport_pure(
    width: u32,
    height: u32,
    insets: SafeAreaInsetsPx,
) -> InnerViewportPx {
    let h_req = insets.left.saturating_add(insets.right);
    let h_used = if h_req < width { h_req } else { width };
    let v_req = insets.top.saturating_add(insets.bottom);
    let v_used = if v_req < height { v_req } else { height };
    InnerViewportPx {
        width: width - h_used,
        height: height - v_used,
        inset_horizontal_used: h_used,
        inset_vertical_used: v_used,
    }
}

/// Checked outer viewport helper rejecting zero width or zero height fail-closed.
///
/// # Errors
/// Returns [`MobileBoundsError::ZeroViewportDimension`] when `width == 0 || height == 0`.
pub const fn compute_inner_viewport_checked(
    width: u32,
    height: u32,
    insets: SafeAreaInsetsPx,
) -> Result<InnerViewportPx, MobileBoundsError> {
    if width == 0 || height == 0 {
        return Err(MobileBoundsError::ZeroViewportDimension { width, height });
    }
    Ok(compute_inner_viewport_pure(width, height, insets))
}

/// Clamps a touch thumb-target size into `MIN_THUMB_TARGET_PX..=MAX_THUMB_TARGET_PX`.
#[must_use]
pub const fn clamp_thumb_target_px_pure(raw_px: u32) -> u32 {
    if raw_px < MIN_THUMB_TARGET_PX {
        MIN_THUMB_TARGET_PX
    } else if raw_px > MAX_THUMB_TARGET_PX {
        MAX_THUMB_TARGET_PX
    } else {
        raw_px
    }
}

/// Validates a touch thumb-target size against the minimum floor fail-closed.
///
/// # Errors
/// Returns [`MobileBoundsError::ThumbTargetTooSmall`] when `requested_px < MIN_THUMB_TARGET_PX`.
pub const fn validate_thumb_target_px(requested_px: u32) -> Result<u32, MobileBoundsError> {
    if requested_px < MIN_THUMB_TARGET_PX {
        return Err(MobileBoundsError::ThumbTargetTooSmall {
            requested_px,
            min_px: MIN_THUMB_TARGET_PX,
        });
    }
    Ok(clamp_thumb_target_px_pure(requested_px))
}

/// Clamps raw battery percentage into `0..=MAX_BATTERY_PCT`.
#[must_use]
pub const fn clamp_battery_pct_pure(raw_pct: u8) -> u8 {
    if raw_pct > MAX_BATTERY_PCT {
        MAX_BATTERY_PCT
    } else {
        raw_pct
    }
}

/// Validates battery percentage is within `0..=MAX_BATTERY_PCT` fail-closed.
///
/// # Errors
/// Returns [`MobileBoundsError::InvalidBatteryPercent`] when `battery_pct > 100`.
pub const fn validate_battery_pct(battery_pct: u8) -> Result<u8, MobileBoundsError> {
    if battery_pct > MAX_BATTERY_PCT {
        return Err(MobileBoundsError::InvalidBatteryPercent { battery_pct });
    }
    Ok(battery_pct)
}

/// Returns the FPS cap imposed by `thermal` alone.
#[must_use]
pub const fn thermal_fps_cap_pure(thermal: MobileThermalTier) -> u16 {
    match thermal {
        MobileThermalTier::Nominal => FULL_BATTERY_FPS_CAP,
        MobileThermalTier::Fair => BALANCED_FPS_CAP,
        MobileThermalTier::Serious => SAVER_FPS_CAP,
        MobileThermalTier::Critical => CRITICAL_FPS_CAP,
    }
}

/// Returns the FPS cap imposed by clamped `battery_pct` alone.
#[must_use]
pub const fn battery_fps_cap_pure(battery_pct: u8) -> u16 {
    let pct = clamp_battery_pct_pure(battery_pct);
    if pct >= 50 {
        FULL_BATTERY_FPS_CAP
    } else if pct >= 25 {
        BALANCED_FPS_CAP
    } else if pct >= 10 {
        SAVER_FPS_CAP
    } else {
        CRITICAL_FPS_CAP
    }
}

/// Computes the effective mobile FPS ceiling as the strict minimum of thermal
/// and battery downgrade caps.
#[must_use]
pub const fn effective_mobile_fps_cap_pure(thermal: MobileThermalTier, battery_pct: u8) -> u16 {
    let t_cap = thermal_fps_cap_pure(thermal);
    let b_cap = battery_fps_cap_pure(battery_pct);
    if t_cap < b_cap { t_cap } else { b_cap }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn tier_from_tag(tag: u8) -> MobileThermalTier {
        match tag % 4 {
            0 => MobileThermalTier::Nominal,
            1 => MobileThermalTier::Fair,
            2 => MobileThermalTier::Serious,
            _ => MobileThermalTier::Critical,
        }
    }

    #[kani::proof]
    fn kani_safe_area_viewport_and_thumb_floor_bounds() {
        let width: u32 = kani::any();
        let height: u32 = kani::any();
        let insets = SafeAreaInsetsPx {
            top: kani::any(),
            right: kani::any(),
            bottom: kani::any(),
            left: kani::any(),
        };
        let inner = compute_inner_viewport_pure(width, height, insets);
        assert!(inner.width <= width);
        assert!(inner.height <= height);
        assert!(inner.width + inner.inset_horizontal_used == width);
        assert!(inner.height + inner.inset_vertical_used == height);

        let raw_thumb: u32 = kani::any();
        let thumb = clamp_thumb_target_px_pure(raw_thumb);
        assert!((MIN_THUMB_TARGET_PX..=MAX_THUMB_TARGET_PX).contains(&thumb));
    }

    #[kani::proof]
    fn kani_thermal_battery_fps_cap_monotonic_downgrade() {
        let t1 = tier_from_tag(kani::any());
        let t2 = tier_from_tag(kani::any());
        let b1: u8 = kani::any();
        let b2: u8 = kani::any();

        let cap1 = effective_mobile_fps_cap_pure(t1, b1);
        let cap2 = effective_mobile_fps_cap_pure(t2, b2);
        assert!((CRITICAL_FPS_CAP..=FULL_BATTERY_FPS_CAP).contains(&cap1));
        assert!((CRITICAL_FPS_CAP..=FULL_BATTERY_FPS_CAP).contains(&cap2));

        if t1.rank() <= t2.rank() && clamp_battery_pct_pure(b1) >= clamp_battery_pct_pure(b2) {
            assert!(cap2 <= cap1);
        }
    }
}
