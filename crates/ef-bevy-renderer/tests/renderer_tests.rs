#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use bevy::MinimalPlugins;
use bevy::ecs::schedule::Schedule;
use bevy::prelude::{App, IntoScheduleConfigs, ResMut, Resource};
use bevy::render::renderer::RenderGraph;
use bevy::state::app::StatesPlugin;
use ef_bevy_renderer::{
    ActiveUpscalerKind, BevyRendererReport, CompiledEfRenderGraph, DEFAULT_MAX_EXTRACTED_INSTANCES,
    DecorrelationConfig, DoubleBufferedExtractor, EfBvhRefitNode, EfGbufferHosieryNode,
    EfNrcCacheNode, EfRenderNodeKind, EfRenderNodeSpec, EfRendererPlugin, EfRestirDiGiNode,
    EfUpscalerCompositeNode, EfVfxTabletopNode, ExtractedFrameSnapshot, ExtractedInstance,
    GpuTimestampProfiler, HardwareExecutionLabel, ProfilerSummary, ReconnectionMode, RendererError,
    RendererFrameConfig, RendererTelemetry, RestirPtEnhancedConfig, SHOWCASE_MEASURED_FRAMES,
    SHOWCASE_WARMUP_FRAMES, UpscalerBridgeConfig, build_camera_view_proj, compile_ef_render_graph,
    compile_ef_render_graph_from_nodes, configure_bevy_render_graph_sets, percentile_sorted,
    reconstruct_with_bridge, run_bevy_renderer_showcase, select_upscaler_for_platform,
    snapshot_gpu_arenas, to_pathtrace_timing_sample,
};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig, Tabletop3dRuntimePlugin,
};
use ef_gpu_arena_verifier::{ArenaError, GpuArenaAllocator, GpuArenaKind};
use ef_render_pathtrace::{DemodulatedGuideSet, UpscalerBackendKind};
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_viewport_wgpu_bridge::HOSIERY_UNIFORM_BLOCK_SIZE;

#[test]
fn graph_compiles_all_six_nodes_across_all_platforms() {
    for target in PlatformRenderTarget::ALL {
        let (w, h, heroes) = match target {
            PlatformRenderTarget::DesktopHardwareRt => (1920, 1080, 2),
            PlatformRenderTarget::MobileHybridRt => (1280, 720, 2),
            PlatformRenderTarget::BrowserWebGpuPbr => (1280, 720, 1),
        };
        let graph = compile_ef_render_graph(target, w, h, heroes).expect("compile graph");

        assert_eq!(graph.nodes.len(), 6);
        assert_eq!(graph.execution_order.len(), 6);
        assert_eq!(graph.execution_order, EfRenderNodeKind::ALL);
        assert_ne!(graph.graph_digest, 0);

        let nrc = graph
            .nodes
            .iter()
            .find(|n| n.node == EfRenderNodeKind::EfNrcCacheNode)
            .expect("nrc node present");
        match target {
            PlatformRenderTarget::DesktopHardwareRt => {
                assert!(nrc.active);
                assert!(!graph.webgpu_compatible);
            }
            PlatformRenderTarget::MobileHybridRt => {
                assert!(!nrc.active);
            }
            PlatformRenderTarget::BrowserWebGpuPbr => {
                assert!(!nrc.active);
                assert!(graph.webgpu_compatible);
            }
        }
    }
}

#[test]
fn graph_topological_sort_is_invariant_to_input_node_order() {
    let baseline = compile_ef_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2)
        .expect("baseline");
    let mut reversed_nodes = baseline.nodes.clone();
    reversed_nodes.reverse();

    let recompiled = compile_ef_render_graph_from_nodes(
        PlatformRenderTarget::DesktopHardwareRt,
        1920,
        1080,
        reversed_nodes,
    )
    .expect("recompiled");

    assert_eq!(baseline.execution_order, recompiled.execution_order);
    assert_eq!(baseline.graph_digest, recompiled.graph_digest);
}

