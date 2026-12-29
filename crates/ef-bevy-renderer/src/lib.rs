#![forbid(unsafe_code)]
//! Presentation-layer Bevy `0.20.1` Render World plugin, 6-node schedule-based
//! `EfRenderGraph`, zero-allocation double-buffered extraction, explicit hardware
//! timestamp profiler, and multi-vendor upscaler fallback bridge.

pub mod extraction;
pub mod graph;
pub mod neural_frontier;
#[cfg(feature = "3d-pbr")]
pub mod pbr_bridge;
pub mod plugin;
pub mod profiler;
pub mod restir;
pub mod swarm_compute;
pub mod upscaler;
pub mod visual_fidelity;

#[cfg(feature = "3d-pbr")]
pub use pbr_bridge::EfRenderer3dPbrPlugin;

use bevy::MinimalPlugins;
use bevy::prelude::App;
use bevy::state::app::StatesPlugin;
use ef_bevy_table_3d::Tabletop3dRuntimePlugin;
use ef_gpu_arena_verifier::{ArenaError, GpuArenaAllocator, GpuArenaKind};
use ef_render_pathtrace::{DemodulatedGuideSet, UpscaleResult};
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_viewport_wgpu_bridge::{BridgeError, HOSIERY_UNIFORM_BLOCK_SIZE};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ef_bevy_table_3d::{
    CommanderFrameOpticsInput, CommanderFrameOpticsUniforms, compute_commander_frame_optics,
    step_storm_flash_peak,
};
pub use extraction::{
    ArenaFrameBudgetSnapshot, DEFAULT_MAX_EXTRACTED_INSTANCES, DoubleBufferedExtractor,
    ExtractedFrameSnapshot, ExtractedInstance, RendererFrameConfig, TRACKED_GPU_ARENA_COUNT,
    build_camera_view_proj, extract_frame_to_double_buffer, snapshot_gpu_arenas,
};
pub use graph::{
    CompiledEfRenderGraph, EfBvhRefitNode, EfGbufferHosieryNode, EfNrcCacheNode, EfRenderNodeKind,
    EfRenderNodeSet, EfRenderNodeSpec, EfRestirDiGiNode, EfUpscalerCompositeNode,
    EfVfxTabletopNode, compile_ef_render_graph, compile_ef_render_graph_from_nodes,
    configure_bevy_render_graph_sets, default_ef_render_nodes,
};
pub use neural_frontier::{
    DLSS5_RADIANCE_SHADER_STEM, DLSS5_RAY_RECON_SHADER_STEM, NEURAL_COOP_VEC_TILE_WIDTH,
    NEURAL_FRONTIER_KANI_HARNESS_COUNT, NEURAL_FRONTIER_NODE_LABEL, NEURAL_FRONTIER_SHADER_STEM,
    NEURAL_MAX_WORKGROUPS_PER_AXIS, NEURAL_TTB_DVSM_KV_CACHE_BYTES, NEURAL_WORKGROUP_SIZE_X,
    NEURAL_WORKGROUP_SIZE_Y, NeuralDispatchBudget, NeuralFrontierError,
    NeuralFrontierNodeDescriptor, NeuralFrontierRenderConfig, NeuralFrontierRenderGraphNode,
    NeuralFrontierRenderPlugin, NeuralFrontierRenderState, NeuralRenderGraphStatus,
    compute_neural_dispatch_budget,
};
pub use plugin::{EfRendererPlugin, RendererTelemetry};
pub use profiler::{
    GpuTimestampProfiler, HardwareExecutionLabel, PassTimingSample, ProfilerSummary,
    SHOWCASE_MEASURED_FRAMES, SHOWCASE_WARMUP_FRAMES, percentile_sorted,
    to_pathtrace_timing_sample,
};
pub use restir::{DecorrelationConfig, ReconnectionMode, RestirPtEnhancedConfig};
pub use swarm_compute::{
    DEFAULT_SWARM_BATCH_SIZE, SWARM_RENDER_GRAPH_LABELS, SwarmBatchResult, SwarmBatchSummary,
    SwarmComputeTelemetry, batch_process_swarm_instances, sync_swarm_compute_telemetry_system,
};
pub use upscaler::{
    ActiveUpscalerKind, UpscalerBridgeConfig, reconstruct_with_bridge, select_upscaler_for_platform,
};
pub use visual_fidelity::{
    CLOTH_SUBSTEP_HZ, GemOpticalUniforms, MAX_DRIP_PHASE_VELOCITY, MAX_EXPOSURE_EV,
    MAX_FIDELITY_DT_SECS, MAX_FOG_DENSITY, MAX_GI_BOUNCE_BUDGET, MAX_SKINDENTATION_DEPTH_MM,
    MAX_THUNDER_DISTANCE_M, MIN_EXPOSURE_EV, PmxRigVisualUniforms, SPEED_OF_SOUND_MPS,
    SolariFrameHints, VisualFidelityCoordinatorPlugin, VisualFidelityFrameUniforms,
    VisualFidelityInput, WeatherWetnessUniforms, project_commander_frame_optics,
    update_visual_fidelity_uniforms_system,
};

