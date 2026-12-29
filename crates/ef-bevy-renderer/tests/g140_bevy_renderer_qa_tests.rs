//! Integration QA contracts for `ef-bevy-renderer`:
//! platform render-graph compilation & VRAM accounting, upscaler fallback selection,
//! fail-closed profiler budgets, and deterministic headless showcase digests.
//!
//! Pure CPU/config contracts only: does not initialize live GPU hardware.

#![forbid(unsafe_code)]

use ef_bevy_renderer::{
    ActiveUpscalerKind, EfRenderNodeKind, GpuTimestampProfiler, HardwareExecutionLabel,
    RendererError, compile_ef_render_graph, compile_ef_render_graph_from_nodes, percentile_sorted,
    reconstruct_with_bridge, run_bevy_renderer_showcase, select_upscaler_for_platform,
};
use ef_render_pathtrace::DemodulatedGuideSet;
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn platform_targets_render_graph_vram_and_dag_validation() {
    let targets = [
        PlatformRenderTarget::DesktopHardwareRt,
        PlatformRenderTarget::MobileHybridRt,
        PlatformRenderTarget::BrowserWebGpuPbr,
    ];

    let mut digests = Vec::new();
    for target in targets {
        let graph_a =
            compile_ef_render_graph(target, 1280, 720, 4).expect("valid graph must compile");
        let graph_b =
            compile_ef_render_graph(target, 1280, 720, 4).expect("repeat compile must succeed");
        assert_eq!(graph_a, graph_b);
        assert_eq!(graph_a.nodes.len(), EfRenderNodeKind::ALL.len());
        assert_eq!(graph_a.execution_order.len(), EfRenderNodeKind::ALL.len());
        assert!(graph_a.total_estimated_ms.is_finite() && graph_a.total_estimated_ms >= 0.0);

        let sum_vram: u32 = graph_a
            .nodes
            .iter()
            .fold(0_u32, |acc, n| acc.saturating_add(n.vram_mb));
        assert_eq!(graph_a.total_vram_mb, sum_vram);

        let nrc = graph_a
            .nodes
            .iter()
            .find(|n| n.node == EfRenderNodeKind::EfNrcCacheNode)
            .expect("NRC node must be present");
        let expect_nrc = matches!(target, PlatformRenderTarget::DesktopHardwareRt);
        assert_eq!(nrc.active, expect_nrc);

        if matches!(target, PlatformRenderTarget::BrowserWebGpuPbr) {
            assert!(graph_a.webgpu_compatible);
        }
        digests.push(graph_a.graph_digest);
    }
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);

    let base = compile_ef_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1280, 720, 2)
        .expect("base graph compiles");

    let mut dup_nodes = base.nodes.clone();
    dup_nodes.push(base.nodes[0].clone());
    assert!(matches!(
        compile_ef_render_graph_from_nodes(
            PlatformRenderTarget::DesktopHardwareRt,
            1280,
            720,
            dup_nodes,
        ),
        Err(RendererError::DuplicateNode(_))
    ));

    let mut missing_dep = base.nodes.clone();
    missing_dep.retain(|n| n.node != EfRenderNodeKind::EfBvhRefitNode);
    assert!(matches!(
        compile_ef_render_graph_from_nodes(
            PlatformRenderTarget::DesktopHardwareRt,
            1280,
            720,
            missing_dep,
        ),
        Err(RendererError::MissingDependency { .. })
    ));

    let mut cyclic = base.nodes;
    cyclic[0]
        .depends_on
        .push(EfRenderNodeKind::EfVfxTabletopNode);
    assert!(matches!(
        compile_ef_render_graph_from_nodes(
            PlatformRenderTarget::DesktopHardwareRt,
            1280,
            720,
            cyclic,
        ),
        Err(RendererError::CycleDetected(_))
    ));
}