#[test]
fn graph_rejects_duplicate_node() {
    let graph = compile_ef_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1)
        .expect("graph");
    let mut nodes = graph.nodes;
    nodes.push(nodes[0].clone());

    let err = compile_ef_render_graph_from_nodes(
        PlatformRenderTarget::BrowserWebGpuPbr,
        1280,
        720,
        nodes,
    )
    .expect_err("duplicate must fail");
    assert_eq!(
        err,
        RendererError::DuplicateNode(EfRenderNodeKind::EfBvhRefitNode)
    );
}

#[test]
fn graph_rejects_missing_dependency() {
    let bad_node = EfRenderNodeSpec {
        node: EfRenderNodeKind::EfGbufferHosieryNode,
        label: EfRenderNodeKind::EfGbufferHosieryNode.label().to_owned(),
        depends_on: vec![EfRenderNodeKind::EfBvhRefitNode],
        mapped_passes: Vec::new(),
        estimated_ms: 1.0,
        budget_ms: 3.5,
        vram_mb: 16,
        active: true,
        webgpu_compatible: true,
    };

    let err = compile_ef_render_graph_from_nodes(
        PlatformRenderTarget::DesktopHardwareRt,
        1920,
        1080,
        vec![bad_node],
    )
    .expect_err("missing dependency must fail");
    assert_eq!(
        err,
        RendererError::MissingDependency {
            node: EfRenderNodeKind::EfGbufferHosieryNode,
            dependency: EfRenderNodeKind::EfBvhRefitNode,
        }
    );
}

#[test]
fn graph_rejects_cycle() {
    let a = EfRenderNodeSpec {
        node: EfRenderNodeKind::EfBvhRefitNode,
        label: "a".to_owned(),
        depends_on: vec![EfRenderNodeKind::EfVfxTabletopNode],
        mapped_passes: Vec::new(),
        estimated_ms: 1.0,
        budget_ms: 2.0,
        vram_mb: 8,
        active: true,
        webgpu_compatible: true,
    };
    let b = EfRenderNodeSpec {
        node: EfRenderNodeKind::EfVfxTabletopNode,
        label: "b".to_owned(),
        depends_on: vec![EfRenderNodeKind::EfBvhRefitNode],
        mapped_passes: Vec::new(),
        estimated_ms: 1.0,
        budget_ms: 2.0,
        vram_mb: 8,
        active: true,
        webgpu_compatible: true,
    };

    let err = compile_ef_render_graph_from_nodes(
        PlatformRenderTarget::DesktopHardwareRt,
        1920,
        1080,
        vec![a, b],
    )
    .expect_err("cycle must fail");
    assert!(matches!(err, RendererError::CycleDetected(_)));
}

#[test]
fn bevy_render_graph_schedule_executes_six_nodes_in_strict_chain_order() {
    #[derive(Resource, Clone)]
    struct ExecutionLog(Arc<Mutex<Vec<EfRenderNodeKind>>>);

    let log = Arc::new(Mutex::new(Vec::new()));
    let mut world = bevy::ecs::world::World::new();
    world.insert_resource(ExecutionLog(Arc::clone(&log)));

    let mut schedule = RenderGraph::base_schedule();
    configure_bevy_render_graph_sets(&mut schedule);

    let record = |kind: EfRenderNodeKind| {
        move |res: ResMut<ExecutionLog>| {
            res.0.lock().expect("lock log").push(kind);
        }
    };

    schedule.add_systems((
        record(EfRenderNodeKind::EfVfxTabletopNode).in_set(EfVfxTabletopNode),
        record(EfRenderNodeKind::EfUpscalerCompositeNode).in_set(EfUpscalerCompositeNode),
        record(EfRenderNodeKind::EfNrcCacheNode).in_set(EfNrcCacheNode),
        record(EfRenderNodeKind::EfRestirDiGiNode).in_set(EfRestirDiGiNode),
        record(EfRenderNodeKind::EfGbufferHosieryNode).in_set(EfGbufferHosieryNode),
        record(EfRenderNodeKind::EfBvhRefitNode).in_set(EfBvhRefitNode),
    ));

    let _: &mut Schedule = &mut schedule;
    schedule.run(&mut world);

    let observed = log.lock().expect("lock log").clone();
    assert_eq!(observed, EfRenderNodeKind::ALL);
}