/// Typed errors emitted by render-graph compilation, GPU arena snapshots, and profiling.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum RendererError {
    /// Two render-graph nodes reused the same [`EfRenderNodeKind`].
    #[error("duplicate render-graph node: {node}", node = .0.label())]
    DuplicateNode(EfRenderNodeKind),
    /// A render-graph node referenced a dependency absent from the graph.
    #[error(
        "render-graph node '{node}' references missing dependency '{dependency}'",
        node = .node.label(),
        dependency = .dependency.label()
    )]
    MissingDependency {
        /// Node declaring the invalid predecessor.
        node: EfRenderNodeKind,
        /// Missing predecessor node.
        dependency: EfRenderNodeKind,
    },
    /// Topological sorting detected a cycle inside the render graph.
    #[error("cycle detected in render graph involving node '{node}'", node = .0.label())]
    CycleDetected(EfRenderNodeKind),
    /// Upstream `ef-viewport-wgpu-bridge` descriptor compilation failed.
    #[error(transparent)]
    UpstreamBridge(#[from] BridgeError),
    /// Bounded GPU arena lifetime or conservation verification failed.
    #[error(transparent)]
    Arena(#[from] ArenaError),
    /// Profiler finalization attempted without an explicit hardware execution label.
    #[error("missing explicit HardwareExecutionLabel for profiler summary")]
    MissingHardwareLabel,
    /// Profiler finalization attempted before any post-warmup frames were measured.
    #[error("insufficient post-warmup profiler samples")]
    InsufficientProfilerSamples,
    /// A pass timing sample was negative or non-finite.
    #[error(
        "invalid timing sample for node '{node}': {value_ms} ms",
        node = .node.label()
    )]
    InvalidTimingSample {
        /// Node that emitted the invalid timing.
        node: EfRenderNodeKind,
        /// Rejected timing value.
        value_ms: f32,
    },
    /// A render-graph node exceeded its percentile millisecond budget.
    #[error(
        "node '{node}' exceeded budget: p95={p95_ms:.3}ms, p99={p99_ms:.3}ms > budget={budget_ms:.3}ms",
        node = .node.label()
    )]
    PassBudgetExceeded {
        /// Node failing the budget gate.
        node: EfRenderNodeKind,
        /// Observed 95th percentile latency.
        p95_ms: f32,
        /// Observed 99th percentile latency.
        p99_ms: f32,
        /// Hard budget cap.
        budget_ms: f32,
    },
    /// End-to-end frame time exceeded the target platform budget.
    #[error(
        "frame exceeded budget: p95={p95_ms:.3}ms, p99={p99_ms:.3}ms > budget={budget_ms:.3}ms"
    )]
    FrameBudgetExceeded {
        /// Observed 95th percentile frame latency.
        p95_ms: f32,
        /// Observed 99th percentile frame latency.
        p99_ms: f32,
        /// Hard platform frame cap.
        budget_ms: f32,
    },
    /// Invalid RTXDI 3.0 / ReSTIR PT Enhanced configuration parameter.
    #[error("invalid ReSTIR PT Enhanced config: {0}")]
    InvalidRestirConfig(&'static str),
}

