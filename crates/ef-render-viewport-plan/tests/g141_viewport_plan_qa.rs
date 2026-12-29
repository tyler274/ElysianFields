//! G141 QA suite for `ef-render-viewport-plan`.
//!
//! Focuses on frame-graph dimension clamping, resolution scaling monotonicity
//! across extreme aspect ratios, exhaustive non-finite and domain guards for
//! hosiery validation, optical kernel sanitization, and DAG tie-breaking.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_render_viewport_plan::{
    HosieryPassSpec, HosieryWeaveKind, MAX_DIELECTRIC_FRESNEL, PlatformRenderTarget,
    RenderPassKind, RenderPassNode, ViewportPlanError, evaluate_hosiery_optical_sample,
    plan_viewport_render_graph, validate_hosiery_spec, validate_pass_dag,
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
fn g141_plan_clamps_tiny_dimensions_and_preserves_pass_invariants() {
    for target in PlatformRenderTarget::ALL {
        for (w, h) in [(0, 0), (1, 1), (63, 63), (64, 64)] {
            for heroes in 0..=4 {
                let plan = plan_viewport_render_graph(target, w, h, heroes);
                assert_eq!(plan.width, 64);
                assert_eq!(plan.height, 64);
                assert!(validate_pass_dag(&plan.passes).is_ok());

                let ids: BTreeSet<&str> = plan.passes.iter().map(|p| p.pass_id.as_str()).collect();
                assert_eq!(ids.len(), plan.passes.len());

                let sum_ms: f32 = plan.passes.iter().map(|p| p.estimated_ms).sum();
                assert!(plan.total_estimated_ms.is_finite());
                assert!((plan.total_estimated_ms - sum_ms).abs() < 1.0e-4);
                assert!(
                    plan.passes
                        .iter()
                        .all(|p| p.estimated_ms.is_finite() && p.estimated_ms >= 0.0)
                );
                assert!(plan.hosiery_mip_bias_ev.is_finite());
                assert!(plan.hosiery_mip_bias_ev >= 0.0);

                let sum_vram = plan
                    .passes
                    .iter()
                    .fold(0_u32, |acc, p| acc.saturating_add(p.vram_mb));
                assert_eq!(plan.total_vram_mb, sum_vram);
            }
        }
    }
}

#[test]
fn g141_resolution_scaling_monotonicity_and_aspect_ratios() {
    let resolutions = [
        (640, 360),
        (1280, 720),
        (1920, 1080),
        (3840, 2160),
        (7680, 4320),
    ];

    for target in PlatformRenderTarget::ALL {
        let mut prev_ms = 0.0_f32;
        let mut prev_vram = 0_u32;
        for (w, h) in resolutions {
            let plan = plan_viewport_render_graph(target, w, h, 2);
            assert!(
                plan.total_estimated_ms + 1.0e-4 >= prev_ms,
                "{target:?} estimated_ms regressed at {w}x{h}"
            );
            assert!(
                plan.total_vram_mb >= prev_vram,
                "{target:?} total_vram_mb regressed at {w}x{h}"
            );
            prev_ms = plan.total_estimated_ms;
            prev_vram = plan.total_vram_mb;
        }
    }

    // Browser WebGPU PBR fails closed at 8K with explicit budget violations.
    let webgpu_8k =
        plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 7680, 4320, 2);
    assert!(!webgpu_8k.frame_budget_ok);
    assert!(!webgpu_8k.vram_budget_ok);
    assert!(!webgpu_8k.budget_violations.is_empty());

    // Ultra-wide and portrait aspect ratios remain DAG-valid with finite mip bias.
    for (w, h) in [(5120, 1440), (1080, 1920), (3440, 1440)] {
        let plan = plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, w, h, 1);
        assert!(validate_pass_dag(&plan.passes).is_ok());
        assert!(plan.hosiery_mip_bias_ev.is_finite());
        assert!(plan.total_estimated_ms.is_finite());
    }
}