#[test]
fn double_buffered_extractor_swaps_and_reuses_capacity_over_300_frames() {
    let mut extractor = DoubleBufferedExtractor::new(32);
    let initial_inst_caps = extractor.slot_capacities();
    let initial_arena_caps = extractor.arena_capacities();

    assert_eq!(initial_inst_caps, [32, 32]);
    assert_eq!(extractor.write_index(), 0);
    assert_eq!(extractor.read_index(), 1);

    for frame in 0_u64..320 {
        let slot = extractor.begin_extract_frame(frame);
        for i in 0_u64..16 {
            slot.instances.push(ExtractedInstance::identity(
                frame * 100 + i,
                (i % 2) as u8,
                (i % 4) as u32,
            ));
        }
        assert_eq!(slot.instances.len(), 16);
        let expected_read_index = extractor.write_index();
        extractor.commit_and_swap();
        assert_eq!(extractor.read_index(), expected_read_index);
        assert_eq!(extractor.read_slot().frame_index, frame);
        assert_eq!(extractor.read_slot().instances.len(), 16);
    }

    assert_eq!(extractor.swap_count(), 320);
    assert_eq!(extractor.slot_capacities(), initial_inst_caps);
    assert_eq!(extractor.arena_capacities(), initial_arena_caps);
    assert!(extractor.has_zero_capacity_growth());
}

#[test]
fn headless_bevy_app_runs_ef_renderer_plugin_and_extracts_clarity_and_camera() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, EfRendererPlugin::default()));

    // Confirm RenderApp is absent in MinimalPlugins CI mode and plugin stayed safe.
    let telemetry = app.world().resource::<RendererTelemetry>();
    assert!(!telemetry.render_graph_registered);

    app.insert_resource(BudgetTelemetryResource {
        active_entities: 6,
        hero_3d_count: 2,
        ..BudgetTelemetryResource::default()
    });
    app.insert_resource(ClarityTransitionState {
        progress: 0.42,
        ..ClarityTransitionState::default()
    });
    app.insert_resource(CommanderCameraRig {
        current_eye: [0.0, 9.0, 12.0],
        current_look_at: [0.0, 0.0, 0.0],
        ..CommanderCameraRig::default()
    });

    for _ in 0..5 {
        app.update();
    }

    let extractor = app.world().resource::<DoubleBufferedExtractor>();
    let snap = extractor.read_slot();
    assert_eq!(extractor.swap_count(), 5);
    assert_eq!(snap.frame_index, 4);
    assert_eq!(snap.active_3d_entities, 6);
    assert_eq!(snap.hero_3d_count, 2);
    assert_eq!(snap.instances.len(), 6);
    assert!((snap.clarity.progress - 0.42).abs() < f32::EPSILON);
    assert_eq!(snap.camera_eye, [0.0, 9.0, 12.0]);
    assert_eq!(
        snap.hosiery_uniform.as_bytes().len(),
        HOSIERY_UNIFORM_BLOCK_SIZE
    );
    assert!(snap.camera_view_proj.iter().all(|v| v.is_finite()));
    assert!(extractor.has_zero_capacity_growth());

    let cfg = app.world().resource::<RendererFrameConfig>();
    assert_eq!(cfg.next_frame_index, 5);
}

#[test]
fn headless_bevy_app_chains_tabletop_runtime_before_post_update_extraction() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        Tabletop3dRuntimePlugin,
        EfRendererPlugin::default(),
    ));

    for _ in 0..3 {
        app.update();
    }

    let extractor = app.world().resource::<DoubleBufferedExtractor>();
    assert_eq!(extractor.swap_count(), 3);
    assert_eq!(extractor.read_slot().frame_index, 2);
    assert!(extractor.has_zero_capacity_growth());
}

#[test]
fn camera_view_proj_matches_finite_perspective_transform() {
    let vp = build_camera_view_proj([0.0, 8.0, 10.0], [0.0, 0.0, 0.0], 16.0 / 9.0);
    assert!(vp.iter().all(|v| v.is_finite()));
    // Homogeneous clip-space row should not be all zeros.
    assert!(vp[15].abs() > 0.0 || vp[11].abs() > 0.0);
}