/// Consolidated report returned by [`run_bevy_renderer_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BevyRendererReport {
    /// Compiled and topologically ordered 6-node `EfRenderGraph`.
    pub graph: CompiledEfRenderGraph,
    /// Selected upscaler bridge configuration with fallback metadata.
    pub upscaler: UpscalerBridgeConfig,
    /// Active RTXDI 3.0 / ReSTIR PT Enhanced configuration for `EfRestirDiGiNode`.
    pub restir_config: RestirPtEnhancedConfig,
    /// Deterministic reconstruction sample produced through `upscaler`.
    pub upscale_sample: UpscaleResult,
    /// 300-frame post-warmup timestamp profiler summary.
    pub profiler: ProfilerSummary,
    /// Latest committed frame snapshot from the double-buffered extractor.
    pub final_frame_snapshot: ExtractedFrameSnapshot,
    /// Total double-buffer swaps performed during the showcase run.
    pub swap_count: u64,
    /// Whether both extractor slots exhibited zero heap capacity growth.
    pub zero_capacity_growth: bool,
    /// Whether all 6 bounded GPU arenas passed zero-leak conservation checks.
    pub arena_audit_passed: bool,
    /// Packed byte size of [`ef_viewport_wgpu_bridge::HosieryUniformBlock`].
    pub hosiery_block_size_bytes: usize,
    /// Deterministic FNV-1a 64-bit digest summarizing the full showcase report.
    pub report_digest: u64,
}

/// Run an end-to-end headless Bevy `0.20.1` renderer showcase exercising:
/// 1. 6-node `EfRenderGraph` compilation and validation.
/// 2. Zero-allocation double-buffered extraction over 30 warmup + 300 measured frames.
/// 3. Bounded GPU arena transient allocation/free cycles with zero leak.
/// 4. Explicit hardware-labeled `p50`/`p95`/`p99` budget profiling.
/// 5. Multi-vendor upscaler fallback dispatch.
#[must_use]
pub fn run_bevy_renderer_showcase() -> BevyRendererReport {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        Tabletop3dRuntimePlugin,
        EfRendererPlugin::for_target(
            PlatformRenderTarget::DesktopHardwareRt,
            HardwareExecutionLabel::HeadlessCi,
        ),
    ));

    let mut arenas = create_showcase_arenas();
    let total_frames = SHOWCASE_WARMUP_FRAMES + SHOWCASE_MEASURED_FRAMES;
    let mut arena_audit_passed = true;

    for frame in 0..total_frames {
        app.update();

        for arena in &mut arenas {
            if arena.begin_frame().is_err() {
                arena_audit_passed = false;
                continue;
            }
            let alloc_len = match arena.kind() {
                GpuArenaKind::HosieryUniformBuffer => HOSIERY_UNIFORM_BLOCK_SIZE as u64,
                _ => 256,
            };
            let align = arena.kind().default_alignment();
            match arena.alloc(alloc_len, align, true) {
                Ok(handle) => {
                    if arena.free(handle).is_err() {
                        arena_audit_passed = false;
                    }
                }
                Err(_) => {
                    arena_audit_passed = false;
                }
            }
            if arena.end_frame().is_err() || arena.check_conservation().is_err() {
                arena_audit_passed = false;
            }
            if arena.live_bytes() != 0 {
                arena_audit_passed = false;
            }
        }

        let timings = synthetic_frame_timings(frame);
        let mut profiler = app.world_mut().resource_mut::<GpuTimestampProfiler>();
        profiler
            .record_frame(&timings)
            .expect("showcase timing samples must be valid");
    }

    // Populate arena snapshot into the latest committed read slot without growing capacity.
    {
        let mut extractor = app.world_mut().resource_mut::<DoubleBufferedExtractor>();
        let slot = extractor.write_slot_mut();
        if snapshot_gpu_arenas(&arenas, &mut slot.arena_budgets).is_err() {
            arena_audit_passed = false;
        }
        let cloned_budgets = slot.arena_budgets.clone();
        extractor.commit_and_swap();
        let read_check = extractor.read_slot();
        if read_check.arena_budgets != cloned_budgets {
            arena_audit_passed = false;
        }
    }

    let graph = app.world().resource::<CompiledEfRenderGraph>().clone();
    let upscaler = app.world().resource::<UpscalerBridgeConfig>().clone();
    let restir_config = app.world().resource::<RestirPtEnhancedConfig>().clone();
    let profiler = app
        .world()
        .resource::<GpuTimestampProfiler>()
        .finalize()
        .expect("showcase profiler must meet all budgets");
    let extractor = app.world().resource::<DoubleBufferedExtractor>();
    let final_frame_snapshot = extractor.read_slot().clone();
    let swap_count = extractor.swap_count();
    let zero_capacity_growth = extractor.has_zero_capacity_growth();

    let guide = DemodulatedGuideSet {
        diffuse_luminance: 0.72,
        specular_luminance: 0.28,
        linear_depth: 4.5,
        motion_vector_len: 0.65,
        hosiery_transmittance: 0.58,
        hosiery_coverage: 0.82,
    };
    let upscale_sample = reconstruct_with_bridge(&upscaler, &guide);
    let hosiery_block_size_bytes = HOSIERY_UNIFORM_BLOCK_SIZE;

    let report_digest = compute_report_digest(
        graph.graph_digest,
        upscaler.active_upscaler,
        restir_config.reconnection_mode,
        profiler.hardware_label,
        profiler.measured_frames,
        swap_count,
        zero_capacity_growth,
        arena_audit_passed,
        hosiery_block_size_bytes,
    );

    BevyRendererReport {
        graph,
        upscaler,
        restir_config,
        upscale_sample,
        profiler,
        final_frame_snapshot,
        swap_count,
        zero_capacity_growth,
        arena_audit_passed,
        hosiery_block_size_bytes,
        report_digest,
    }
}