#[test]
fn g141_hosiery_validation_exhaustive_domain_and_non_finite_guards() {
    let base = HosieryWeaveKind::SheerNylonDenier20.default_spec();
    let target = PlatformRenderTarget::DesktopHardwareRt;

    // denier bounds: (0.0, 200.0]
    for bad_denier in [
        0.0,
        -5.0,
        200.01,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        let spec = HosieryPassSpec {
            denier: bad_denier,
            ..base.clone()
        };
        assert!(matches!(
            validate_hosiery_spec(&spec, target),
            Err(ViewportPlanError::InvalidHosierySpec(_))
        ));
    }

    // anisotropic_ratio bounds: [0.0, 1.0]
    for bad_aniso in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        let spec = HosieryPassSpec {
            anisotropic_ratio: bad_aniso,
            ..base.clone()
        };
        assert!(matches!(
            validate_hosiery_spec(&spec, target),
            Err(ViewportPlanError::InvalidHosierySpec(_))
        ));
    }

    // moire_filter_strength bounds: [0.0, 1.0]
    for bad_moire in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        let spec = HosieryPassSpec {
            moire_filter_strength: bad_moire,
            ..base.clone()
        };
        assert!(matches!(
            validate_hosiery_spec(&spec, target),
            Err(ViewportPlanError::InvalidHosierySpec(_))
        ));
    }

    // energy_conserving_fresnel bounds: [0.0, MAX_DIELECTRIC_FRESNEL]
    for bad_fresnel in [
        -0.01,
        MAX_DIELECTRIC_FRESNEL + 0.01,
        f32::NAN,
        f32::INFINITY,
    ] {
        let spec = HosieryPassSpec {
            energy_conserving_fresnel: bad_fresnel,
            ..base.clone()
        };
        assert!(matches!(
            validate_hosiery_spec(&spec, target),
            Err(ViewportPlanError::EnergyConservationViolated { .. })
        ));
    }

    // Every skin_transmission_tint channel rejects out-of-range and non-finite entries.
    for idx in 0..3 {
        for bad in [-0.05, 1.05, f32::NAN, f32::NEG_INFINITY] {
            let mut tint = base.skin_transmission_tint;
            tint[idx] = bad;
            let spec = HosieryPassSpec {
                skin_transmission_tint: tint,
                ..base.clone()
            };
            assert!(matches!(
                validate_hosiery_spec(&spec, target),
                Err(ViewportPlanError::InvalidHosierySpec(_))
            ));
        }
    }

    // max_screen_coverage_px bounds: > 0.0 and finite
    for bad_cov in [0.0, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let spec = HosieryPassSpec {
            max_screen_coverage_px: bad_cov,
            ..base.clone()
        };
        assert!(matches!(
            validate_hosiery_spec(&spec, target),
            Err(ViewportPlanError::InvalidHosierySpec(_))
        ));
    }

    // Optical helper sanitizes NaN anisotropic_ratio and invalid denier cleanly.
    let poisoned_aniso = HosieryPassSpec {
        anisotropic_ratio: f32::NAN,
        ..base
    };
    let (h_sample, f_sample) = evaluate_hosiery_optical_sample(&poisoned_aniso, 0.5, 1.0, 0.5);
    assert!(h_sample.transmittance.is_finite() && (0.0..=1.0).contains(&h_sample.transmittance));
    assert!(h_sample.opacity.is_finite() && (0.0..=1.0).contains(&h_sample.opacity));
    assert!(f_sample.coverage.is_finite() && (0.0..=1.0).contains(&f_sample.coverage));

    for bad_denier in [f32::NAN, 0.0, -10.0] {
        let params = HosieryWeaveKind::DiamondFishnet.to_optical_params(bad_denier);
        assert!(params.denier.is_finite() && params.denier > 0.0);
        assert!(params.extinction_sigma.is_finite() && params.extinction_sigma > 0.0);
    }
}

#[test]
fn g141_dag_validator_empty_three_cycle_and_permutation_determinism() {
    assert_eq!(
        validate_pass_dag(&[]).expect("empty DAG is valid"),
        Vec::<String>::new()
    );

    let three_cycle = [
        node("a", RenderPassKind::ShadowOrBvhBuild, &["c"]),
        node("b", RenderPassKind::GBufferAndCardSlabs, &["a"]),
        node("c", RenderPassKind::VfxAndPathAuras, &["b"]),
    ];
    assert!(matches!(
        validate_pass_dag(&three_cycle),
        Err(ViewportPlanError::CycleDetected(_))
    ));

    // Diamond DAG resolves identically regardless of input ordering.
    let order_1 = [
        node("root", RenderPassKind::ShadowOrBvhBuild, &[]),
        node(
            "branch_z",
            RenderPassKind::ClothHairAndHosierySim,
            &["root"],
        ),
        node("branch_a", RenderPassKind::GBufferAndCardSlabs, &["root"]),
        node(
            "join",
            RenderPassKind::TacticalClarityOverlayComposite,
            &["branch_z", "branch_a"],
        ),
    ];
    let order_2 = [
        node(
            "join",
            RenderPassKind::TacticalClarityOverlayComposite,
            &["branch_a", "branch_z"],
        ),
        node("branch_a", RenderPassKind::GBufferAndCardSlabs, &["root"]),
        node("root", RenderPassKind::ShadowOrBvhBuild, &[]),
        node(
            "branch_z",
            RenderPassKind::ClothHairAndHosierySim,
            &["root"],
        ),
    ];
    let topo_1 = validate_pass_dag(&order_1).expect("diamond 1 valid");
    let topo_2 = validate_pass_dag(&order_2).expect("diamond 2 valid");
    assert_eq!(topo_1, topo_2);
    assert_eq!(
        topo_1,
        vec![
            "root".to_owned(),
            "branch_a".to_owned(),
            "branch_z".to_owned(),
            "join".to_owned(),
        ]
    );
}