#[test]
fn profiler_computes_percentiles_after_discarding_warmup() {
    let mut profiler = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::DesktopRtGpu),
        30,
        300,
    );

    // Inject huge warmup spikes that MUST be ignored in percentile calculation.
    for _ in 0..30 {
        profiler
            .record_frame(&[
                (EfRenderNodeKind::EfBvhRefitNode, 50.0),
                (EfRenderNodeKind::EfGbufferHosieryNode, 50.0),
                (EfRenderNodeKind::EfRestirDiGiNode, 50.0),
                (EfRenderNodeKind::EfNrcCacheNode, 50.0),
                (EfRenderNodeKind::EfUpscalerCompositeNode, 50.0),
                (EfRenderNodeKind::EfVfxTabletopNode, 50.0),
            ])
            .expect("warmup accepted");
    }

    for i in 1..=300 {
        let scale = (i as f32) / 300.0;
        profiler
            .record_frame(&[
                (EfRenderNodeKind::EfBvhRefitNode, 0.5 + scale),
                (EfRenderNodeKind::EfGbufferHosieryNode, 1.0 + scale),
                (EfRenderNodeKind::EfRestirDiGiNode, 1.5 + scale),
                (EfRenderNodeKind::EfNrcCacheNode, 0.4 + scale),
                (EfRenderNodeKind::EfUpscalerCompositeNode, 0.8 + scale),
                (EfRenderNodeKind::EfVfxTabletopNode, 0.3 + scale),
            ])
            .expect("measured frame accepted");
    }

    let summary = profiler.finalize().expect("profiler passes");
    assert_eq!(summary.warmup_frames, 30);
    assert_eq!(summary.measured_frames, 300);
    assert_eq!(summary.hardware_label, HardwareExecutionLabel::DesktopRtGpu);
    assert!(summary.all_passes_passed);
    assert!(summary.total_p50_ms < summary.total_p95_ms);
    assert!(summary.total_p95_ms <= summary.total_p99_ms);
    assert!(summary.total_p99_ms <= summary.frame_budget_ms);

    let pt_sample = to_pathtrace_timing_sample(&summary);
    assert!(pt_sample.total_ms > 0.0);
    assert!((pt_sample.tracked_pass_sum_ms() - summary.total_p50_ms).abs() < 0.15);
}

#[test]
fn percentile_sorted_returns_expected_nearest_rank_values() {
    let data = [1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
    assert_eq!(percentile_sorted(&data, 0.50), 5.0);
    assert_eq!(percentile_sorted(&data, 0.95), 10.0);
    assert_eq!(percentile_sorted(&data, 0.99), 10.0);
    assert_eq!(percentile_sorted(&[], 0.50), 0.0);
}

#[test]
fn profiler_fails_closed_on_missing_hardware_label() {
    let mut profiler =
        GpuTimestampProfiler::new(PlatformRenderTarget::DesktopHardwareRt, None, 0, 10);
    profiler
        .record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, 0.5)])
        .expect("record");

    let err = profiler.finalize().expect_err("missing label must fail");
    assert_eq!(err, RendererError::MissingHardwareLabel);
}

#[test]
fn profiler_fails_closed_without_post_warmup_samples() {
    let mut profiler = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::HeadlessCi),
        5,
        10,
    );
    for _ in 0..5 {
        profiler
            .record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, 0.5)])
            .expect("warmup");
    }

    let err = profiler.finalize().expect_err("zero measured must fail");
    assert_eq!(err, RendererError::InsufficientProfilerSamples);
}

#[test]
fn profiler_rejects_negative_and_nan_timing_samples() {
    let mut profiler = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::HeadlessCi),
        0,
        10,
    );
    assert!(matches!(
        profiler.record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, -0.1)]),
        Err(RendererError::InvalidTimingSample { .. })
    ));
    assert!(matches!(
        profiler.record_frame(&[(EfRenderNodeKind::EfRestirDiGiNode, f32::NAN)]),
        Err(RendererError::InvalidTimingSample { .. })
    ));
}

