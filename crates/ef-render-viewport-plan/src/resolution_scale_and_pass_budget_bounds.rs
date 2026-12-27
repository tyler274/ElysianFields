//! Pure-integer dynamic resolution scaling (bps clamping, min/max pixel caps,
//! even-dimension alignment for upscalers) and frame-graph pass budget
//! allocation with fail-closed downgrade tiers.
//!
//! Reuses [`PlatformRenderTarget`]. Zero Bevy, zero floats, zero unordered maps,
//! zero wall-clock calls, zero RNG, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::frame_graph::PlatformRenderTarget;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const VIEWPORT_BUDGET_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed dynamic resolution scale in basis points (`50%`).
pub const MIN_RESOLUTION_SCALE_BPS: u16 = 5_000;

/// Maximum allowed dynamic resolution scale in basis points (`100%`).
pub const MAX_RESOLUTION_SCALE_BPS: u16 = 10_000;

/// Minimum even render dimension in pixels (`320 px`).
pub const MIN_RENDER_DIM_PX: u32 = 320;

/// Maximum even render dimension in pixels (`7_680 px`, 8K ceiling).
pub const MAX_RENDER_DIM_PX: u32 = 7_680;

/// Basis-point denominator (`10_000 = 100.00%`).
const BPS_DENOM: u128 = 10_000;

/// Fail-closed quality tier selected after frame-budget enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderDowngradeTier {
    /// Requested pass budgets fit within `frame_budget_us` without scaling.
    FullQuality,
    /// Mild overshoot (`<= 25%` deficit); proportional scaling applied.
    ScaledResolution,
    /// Severe overshoot (`> 25%` deficit); aggressive pass downgrade applied.
    ReducedEffects,
}

/// Even-aligned render viewport dimensions produced by dynamic resolution scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaledViewportDimensions {
    /// Even-aligned scaled render width in pixels (`320..=7_680`).
    pub render_width_px: u32,
    /// Even-aligned scaled render height in pixels (`320..=7_680`).
    pub render_height_px: u32,
    /// Clamped resolution scale factor in basis points (`5_000..=10_000`).
    pub applied_scale_bps: u16,
}

/// Allocated per-pass frame-time budgets guaranteed to sum `<= frame_budget_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassBudgetAllocation {
    /// Shadow map / RT shadow pass budget (us).
    pub shadow_us: u64,
    /// G-buffer / visibility geometry pass budget (us).
    pub gbuffer_us: u64,
    /// Lighting and ray-tracing / Solari pass budget (us).
    pub lighting_rt_us: u64,
    /// Post-processing / upscaler / anti-moire pass budget (us).
    pub post_fx_us: u64,
    /// HUD and UI overlay pass budget (us).
    pub ui_us: u64,
    /// Exact sum of the five allocated pass budgets (us).
    pub total_allocated_us: u64,
    /// Target frame-time envelope ceiling (us).
    pub frame_budget_us: u64,
    /// Whether proportional downscaling was required to fit the envelope.
    pub downgrade_applied: bool,
    /// Resulting quality tier.
    pub resolved_tier: RenderDowngradeTier,
}

/// Clamps a raw dynamic resolution scale into `5_000..=10_000` bps.
#[must_use]
pub const fn clamp_resolution_scale_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps < MIN_RESOLUTION_SCALE_BPS {
        MIN_RESOLUTION_SCALE_BPS
    } else if raw_bps > MAX_RESOLUTION_SCALE_BPS {
        MAX_RESOLUTION_SCALE_BPS
    } else {
        raw_bps
    }
}

/// Rounds a pixel dimension down to even and clamps into `[MIN_RENDER_DIM_PX, MAX_RENDER_DIM_PX]`.
#[must_use]
pub const fn align_even_clamped_px_pure(raw_px: u32) -> u32 {
    let clamped = if raw_px < MIN_RENDER_DIM_PX {
        MIN_RENDER_DIM_PX
    } else if raw_px > MAX_RENDER_DIM_PX {
        MAX_RENDER_DIM_PX
    } else {
        raw_px
    };
    clamped & !1_u32
}

/// Scales `(base_width, base_height)` by a clamped bps factor and aligns both
/// axes to even pixel dimensions within `320..=7_680`.
#[must_use]
pub const fn compute_scaled_viewport_pure(
    base_width: u32,
    base_height: u32,
    requested_scale_bps: u16,
) -> ScaledViewportDimensions {
    let applied_scale_bps = clamp_resolution_scale_bps_pure(requested_scale_bps);
    let scaled_w_u128 = ((base_width as u128) * (applied_scale_bps as u128)) / BPS_DENOM;
    let scaled_h_u128 = ((base_height as u128) * (applied_scale_bps as u128)) / BPS_DENOM;
    let scaled_w = if scaled_w_u128 > (u32::MAX as u128) {
        u32::MAX
    } else {
        scaled_w_u128 as u32
    };
    let scaled_h = if scaled_h_u128 > (u32::MAX as u128) {
        u32::MAX
    } else {
        scaled_h_u128 as u32
    };
    ScaledViewportDimensions {
        render_width_px: align_even_clamped_px_pure(scaled_w),
        render_height_px: align_even_clamped_px_pure(scaled_h),
        applied_scale_bps,
    }
}

