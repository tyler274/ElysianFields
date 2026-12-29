//! Pure-integer viewport safe-area clamping, HUD scale basis-point bounds
//! (`5_000..=20_000`), and fail-closed panel-inside-viewport containment checks.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::odds_overlay::{PixelRect, ViewportSize};

/// Minimum clamped HUD viewport width or height in pixels.
pub const MIN_HUD_VIEWPORT_DIM: u32 = 320;

/// Maximum clamped HUD viewport width or height in pixels (`8K`-class ceiling).
pub const MAX_HUD_VIEWPORT_DIM: u32 = 7_680;

/// Minimum allowed HUD scale factor in basis points (`0.50x`).
pub const MIN_HUD_SCALE_BPS: u32 = 5_000;

/// Default neutral HUD scale factor in basis points (`1.00x`).
pub const DEFAULT_HUD_SCALE_BPS: u32 = 10_000;

/// Maximum allowed HUD scale factor in basis points (`2.00x`).
pub const MAX_HUD_SCALE_BPS: u32 = 20_000;

/// Basis-point denominator (`1.00x = 10_000 bps`).
pub const BPS_SCALE: u32 = 10_000;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const HUD_LAYOUT_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Non-negative safe-area insets subtracted from each edge of a viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SafeAreaInsets {
    /// Left edge inset in pixels.
    pub left: u32,
    /// Top edge inset in pixels.
    pub top: u32,
    /// Right edge inset in pixels.
    pub right: u32,
    /// Bottom edge inset in pixels.
    pub bottom: u32,
}

/// Validation failures returned by HUD layout and containment bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudLayoutBoundsError {
    /// Panel width or height was zero.
    EmptyPanel,
    /// Computing `x + width` or `y + height` overflowed `u32`.
    PanelCoordinateOverflow,
    /// Panel extended beyond viewport width or height.
    PanelOutsideViewport {
        right: u32,
        bottom: u32,
        vp_w: u32,
        vp_h: u32,
    },
    /// HUD scale fell outside `MIN_HUD_SCALE_BPS..=MAX_HUD_SCALE_BPS`.
    HudScaleOutOfBounds { scale_bps: u32 },
}

const fn clamp_u32(value: u32, min: u32, max: u32) -> u32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Clamps both viewport dimensions into `MIN_HUD_VIEWPORT_DIM..=MAX_HUD_VIEWPORT_DIM`.
#[must_use]
pub const fn clamp_hud_viewport_pure(vp: ViewportSize) -> ViewportSize {
    ViewportSize::new(
        clamp_u32(vp.width, MIN_HUD_VIEWPORT_DIM, MAX_HUD_VIEWPORT_DIM),
        clamp_u32(vp.height, MIN_HUD_VIEWPORT_DIM, MAX_HUD_VIEWPORT_DIM),
    )
}