#[test]
fn profiler_fails_closed_when_pass_budget_is_exceeded() {
    let mut profiler = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::DesktopRtGpu),
        0,
        10,
    );
    profiler
        .record_frame(&[(EfRenderNodeKind::EfGbufferHosieryNode, 9.9)])
        .expect("record");

    let err = profiler.finalize().expect_err("over-budget pass must fail");
    assert!(matches!(
        err,
        RendererError::PassBudgetExceeded {
            node: EfRenderNodeKind::EfGbufferHosieryNode,
            ..
        }
    ));
}

#[test]
fn profiler_fails_closed_when_total_frame_budget_is_exceeded() {
    let mut profiler = GpuTimestampProfiler::new(
        PlatformRenderTarget::DesktopHardwareRt,
        Some(HardwareExecutionLabel::DesktopRtGpu),
        0,
        10,
    );
    profiler.set_pass_budget(EfRenderNodeKind::EfBvhRefitNode, 20.0);
    profiler
        .record_frame(&[(EfRenderNodeKind::EfBvhRefitNode, 18.0)])
        .expect("record");

    let err = profiler
        .finalize()
        .expect_err("over-budget total frame must fail");
    assert!(matches!(err, RendererError::FrameBudgetExceeded { .. }));
}

#[test]
fn upscaler_selects_safe_fallback_on_webgpu_and_headless() {
    for (target, label) in [
        (
            PlatformRenderTarget::DesktopHardwareRt,
            HardwareExecutionLabel::HeadlessCi,
        ),
        (
            PlatformRenderTarget::DesktopHardwareRt,
            HardwareExecutionLabel::SoftwareWebGpu,
        ),
        (
            PlatformRenderTarget::BrowserWebGpuPbr,
            HardwareExecutionLabel::DesktopRtGpu,
        ),
        (
            PlatformRenderTarget::BrowserWebGpuPbr,
            HardwareExecutionLabel::SoftwareWebGpu,
        ),
    ] {
        let cfg = select_upscaler_for_platform(target, label);
        assert_eq!(cfg.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
        assert!(cfg.is_fallback());
        assert!(!cfg.enable_ray_reconstruction);
        assert!(!cfg.enable_frame_gen);
        assert!(cfg.requires_demodulated_guides());
    }

    let mobile = select_upscaler_for_platform(
        PlatformRenderTarget::MobileHybridRt,
        HardwareExecutionLabel::MobileSoc,
    );
    assert_eq!(mobile.active_upscaler, ActiveUpscalerKind::Fsr4);
    assert!(!mobile.is_fallback());

    let desktop = select_upscaler_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        HardwareExecutionLabel::DesktopRtGpu,
    );
    assert_ne!(desktop.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
    assert!(!desktop.is_fallback());
}

#[test]
fn upscaler_bridge_dispatches_all_four_backends_deterministically() {
    let guide = DemodulatedGuideSet {
        diffuse_luminance: 0.65,
        specular_luminance: 0.35,
        linear_depth: 5.0,
        motion_vector_len: 0.4,
        hosiery_transmittance: 0.6,
        hosiery_coverage: 0.75,
    };

    for kind in ActiveUpscalerKind::ALL {
        let cfg = UpscalerBridgeConfig {
            target: PlatformRenderTarget::DesktopHardwareRt,
            hardware_label: HardwareExecutionLabel::DesktopRtGpu,
            active_upscaler: kind,
            fallback_upscaler: ActiveUpscalerKind::SvgfTaaFallback,
            render_scale: 0.75,
            enable_ray_reconstruction: kind.supports_ray_reconstruction(),
            enable_frame_gen: kind.supports_frame_gen(),
            decorrelation: DecorrelationConfig::for_upscaler(kind),
        };
        let first = reconstruct_with_bridge(&cfg, &guide);
        let second = reconstruct_with_bridge(&cfg, &guide);
        assert_eq!(first, second);
        assert_eq!(first.backend, kind.to_pathtrace_backend());
        assert_eq!(
            ActiveUpscalerKind::from_pathtrace_backend(UpscalerBackendKind::OpenSvgf),
            ActiveUpscalerKind::SvgfTaaFallback
        );
    }
}

#[test]
fn gpu_arena_snapshot_detects_zero_leak_and_catches_transient_leaks() {
    let mut arena =
        GpuArenaAllocator::new(GpuArenaKind::HosieryUniformBuffer, 4096, 8).expect("arena");
    let mut out = Vec::with_capacity(1);

    arena.begin_frame().expect("begin");
    let h = arena
        .alloc(HOSIERY_UNIFORM_BLOCK_SIZE as u64, 16, true)
        .expect("alloc");
    snapshot_gpu_arenas(std::slice::from_ref(&arena), &mut out).expect("snapshot");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].live_bytes, HOSIERY_UNIFORM_BLOCK_SIZE as u64);
    assert!(out[0].conservation_ok);

    // Leaking transient before end_frame must fail closed.
    assert!(matches!(
        arena.end_frame(),
        Err(ArenaError::TransientLeakDetected { .. })
    ));

    arena.free(h).expect("free");
    arena.end_frame().expect("end");
    assert_eq!(arena.live_bytes(), 0);
}

