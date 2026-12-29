#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-render-viewport-plan`:
//! dynamic resolution scaling bounds and even alignment on `0`/`u32::MAX`,
//! `u64::MAX` pass-budget allocation conservation, and deterministic viewport graphs.

use ef_render_viewport_plan::{
    MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS, MIN_RENDER_DIM_PX, MIN_RESOLUTION_SCALE_BPS,
    PlatformRenderTarget, RenderDowngradeTier, allocate_pass_budgets_pure,
    compute_scaled_viewport_pure, plan_all_platform_viewports_showcase, plan_viewport_render_graph,
    target_frame_budget_us_pure,
};

#[test]
fn scaled_viewport_and_pass_budgets_hold_at_zero_and_max_extremes() {
    let low = compute_scaled_viewport_pure(0, 0, 0);
    assert_eq!(low.applied_scale_bps, MIN_RESOLUTION_SCALE_BPS);
    assert_eq!(low.render_width_px, MIN_RENDER_DIM_PX);
    assert_eq!(low.render_height_px, MIN_RENDER_DIM_PX);

    let high = compute_scaled_viewport_pure(u32::MAX, u32::MAX, u16::MAX);
    assert_eq!(high.applied_scale_bps, MAX_RESOLUTION_SCALE_BPS);
    assert_eq!(high.render_width_px, MAX_RENDER_DIM_PX);
    assert_eq!(high.render_height_px, MAX_RENDER_DIM_PX);
    assert_eq!(high.render_width_px % 2, 0);
    assert_eq!(high.render_height_px % 2, 0);

    let budget = target_frame_budget_us_pure(PlatformRenderTarget::DesktopHardwareRt);
    let alloc =
        allocate_pass_budgets_pure(budget, u64::MAX, u64::MAX, u64::MAX, u64::MAX, u64::MAX);
    assert!(alloc.total_allocated_us <= budget);
    assert!(alloc.downgrade_applied);
    assert_eq!(alloc.resolved_tier, RenderDowngradeTier::ReducedEffects);

    let zero_budget = allocate_pass_budgets_pure(0, 100, 100, 100, 100, 100);
    assert_eq!(zero_budget.total_allocated_us, 0);

    let showcase_a = plan_all_platform_viewports_showcase();
    let showcase_b = plan_all_platform_viewports_showcase();
    assert_eq!(showcase_a, showcase_b);

    for target in PlatformRenderTarget::ALL {
        let plan = plan_viewport_render_graph(target, 1920, 1080, 2);
        assert!(plan.total_estimated_ms.is_finite() && plan.total_estimated_ms >= 0.0);
    }
}
