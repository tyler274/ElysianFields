use ef_render_viewport_plan::frame_graph::PlatformRenderTarget;
use ef_render_viewport_plan::resolution_scale_and_pass_budget_bounds::{
    MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS, MIN_RENDER_DIM_PX, MIN_RESOLUTION_SCALE_BPS,
    RenderDowngradeTier, VIEWPORT_BUDGET_KANI_HARNESS_COUNT, allocate_pass_budgets_pure,
    compute_scaled_viewport_pure, target_frame_budget_us_pure,
};

#[test]
fn scaled_viewport_enforces_even_alignment_and_bounds() {
    assert_eq!(VIEWPORT_BUDGET_KANI_HARNESS_COUNT, 2);

    let full = compute_scaled_viewport_pure(1_920, 1_080, 10_000);
    assert_eq!(full.render_width_px, 1_920);
    assert_eq!(full.render_height_px, 1_080);
    assert_eq!(full.applied_scale_bps, MAX_RESOLUTION_SCALE_BPS);

    let odd_scaled = compute_scaled_viewport_pure(1_318, 768, 7_500);
    assert_eq!(odd_scaled.render_width_px % 2, 0);
    assert_eq!(odd_scaled.render_height_px % 2, 0);
    assert_eq!(odd_scaled.applied_scale_bps, 7_500);

    let tiny = compute_scaled_viewport_pure(100, 100, 1_000);
    assert_eq!(tiny.applied_scale_bps, MIN_RESOLUTION_SCALE_BPS);
    assert_eq!(tiny.render_width_px, MIN_RENDER_DIM_PX);
    assert_eq!(tiny.render_height_px, MIN_RENDER_DIM_PX);

    let huge = compute_scaled_viewport_pure(u32::MAX, u32::MAX, u16::MAX);
    assert_eq!(huge.applied_scale_bps, MAX_RESOLUTION_SCALE_BPS);
    assert_eq!(huge.render_width_px, MAX_RENDER_DIM_PX);
    assert_eq!(huge.render_height_px, MAX_RENDER_DIM_PX);
}

#[test]
fn pass_budget_allocation_never_exceeds_frame_budget_and_downgrades() {
    let desktop_budget = target_frame_budget_us_pure(PlatformRenderTarget::DesktopHardwareRt);
    let webgpu_budget = target_frame_budget_us_pure(PlatformRenderTarget::BrowserWebGpuPbr);
    assert_eq!(desktop_budget, 16_667);
    assert_eq!(webgpu_budget, 33_333);

    let fit = allocate_pass_budgets_pure(desktop_budget, 2_000, 3_000, 6_000, 2_000, 1_000);
    assert!(!fit.downgrade_applied);
    assert_eq!(fit.resolved_tier, RenderDowngradeTier::FullQuality);
    assert_eq!(fit.total_allocated_us, 14_000);

    let mild = allocate_pass_budgets_pure(10_000, 2_500, 2_500, 4_000, 2_000, 1_000);
    assert!(mild.downgrade_applied);
    assert_eq!(mild.resolved_tier, RenderDowngradeTier::ScaledResolution);
    assert!(mild.total_allocated_us <= 10_000);

    let severe = allocate_pass_budgets_pure(10_000, 5_000, 5_000, 8_000, 4_000, 2_000);
    assert!(severe.downgrade_applied);
    assert_eq!(severe.resolved_tier, RenderDowngradeTier::ReducedEffects);
    assert!(severe.total_allocated_us <= 10_000);

    let zero = allocate_pass_budgets_pure(0, 100, 100, 100, 100, 100);
    assert!(zero.downgrade_applied);
    assert_eq!(zero.total_allocated_us, 0);
}
