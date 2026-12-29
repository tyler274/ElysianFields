//! G143 QA tests for `ef-render-viewport-plan` dynamic resolution scaling,
//! pass-budget conservation, and multi-platform VRAM/DAG plan invariants.

#![forbid(unsafe_code)]

use ef_render_viewport_plan::{
    MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS, MIN_RENDER_DIM_PX, MIN_RESOLUTION_SCALE_BPS,
    PlatformRenderTarget, RenderDowngradeTier, align_even_clamped_px_pure,
    allocate_pass_budgets_pure, clamp_resolution_scale_bps_pure, compute_scaled_viewport_pure,
    plan_viewport_render_graph, target_frame_budget_us_pure, validate_pass_dag,
};

#[test]
fn dynamic_resolution_scaling_aligns_even_and_clamps_bounds() {
    assert_eq!(clamp_resolution_scale_bps_pure(0), MIN_RESOLUTION_SCALE_BPS);
    assert_eq!(
        clamp_resolution_scale_bps_pure(u16::MAX),
        MAX_RESOLUTION_SCALE_BPS
    );
    assert_eq!(align_even_clamped_px_pure(0), MIN_RENDER_DIM_PX);
    assert_eq!(align_even_clamped_px_pure(u32::MAX), MAX_RENDER_DIM_PX);
    assert_eq!(align_even_clamped_px_pure(1081), 1080);

    for (w, h, bps) in [
        (0, 0, 0),
        (1920, 1080, 7_500),
        (3840, 2160, 8_500),
        (u32::MAX, u32::MAX, u16::MAX),
    ] {
        let scaled = compute_scaled_viewport_pure(w, h, bps);
        assert_eq!(scaled.render_width_px % 2, 0);
        assert_eq!(scaled.render_height_px % 2, 0);
        assert!((MIN_RENDER_DIM_PX..=MAX_RENDER_DIM_PX).contains(&scaled.render_width_px));
        assert!((MIN_RENDER_DIM_PX..=MAX_RENDER_DIM_PX).contains(&scaled.render_height_px));
    }
}

#[test]
fn pass_budget_allocation_never_exceeds_envelope_and_selects_downgrade_tiers() {
    let full = allocate_pass_budgets_pure(16_667, 2_000, 3_000, 4_000, 2_000, 1_000);
    assert!(!full.downgrade_applied);
    assert_eq!(full.resolved_tier, RenderDowngradeTier::FullQuality);
    assert!(full.total_allocated_us <= full.frame_budget_us);

    let mild = allocate_pass_budgets_pure(16_667, 4_000, 4_000, 6_000, 3_000, 2_000);
    assert!(mild.downgrade_applied);
    assert_eq!(mild.resolved_tier, RenderDowngradeTier::ScaledResolution);
    assert!(mild.total_allocated_us <= mild.frame_budget_us);

    let severe = allocate_pass_budgets_pure(16_667, 10_000, 10_000, 10_000, 10_000, 10_000);
    assert!(severe.downgrade_applied);
    assert_eq!(severe.resolved_tier, RenderDowngradeTier::ReducedEffects);
    assert!(severe.total_allocated_us <= severe.frame_budget_us);

    let extreme =
        allocate_pass_budgets_pure(u64::MAX, u64::MAX, u64::MAX, u64::MAX, u64::MAX, u64::MAX);
    assert!(extreme.total_allocated_us <= extreme.frame_budget_us);
}

#[test]
fn viewport_plans_stay_finite_and_dag_valid_across_platforms() {
    for target in PlatformRenderTarget::ALL {
        assert!(target_frame_budget_us_pure(target) > 0);
        for (w, h, heroes) in [(0, 0, 0), (1280, 720, 2), (u32::MAX, u32::MAX, 4)] {
            let plan = plan_viewport_render_graph(target, w, h, heroes);
            assert!(plan.width >= 64 && plan.height >= 64);
            assert!(plan.total_estimated_ms.is_finite());
            assert!(plan.hosiery_mip_bias_ev.is_finite());
            assert!(validate_pass_dag(&plan.passes).is_ok());
            assert!(plan.total_vram_mb > 0);
        }
    }
}