#[test]
fn showcase_report_is_deterministic_and_passes_all_gates() {
    let first = run_bevy_renderer_showcase();
    let second = run_bevy_renderer_showcase();

    assert_eq!(first, second);
    assert_ne!(first.report_digest, 0);
    assert_eq!(first.graph.nodes.len(), 6);
    assert_eq!(first.profiler.warmup_frames, SHOWCASE_WARMUP_FRAMES);
    assert_eq!(first.profiler.measured_frames, SHOWCASE_MEASURED_FRAMES);
    assert!(first.profiler.all_passes_passed);
    assert_eq!(
        first.profiler.hardware_label,
        HardwareExecutionLabel::HeadlessCi
    );
    assert_eq!(
        first.upscaler.active_upscaler,
        ActiveUpscalerKind::SvgfTaaFallback
    );
    assert!(first.zero_capacity_growth);
    assert!(first.arena_audit_passed);
    assert_eq!(first.hosiery_block_size_bytes, 48);
    assert_eq!(
        first.final_frame_snapshot.arena_budgets.len(),
        GpuArenaKind::ALL.len()
    );
    assert_eq!(
        first.swap_count,
        (SHOWCASE_WARMUP_FRAMES + SHOWCASE_MEASURED_FRAMES + 1) as u64
    );
    assert_eq!(DEFAULT_MAX_EXTRACTED_INSTANCES, 64);
}

#[test]
fn serde_roundtrips_for_public_types() {
    let report = run_bevy_renderer_showcase();

    let graph_json = serde_json::to_string(&report.graph).expect("ser graph");
    let graph_back: CompiledEfRenderGraph = serde_json::from_str(&graph_json).expect("de graph");
    assert_eq!(report.graph, graph_back);

    let snap_json = serde_json::to_string(&report.final_frame_snapshot).expect("ser snap");
    let snap_back: ExtractedFrameSnapshot = serde_json::from_str(&snap_json).expect("de snap");
    assert_eq!(report.final_frame_snapshot, snap_back);

    let prof_json = serde_json::to_string(&report.profiler).expect("ser profiler");
    let prof_back: ProfilerSummary = serde_json::from_str(&prof_json).expect("de profiler");
    assert_eq!(report.profiler, prof_back);

    let up_json = serde_json::to_string(&report.upscaler).expect("ser upscaler");
    let up_back: UpscalerBridgeConfig = serde_json::from_str(&up_json).expect("de upscaler");
    assert_eq!(report.upscaler, up_back);

    let extractor = DoubleBufferedExtractor::new(8);
    let ext_json = serde_json::to_string(&extractor).expect("ser extractor");
    let ext_back: DoubleBufferedExtractor = serde_json::from_str(&ext_json).expect("de extractor");
    assert_eq!(extractor, ext_back);

    let rep_json = serde_json::to_string(&report).expect("ser report");
    let rep_back: BevyRendererReport = serde_json::from_str(&rep_json).expect("de report");
    assert_eq!(report, rep_back);
}

