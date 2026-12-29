#![forbid(unsafe_code)]

use ef_render_viewport_plan::{
    HosieryWeaveKind, MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS, MIN_RENDER_DIM_PX,
    MIN_RESOLUTION_SCALE_BPS, PlatformRenderTarget, RenderDowngradeTier, ViewportPlanError,
    adapt_hosiery_spec_for_target, allocate_pass_budgets_pure, compute_scaled_viewport_pure,
    plan_viewport_render_graph, validate_hosiery_spec, validate_pass_dag,
};

#[test]
fn scaled_viewport_and_pass_budget_bounds_hold_for_extremes() {
    let min_vp = compute_scaled_viewport_pure(0, 0, 0);
    assert_eq!(min_vp.applied_scale_bps, MIN_RESOLUTION_SCALE_BPS);
    assert_eq!(min_vp.render_width_px, MIN_RENDER_DIM_PX);
    assert_eq!(min_vp.render_height_px, MIN_RENDER_DIM_PX);
    assert_eq!(min_vp.render_width_px % 2, 0);
    assert_eq!(min_vp.render_height_px % 2, 0);

    let max_vp = compute_scaled_viewport_pure(u32::MAX, u32::MAX, u16::MAX);
    assert_eq!(max_vp.applied_scale_bps, MAX_RESOLUTION_SCALE_BPS);
    assert_eq!(max_vp.render_width_px, MAX_RENDER_DIM_PX);
    assert_eq!(max_vp.render_height_px, MAX_RENDER_DIM_PX);

    let mild = allocate_pass_budgets_pure(10_000, 3_000, 3_000, 3_000, 2_000, 1_000);
    assert!(mild.downgrade_applied);
    assert!(mild.total_allocated_us <= 10_000);
    assert_eq!(mild.resolved_tier, RenderDowngradeTier::ScaledResolution);

    let severe = allocate_pass_budgets_pure(10_000, 8_000, 8_000, 8_000, 4_000, 2_000);
    assert!(severe.downgrade_applied);
    assert!(severe.total_allocated_us <= 10_000);
    assert_eq!(severe.resolved_tier, RenderDowngradeTier::ReducedEffects);
}

#[test]
fn hosiery_spec_rejects_nan_and_viewport_dag_validates_all_targets() {
    let mut bad = HosieryWeaveKind::DiamondFishnet.default_spec();
    bad.max_screen_coverage_px = f32::INFINITY;
    assert!(matches!(
        validate_hosiery_spec(&bad, PlatformRenderTarget::DesktopHardwareRt),
        Err(ViewportPlanError::InvalidHosierySpec(_))
    ));

    let fallback = adapt_hosiery_spec_for_target(&bad, PlatformRenderTarget::BrowserWebGpuPbr, 2);
    assert!(fallback.effective_spec.max_screen_coverage_px.is_finite());
    assert!(
        validate_hosiery_spec(
            &fallback.effective_spec,
            PlatformRenderTarget::BrowserWebGpuPbr
        )
        .is_ok()
    );

    for target in PlatformRenderTarget::ALL {
        let plan = plan_viewport_render_graph(target, 1280, 720, 1);
        assert!(validate_pass_dag(&plan.passes).is_ok());
        assert!(plan.total_estimated_ms.is_finite());
    }
}
