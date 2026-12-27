#![forbid(unsafe_code)]

use ef_render_viewport_plan::{
    HosieryWeaveKind, MAX_ANTI_MOIRE_MIP_BIAS_EV, MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS,
    MIN_RENDER_DIM_PX, MIN_RESOLUTION_SCALE_BPS, MultiPlatformRenderReport,
    NYQUIST_CRITICAL_COVERAGE_PX, PassBudgetAllocation, PlatformRenderTarget, RenderDowngradeTier,
    RenderPassKind, RenderPassNode, ScaledViewportDimensions, ViewportPlanError,
    align_even_clamped_px_pure, allocate_pass_budgets_pure, clamp_resolution_scale_bps_pure,
    compute_anti_moire_mip_bias_ev, compute_scaled_viewport_pure,
    plan_all_platform_viewports_showcase, plan_viewport_render_graph, required_moire_filter_floor,
    target_frame_budget_us_pure, validate_pass_dag,
};

fn node(pass_id: &str, kind: RenderPassKind, deps: &[&str]) -> RenderPassNode {
    RenderPassNode {
        pass_id: pass_id.to_owned(),
        kind,
        estimated_ms: 1.0,
        vram_mb: 16,
        depends_on: deps.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[test]
fn resolution_scale_alignment_and_budget_allocation_extremes() {
    assert_eq!(clamp_resolution_scale_bps_pure(0), MIN_RESOLUTION_SCALE_BPS);
    assert_eq!(
        clamp_resolution_scale_bps_pure(MIN_RESOLUTION_SCALE_BPS - 1),
        MIN_RESOLUTION_SCALE_BPS
    );
    assert_eq!(
        clamp_resolution_scale_bps_pure(MIN_RESOLUTION_SCALE_BPS),
        MIN_RESOLUTION_SCALE_BPS
    );
    assert_eq!(
        clamp_resolution_scale_bps_pure(MAX_RESOLUTION_SCALE_BPS),
        MAX_RESOLUTION_SCALE_BPS
    );
    assert_eq!(
        clamp_resolution_scale_bps_pure(u16::MAX),
        MAX_RESOLUTION_SCALE_BPS
    );

    // Odd values align down even; min/max clamps hold.
    assert_eq!(align_even_clamped_px_pure(0), MIN_RENDER_DIM_PX);
    assert_eq!(align_even_clamped_px_pure(321), 320);
    assert_eq!(align_even_clamped_px_pure(1_921), 1_920);
    assert_eq!(align_even_clamped_px_pure(u32::MAX), MAX_RENDER_DIM_PX);

    // Extreme aspect ratios and u32::MAX dimensions stay even and bounded.
    for (w, h, scale) in [
        (100, 7_680, 10_000),
        (7_680, 100, 7_500),
        (u32::MAX, u32::MAX, 5_000),
        (0, 0, 0),
    ] {
        let scaled = compute_scaled_viewport_pure(w, h, scale);
        assert_eq!(scaled.render_width_px % 2, 0);
        assert_eq!(scaled.render_height_px % 2, 0);
        assert!((MIN_RENDER_DIM_PX..=MAX_RENDER_DIM_PX).contains(&scaled.render_width_px));
        assert!((MIN_RENDER_DIM_PX..=MAX_RENDER_DIM_PX).contains(&scaled.render_height_px));
        assert!(
            (MIN_RESOLUTION_SCALE_BPS..=MAX_RESOLUTION_SCALE_BPS)
                .contains(&scaled.applied_scale_bps)
        );
        let json = serde_json::to_string(&scaled).unwrap();
        let rt: ScaledViewportDimensions = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, scaled);
    }

    // Exact 75% downgrade boundary and u64::MAX overflow-safe allocation.
    let boundary_scaled = allocate_pass_budgets_pure(7_500, 2_000, 2_000, 2_000, 2_000, 2_000);
    assert!(boundary_scaled.downgrade_applied);
    assert_eq!(
        boundary_scaled.resolved_tier,
        RenderDowngradeTier::ScaledResolution
    );
    assert!(boundary_scaled.total_allocated_us <= 7_500);

    let boundary_reduced = allocate_pass_budgets_pure(7_499, 2_000, 2_000, 2_000, 2_000, 2_000);
    assert!(boundary_reduced.downgrade_applied);
    assert_eq!(
        boundary_reduced.resolved_tier,
        RenderDowngradeTier::ReducedEffects
    );
    assert!(boundary_reduced.total_allocated_us <= 7_499);

    let max_req = allocate_pass_budgets_pure(
        target_frame_budget_us_pure(PlatformRenderTarget::DesktopHardwareRt),
        u64::MAX,
        u64::MAX,
        u64::MAX,
        u64::MAX,
        u64::MAX,
    );
    assert!(max_req.downgrade_applied);
    assert!(max_req.total_allocated_us <= max_req.frame_budget_us);
    let alloc_json = serde_json::to_string(&max_req).unwrap();
    let alloc_rt: PassBudgetAllocation = serde_json::from_str(&alloc_json).unwrap();
    assert_eq!(alloc_rt, max_req);
}

#[test]
fn render_pass_dag_validation_ordering_and_error_guards() {
    for target in PlatformRenderTarget::ALL {
        let plan = plan_viewport_render_graph(target, 1_280, 720, 1);
        let order = validate_pass_dag(&plan.passes).expect("canonical plan must be valid DAG");
        assert_eq!(order.len(), plan.passes.len());
        assert!(target.label().is_ascii());
    }

    // Duplicate pass ID rejected.
    let dup = [
        node("gbuf", RenderPassKind::GBufferAndCardSlabs, &[]),
        node("gbuf", RenderPassKind::GBufferAndCardSlabs, &[]),
    ];
    let dup_err = validate_pass_dag(&dup).unwrap_err();
    assert_eq!(
        dup_err,
        ViewportPlanError::DuplicatePassId("gbuf".to_owned())
    );
    assert!(dup_err.to_string().is_ascii());

    // Missing dependency rejected.
    let missing = [node("post", RenderPassKind::VfxAndPathAuras, &["ghost"])];
    let miss_err = validate_pass_dag(&missing).unwrap_err();
    assert_eq!(
        miss_err,
        ViewportPlanError::MissingDependency {
            pass_id: "post".to_owned(),
            dependency: "ghost".to_owned(),
        }
    );
    assert!(miss_err.to_string().is_ascii());

    // Dependency cycle rejected.
    let cycle = [
        node("a", RenderPassKind::GBufferAndCardSlabs, &["b"]),
        node("b", RenderPassKind::VfxAndPathAuras, &["a"]),
    ];
    let cycle_err = validate_pass_dag(&cycle).unwrap_err();
    assert!(matches!(cycle_err, ViewportPlanError::CycleDetected(_)));
    assert!(cycle_err.to_string().is_ascii());
}

#[test]
fn anti_moire_filter_floor_and_mip_bias_bounds_hold() {
    let weaves = [
        HosieryWeaveKind::DiamondFishnet,
        HosieryWeaveKind::OpaqueMicrofiber,
        HosieryWeaveKind::LaceTrim,
        HosieryWeaveKind::SheerNylonDenier20,
    ];
    for weave in weaves {
        for cov in [0.0_f32, 1.0, NYQUIST_CRITICAL_COVERAGE_PX, 12.0, f32::NAN] {
            let floor = required_moire_filter_floor(weave, cov);
            assert!(floor.is_finite() && (0.0..=1.0).contains(&floor));
            let bias = compute_anti_moire_mip_bias_ev(weave, cov, 2);
            assert!(bias.is_finite() && (0.0..=MAX_ANTI_MOIRE_MIP_BIAS_EV).contains(&bias));
        }
    }
    assert!(
        required_moire_filter_floor(HosieryWeaveKind::DiamondFishnet, 1.5)
            >= required_moire_filter_floor(HosieryWeaveKind::DiamondFishnet, 12.0)
    );
}

#[test]
fn multi_platform_showcase_digest_and_json_roundtrip() {
    let r1 = plan_all_platform_viewports_showcase();
    let r2 = plan_all_platform_viewports_showcase();
    assert_eq!(r1, r2);
    assert_ne!(r1.plans_digest, 0);
    assert!(r1.all_budgets_ok);
    assert!(r1.hosiery_shader_valid);
    assert!(r1.desktop.passes.len() >= r1.mobile.passes.len());
    assert!(r1.mobile.passes.len() >= r1.webgpu.passes.len());
    assert_eq!(r1.desktop.target_fps, 60);
    assert_eq!(r1.mobile.target_fps, 60);
    assert_eq!(r1.webgpu.target_fps, 30);

    let j1 = serde_json::to_string(&r1).unwrap();
    let j2 = serde_json::to_string(&r2).unwrap();
    assert_eq!(j1, j2);
    let rt: MultiPlatformRenderReport = serde_json::from_str(&j1).unwrap();
    assert_eq!(rt.plans_digest, r1.plans_digest);
    assert_eq!(rt.desktop.passes.len(), r1.desktop.passes.len());
    assert_eq!(rt.mobile.passes.len(), r1.mobile.passes.len());
    assert_eq!(rt.webgpu.passes.len(), r1.webgpu.passes.len());
}