#[test]
fn restir_pt_enhanced_defaults_to_footprint_and_reciprocal_pairing() {
    let cfg = RestirPtEnhancedConfig::default();
    assert_eq!(cfg.reconnection_mode, ReconnectionMode::Footprint);
    assert!(cfg.uses_unified_reservoir());
    assert!(cfg.uses_reciprocal_pairing());
    assert!(cfg.min_connection_footprint > 0.0);
    assert!(cfg.min_pdf_roughness > 0.0);
    assert!(cfg.min_connection_footprint_sigma >= 0.0);
    assert!(cfg.min_pdf_roughness_sigma >= 0.0);
    assert!(cfg.max_jacobian_clamp >= 1.0);
    assert!(cfg.validate().is_ok());

    let json = serde_json::to_string(&cfg).expect("ser restir");
    let back: RestirPtEnhancedConfig = serde_json::from_str(&json).expect("de restir");
    assert_eq!(cfg, back);
    assert_eq!(ReconnectionMode::ALL.len(), 2);
}

#[test]
fn restir_jacobian_clamping_handles_nan_inf_negative_and_extremes() {
    let cfg = RestirPtEnhancedConfig {
        max_jacobian_clamp: 8.0,
        ..RestirPtEnhancedConfig::default()
    };
    assert_eq!(cfg.clamp_jacobian(f32::NAN), 0.0);
    assert_eq!(cfg.clamp_jacobian(f32::INFINITY), 0.0);
    assert_eq!(cfg.clamp_jacobian(f32::NEG_INFINITY), 0.0);
    assert_eq!(cfg.clamp_jacobian(0.0), 0.0);
    assert_eq!(cfg.clamp_jacobian(-3.5), 3.5);
    assert_eq!(cfg.clamp_jacobian(25.0), 8.0);
    assert_eq!(cfg.clamp_jacobian(1.25), 1.25);
}

#[test]
fn select_upscaler_auto_enables_decorrelation_for_dlss_rr() {
    let desktop = select_upscaler_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        HardwareExecutionLabel::DesktopRtGpu,
    );
    if desktop.active_upscaler == ActiveUpscalerKind::DlssSrRr {
        assert!(desktop.decorrelation.enabled);
        assert!(desktop.decorrelation.duplication_map_enabled);
        assert!(desktop.decorrelation.decorrelation_factor > 0.0);
        assert!(desktop.decorrelation.decorrelation_factor <= 1.0);
    }

    let dlss_dec = DecorrelationConfig::for_upscaler(ActiveUpscalerKind::DlssSrRr);
    assert!(dlss_dec.enabled);
    assert!(dlss_dec.duplication_map_enabled);
    assert!(dlss_dec.validate().is_ok());

    let svgf = select_upscaler_for_platform(
        PlatformRenderTarget::BrowserWebGpuPbr,
        HardwareExecutionLabel::SoftwareWebGpu,
    );
    assert_eq!(svgf.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
    assert!(!svgf.decorrelation.enabled);
    assert!(!svgf.decorrelation.duplication_map_enabled);
    assert_eq!(svgf.decorrelation.decorrelation_factor, 0.0);

    let mobile = select_upscaler_for_platform(
        PlatformRenderTarget::MobileHybridRt,
        HardwareExecutionLabel::MobileSoc,
    );
    assert_eq!(mobile.active_upscaler, ActiveUpscalerKind::Fsr4);
    assert!(!mobile.decorrelation.enabled);
}

#[test]
fn restir_config_validation_rejects_out_of_range_parameters() {
    let bad_factor = RestirPtEnhancedConfig {
        decorrelation: DecorrelationConfig {
            enabled: true,
            decorrelation_factor: 1.5,
            duplication_map_enabled: true,
        },
        ..RestirPtEnhancedConfig::default()
    };
    assert!(matches!(
        bad_factor.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));

    let bad_jacobian = RestirPtEnhancedConfig {
        max_jacobian_clamp: 0.5,
        ..RestirPtEnhancedConfig::default()
    };
    assert!(matches!(
        bad_jacobian.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));

    let bad_sigma = RestirPtEnhancedConfig {
        min_pdf_roughness_sigma: f32::NAN,
        ..RestirPtEnhancedConfig::default()
    };
    assert!(matches!(
        bad_sigma.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));
}