/// Computes the inner safe-area rectangle guaranteed to stay inside `vp` with
/// zero integer underflow or overflow.
#[must_use]
pub const fn compute_safe_area_rect_pure(vp: ViewportSize, insets: SafeAreaInsets) -> PixelRect {
    let x = if insets.left > vp.width {
        vp.width
    } else {
        insets.left
    };
    let y = if insets.top > vp.height {
        vp.height
    } else {
        insets.top
    };
    let after_left = vp.width - x;
    let after_top = vp.height - y;
    let width = after_left.saturating_sub(insets.right);
    let height = after_top.saturating_sub(insets.bottom);
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

/// Idempotently clamps a HUD scale factor into `MIN_HUD_SCALE_BPS..=MAX_HUD_SCALE_BPS`.
#[must_use]
pub const fn clamp_hud_scale_bps_pure(requested_bps: u32) -> u32 {
    clamp_u32(requested_bps, MIN_HUD_SCALE_BPS, MAX_HUD_SCALE_BPS)
}

/// Validates that `scale_bps` lies within `MIN_HUD_SCALE_BPS..=MAX_HUD_SCALE_BPS`.
pub const fn validate_hud_scale_bps_pure(scale_bps: u32) -> Result<u32, HudLayoutBoundsError> {
    if scale_bps < MIN_HUD_SCALE_BPS || scale_bps > MAX_HUD_SCALE_BPS {
        return Err(HudLayoutBoundsError::HudScaleOutOfBounds { scale_bps });
    }
    Ok(scale_bps)
}

/// Scales a pixel dimension by `clamp_hud_scale_bps_pure(scale_bps)` using
/// overflow-free `u64` integer math.
#[must_use]
pub const fn scale_dimension_bps_pure(px: u32, scale_bps: u32) -> u32 {
    let eff = clamp_hud_scale_bps_pure(scale_bps);
    let scaled = ((px as u64) * (eff as u64)) / (BPS_SCALE as u64);
    if scaled > (u32::MAX as u64) {
        u32::MAX
    } else {
        scaled as u32
    }
}

/// Strictly validates that `panel` is non-empty and fits completely within `vp`
/// without coordinate overflow (`x + width <= vp.width`, `y + height <= vp.height`).
pub const fn validate_panel_in_viewport_pure(
    panel: PixelRect,
    vp: ViewportSize,
) -> Result<PixelRect, HudLayoutBoundsError> {
    if panel.width == 0 || panel.height == 0 {
        return Err(HudLayoutBoundsError::EmptyPanel);
    }
    let Some(right) = panel.x.checked_add(panel.width) else {
        return Err(HudLayoutBoundsError::PanelCoordinateOverflow);
    };
    let Some(bottom) = panel.y.checked_add(panel.height) else {
        return Err(HudLayoutBoundsError::PanelCoordinateOverflow);
    };
    if right > vp.width || bottom > vp.height {
        return Err(HudLayoutBoundsError::PanelOutsideViewport {
            right,
            bottom,
            vp_w: vp.width,
            vp_h: vp.height,
        });
    }
    Ok(panel)
}

/// Clamps a panel rectangle so `x + width <= vp.width` and `y + height <= vp.height`
/// with zero integer overflow.
#[must_use]
pub const fn clamp_panel_in_viewport_pure(panel: PixelRect, vp: ViewportSize) -> PixelRect {
    let x = if panel.x > vp.width {
        vp.width
    } else {
        panel.x
    };
    let y = if panel.y > vp.height {
        vp.height
    } else {
        panel.y
    };
    let max_w = vp.width - x;
    let max_h = vp.height - y;
    let width = if panel.width > max_w {
        max_w
    } else {
        panel.width
    };
    let height = if panel.height > max_h {
        max_h
    } else {
        panel.height
    };
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_HUD_SCALE_BPS, MIN_HUD_SCALE_BPS, PixelRect, SafeAreaInsets, ViewportSize,
        clamp_hud_scale_bps_pure, clamp_panel_in_viewport_pure, compute_safe_area_rect_pure,
        validate_hud_scale_bps_pure, validate_panel_in_viewport_pure,
    };

    #[kani::proof]
    fn kani_hud_safe_area_and_scale_bps_bounds() {
        let vp_w: u32 = kani::any();
        let vp_h: u32 = kani::any();
        let left: u32 = kani::any();
        let top: u32 = kani::any();
        let right: u32 = kani::any();
        let bottom: u32 = kani::any();
        let scale_bps: u32 = kani::any();

        let vp = ViewportSize::new(vp_w, vp_h);
        let safe = compute_safe_area_rect_pure(
            vp,
            SafeAreaInsets {
                left,
                top,
                right,
                bottom,
            },
        );
        assert!(safe.x.checked_add(safe.width).is_some_and(|r| r <= vp_w));
        assert!(safe.y.checked_add(safe.height).is_some_and(|b| b <= vp_h));

        let eff_scale = clamp_hud_scale_bps_pure(scale_bps);
        assert!(eff_scale >= MIN_HUD_SCALE_BPS && eff_scale <= MAX_HUD_SCALE_BPS);
        assert_eq!(clamp_hud_scale_bps_pure(eff_scale), eff_scale);
        assert_eq!(
            validate_hud_scale_bps_pure(scale_bps).is_ok(),
            scale_bps >= MIN_HUD_SCALE_BPS && scale_bps <= MAX_HUD_SCALE_BPS
        );
    }

    #[kani::proof]
    fn kani_panel_containment_overflow_safe_exact() {
        let x: u32 = kani::any();
        let y: u32 = kani::any();
        let width: u32 = kani::any();
        let height: u32 = kani::any();
        let vp_w: u32 = kani::any();
        let vp_h: u32 = kani::any();

        let panel = PixelRect {
            x,
            y,
            width,
            height,
        };
        let vp = ViewportSize::new(vp_w, vp_h);

        let expected_ok = width > 0
            && height > 0
            && x.checked_add(width).is_some_and(|r| r <= vp_w)
            && y.checked_add(height).is_some_and(|b| b <= vp_h);
        assert_eq!(
            validate_panel_in_viewport_pure(panel, vp).is_ok(),
            expected_ok
        );

        let clamped = clamp_panel_in_viewport_pure(panel, vp);
        assert!(
            clamped
                .x
                .checked_add(clamped.width)
                .is_some_and(|r| r <= vp_w)
        );
        assert!(
            clamped
                .y
                .checked_add(clamped.height)
                .is_some_and(|b| b <= vp_h)
        );
    }
}