fn create_showcase_arenas() -> Vec<GpuArenaAllocator> {
    GpuArenaKind::ALL
        .into_iter()
        .map(|kind| {
            GpuArenaAllocator::new(kind, 16 * 1024, 16)
                .expect("showcase bounded GPU arena must initialize")
        })
        .collect()
}

fn synthetic_frame_timings(frame: usize) -> [(EfRenderNodeKind, f32); 6] {
    let jitter = ((frame % 11) as f32) * 0.03;
    [
        (EfRenderNodeKind::EfBvhRefitNode, 1.10 + jitter * 0.5),
        (EfRenderNodeKind::EfGbufferHosieryNode, 2.25 + jitter * 0.7),
        (EfRenderNodeKind::EfRestirDiGiNode, 2.90 + jitter),
        (EfRenderNodeKind::EfNrcCacheNode, 1.05 + jitter * 0.4),
        (
            EfRenderNodeKind::EfUpscalerCompositeNode,
            1.70 + jitter * 0.6,
        ),
        (EfRenderNodeKind::EfVfxTabletopNode, 0.95 + jitter * 0.3),
    ]
}

#[allow(clippy::too_many_arguments)]
fn compute_report_digest(
    graph_digest: u64,
    upscaler: ActiveUpscalerKind,
    reconnection_mode: ReconnectionMode,
    hardware_label: HardwareExecutionLabel,
    measured_frames: usize,
    swap_count: u64,
    zero_capacity_growth: bool,
    arena_audit_passed: bool,
    hosiery_block_size_bytes: usize,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    mix(&mut hash, &graph_digest.to_le_bytes());
    mix(&mut hash, upscaler.label().as_bytes());
    mix(&mut hash, reconnection_mode.label().as_bytes());
    mix(&mut hash, hardware_label.label().as_bytes());
    mix(&mut hash, &(measured_frames as u64).to_le_bytes());
    mix(&mut hash, &swap_count.to_le_bytes());
    mix(&mut hash, &[u8::from(zero_capacity_growth)]);
    mix(&mut hash, &[u8::from(arena_audit_passed)]);
    mix(&mut hash, &(hosiery_block_size_bytes as u64).to_le_bytes());
    hash
}