/// Returns the integer microsecond frame budget for a [`PlatformRenderTarget`].
#[must_use]
pub const fn target_frame_budget_us_pure(target: PlatformRenderTarget) -> u64 {
    match target {
        PlatformRenderTarget::DesktopHardwareRt | PlatformRenderTarget::MobileHybridRt => 16_667,
        PlatformRenderTarget::BrowserWebGpuPbr => 33_333,
    }
}

/// Scales a single pass budget proportionally using overflow-safe `u128` floor division.
const fn scale_pass_floor_u64(pass_us: u64, frame_budget_us: u64, total_req: u128) -> u64 {
    if total_req == 0 || frame_budget_us == 0 {
        return 0;
    }
    ((pass_us as u128) * (frame_budget_us as u128) / total_req) as u64
}

/// Allocates five frame-graph pass budgets guaranteed to satisfy
/// `total_allocated_us <= frame_budget_us`, selecting a fail-closed downgrade
/// tier whenever requested work exceeds the envelope.
#[must_use]
pub const fn allocate_pass_budgets_pure(
    frame_budget_us: u64,
    shadow_us: u64,
    gbuffer_us: u64,
    lighting_rt_us: u64,
    post_fx_us: u64,
    ui_us: u64,
) -> PassBudgetAllocation {
    let req_sum = (shadow_us as u128)
        + (gbuffer_us as u128)
        + (lighting_rt_us as u128)
        + (post_fx_us as u128)
        + (ui_us as u128);
    let budget_u128 = frame_budget_us as u128;

    if req_sum <= budget_u128 {
        return PassBudgetAllocation {
            shadow_us,
            gbuffer_us,
            lighting_rt_us,
            post_fx_us,
            ui_us,
            total_allocated_us: req_sum as u64,
            frame_budget_us,
            downgrade_applied: false,
            resolved_tier: RenderDowngradeTier::FullQuality,
        };
    }

    let s_shadow = scale_pass_floor_u64(shadow_us, frame_budget_us, req_sum);
    let s_gbuffer = scale_pass_floor_u64(gbuffer_us, frame_budget_us, req_sum);
    let s_lighting = scale_pass_floor_u64(lighting_rt_us, frame_budget_us, req_sum);
    let s_post = scale_pass_floor_u64(post_fx_us, frame_budget_us, req_sum);
    let s_ui = scale_pass_floor_u64(ui_us, frame_budget_us, req_sum);
    let total_allocated_us = s_shadow + s_gbuffer + s_lighting + s_post + s_ui;

    let resolved_tier = if budget_u128.saturating_mul(100) >= req_sum.saturating_mul(75) {
        RenderDowngradeTier::ScaledResolution
    } else {
        RenderDowngradeTier::ReducedEffects
    };

    PassBudgetAllocation {
        shadow_us: s_shadow,
        gbuffer_us: s_gbuffer,
        lighting_rt_us: s_lighting,
        post_fx_us: s_post,
        ui_us: s_ui,
        total_allocated_us,
        frame_budget_us,
        downgrade_applied: true,
        resolved_tier,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_scaled_viewport_even_and_bounded() {
        let base_w = kani::any::<u32>();
        let base_h = kani::any::<u32>();
        let raw_bps = kani::any::<u16>();

        let scaled = compute_scaled_viewport_pure(base_w, base_h, raw_bps);
        assert!(scaled.applied_scale_bps >= MIN_RESOLUTION_SCALE_BPS);
        assert!(scaled.applied_scale_bps <= MAX_RESOLUTION_SCALE_BPS);
        assert_eq!(scaled.render_width_px % 2, 0);
        assert_eq!(scaled.render_height_px % 2, 0);
        assert!(scaled.render_width_px >= MIN_RENDER_DIM_PX);
        assert!(scaled.render_width_px <= MAX_RENDER_DIM_PX);
        assert!(scaled.render_height_px >= MIN_RENDER_DIM_PX);
        assert!(scaled.render_height_px <= MAX_RENDER_DIM_PX);
    }

    #[kani::proof]
    fn prove_pass_budget_allocation_never_exceeds_frame_budget() {
        let budget_us = kani::any::<u64>();
        let shadow = kani::any::<u64>();
        let gbuffer = kani::any::<u64>();
        let lighting = kani::any::<u64>();
        let post = kani::any::<u64>();
        let ui = kani::any::<u64>();

        let alloc = allocate_pass_budgets_pure(budget_us, shadow, gbuffer, lighting, post, ui);
        let req_sum = (shadow as u128)
            + (gbuffer as u128)
            + (lighting as u128)
            + (post as u128)
            + (ui as u128);
        let expected_total = alloc.shadow_us
            + alloc.gbuffer_us
            + alloc.lighting_rt_us
            + alloc.post_fx_us
            + alloc.ui_us;
        assert_eq!(alloc.total_allocated_us, expected_total);
        assert!(alloc.total_allocated_us <= budget_us);
        assert_eq!(alloc.downgrade_applied, req_sum > (budget_us as u128));
        if !alloc.downgrade_applied {
            assert_eq!(alloc.resolved_tier, RenderDowngradeTier::FullQuality);
        }
    }
}