#[test]
fn upscaler_backend_selection_and_fallback_invariants() {
    let targets = [
        PlatformRenderTarget::DesktopHardwareRt,
        PlatformRenderTarget::MobileHybridRt,
        PlatformRenderTarget::BrowserWebGpuPbr,
    ];
    let guide = DemodulatedGuideSet {
        diffuse_luminance: 0.65,
        specular_luminance: 0.35,
        linear_depth: 3.2,
        motion_vector_len: 0.4,
        hosiery_transmittance: 0.6,
        hosiery_coverage: 0.8,
    };

    for target in targets {
        for label in HardwareExecutionLabel::ALL {
            let cfg = select_upscaler_for_platform(target, label);
            assert_eq!(cfg.fallback_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
            assert!(cfg.requires_demodulated_guides());
            assert!(
                cfg.render_scale.is_finite() && cfg.render_scale > 0.0 && cfg.render_scale <= 1.0
            );

            if matches!(target, PlatformRenderTarget::BrowserWebGpuPbr)
                || matches!(
                    label,
                    HardwareExecutionLabel::HeadlessCi | HardwareExecutionLabel::SoftwareWebGpu
                )
            {
                assert!(cfg.is_fallback());
                assert_eq!(cfg.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
                assert!(!cfg.enable_ray_reconstruction);
                assert!(!cfg.enable_frame_gen);
                let expected_scale = if matches!(target, PlatformRenderTarget::MobileHybridRt) {
                    0.67
                } else {
                    1.0
                };
                assert_eq!(cfg.render_scale, expected_scale);
            }

            let out = reconstruct_with_bridge(&cfg, &guide);
            assert!(out.combined_luminance.is_finite());
        }
    }
}

#[test]
fn profiler_fail_closed_budgets_and_headless_showcase_digest() {
    let samples = [1.0_f32, 2.0, 3.0, 4.0, 5.0];
    let p50 = percentile_sorted(&samples, 0.50);
    let p95 = percentile_sorted(&samples, 0.95);
    let p99 = percentile_sorted(&samples, 0.99);
    assert!(p50 <= p95 && p95 <= p99);
    assert_eq!(percentile_sorted(&[], 0.95), 0.0);

    let mut no_label =
        GpuTimestampProfiler::new(PlatformRenderTarget::DesktopHardwareRt, None, 0, 4);
    no_label
        .record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, 1.0)])
        .expect("valid sample records");
    assert!(matches!(
        no_label.finalize(),
        Err(RendererError::MissingHardwareLabel)
    ));

    let empty = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::HeadlessCi),
        2,
        4,
    );
    assert!(matches!(
        empty.finalize(),
        Err(RendererError::InsufficientProfilerSamples)
    ));

    let mut bad_sample = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::HeadlessCi),
        0,
        4,
    );
    assert!(matches!(
        bad_sample.record_frame(&[(EfRenderNodeKind::EfRestirDiGiNode, f32::NAN)]),
        Err(RendererError::InvalidTimingSample { .. })
    ));
    assert!(matches!(
        bad_sample.record_frame(&[(EfRenderNodeKind::EfRestirDiGiNode, -0.5)]),
        Err(RendererError::InvalidTimingSample { .. })
    ));

    let mut over_pass = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::HeadlessCi),
        0,
        2,
    );
    over_pass
        .record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, 99.0)])
        .expect("records before finalize check");
    assert!(matches!(
        over_pass.finalize(),
        Err(RendererError::PassBudgetExceeded { .. })
    ));

    let report_a = run_bevy_renderer_showcase();
    let report_b = run_bevy_renderer_showcase();
    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert!(report_a.zero_capacity_growth);
    assert!(report_a.arena_audit_passed);
    assert!(report_a.profiler.all_passes_passed);

    let json = serde_json::to_string(&report_a).expect("report serializes");
    let decoded: ef_bevy_renderer::BevyRendererReport =
        serde_json::from_str(&json).expect("report deserializes");
    assert_eq!(decoded.report_digest, report_a.report_digest);
}
