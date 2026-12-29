//! Bevy `0.20.1` [`EfRendererPlugin`] wiring extraction, double buffering,
//! timestamp profiling, upscaler configuration, and the 6-node `RenderGraph` schedule.

use bevy::prelude::{App, IntoScheduleConfigs, Plugin, ResMut, Resource};
use bevy::render::renderer::RenderGraph;
use bevy::render::{ExtractSchedule, RenderApp};
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::extraction::{
    DEFAULT_MAX_EXTRACTED_INSTANCES, DoubleBufferedExtractor, RendererFrameConfig,
    extract_frame_to_double_buffer,
};
use crate::graph::{
    CompiledEfRenderGraph, EfBvhRefitNode, EfGbufferHosieryNode, EfNrcCacheNode, EfRestirDiGiNode,
    EfUpscalerCompositeNode, EfVfxTabletopNode, compile_ef_render_graph,
    configure_bevy_render_graph_sets,
};
use crate::neural_frontier::{NeuralFrontierRenderConfig, NeuralFrontierRenderPlugin};
use crate::profiler::{
    GpuTimestampProfiler, HardwareExecutionLabel, SHOWCASE_MEASURED_FRAMES, SHOWCASE_WARMUP_FRAMES,
};
use crate::restir::RestirPtEnhancedConfig;
use crate::swarm_compute::{SwarmComputeTelemetry, sync_swarm_compute_telemetry_system};
use crate::upscaler::select_upscaler_for_platform;

/// Live render-world registration and frame counter telemetry.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RendererTelemetry {
    /// Whether the Bevy `RenderApp` sub-app was present and wired with `EfRenderGraph`.
    pub render_graph_registered: bool,
    /// Number of times `ExtractSchedule` executed the render-world sync marker.
    pub render_extract_ticks: u64,
    /// Number of times the 6-node `RenderGraph` schedule executed in `RenderApp`.
    pub render_graph_ticks: u64,
}

/// Bevy `0.20.1` presentation-layer renderer plugin.
///
/// Works cleanly in both headless `App::new()` CI environments (where `RenderApp`
/// is absent) and full windowed `RenderApp` builds (where the 6 `Ef*Node` `SystemSet`s
/// are registered into Bevy's schedule-based `RenderGraph`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EfRendererPlugin {
    /// Target rendering platform envelope.
    pub target: PlatformRenderTarget,
    /// Explicit host hardware classification label.
    pub hardware_label: HardwareExecutionLabel,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Active hero character count used for pass budget planning.
    pub hero_count: usize,
    /// Fixed capacity pre-allocated per double-buffered instance slot.
    pub max_instances: usize,
}

impl Default for EfRendererPlugin {
    fn default() -> Self {
        Self {
            target: PlatformRenderTarget::DesktopHardwareRt,
            hardware_label: HardwareExecutionLabel::HeadlessCi,
            width: 1920,
            height: 1080,
            hero_count: 2,
            max_instances: DEFAULT_MAX_EXTRACTED_INSTANCES,
        }
    }
}

impl EfRendererPlugin {
    /// Construct a plugin configured for the given target and explicit hardware label.
    #[must_use]
    pub fn for_target(
        target: PlatformRenderTarget,
        hardware_label: HardwareExecutionLabel,
    ) -> Self {
        let (width, height, hero_count) = match target {
            PlatformRenderTarget::DesktopHardwareRt => (1920, 1080, 2),
            PlatformRenderTarget::MobileHybridRt => (1280, 720, 2),
            PlatformRenderTarget::BrowserWebGpuPbr => (1280, 720, 1),
        };
        Self {
            target,
            hardware_label,
            width,
            height,
            hero_count,
            max_instances: DEFAULT_MAX_EXTRACTED_INSTANCES,
        }
    }
}

impl Plugin for EfRendererPlugin {
    fn build(&self, app: &mut App) {
        let graph: CompiledEfRenderGraph =
            compile_ef_render_graph(self.target, self.width, self.height, self.hero_count)
                .expect("EfRendererPlugin default target graph must compile");
        let upscaler = select_upscaler_for_platform(self.target, self.hardware_label);
        let restir_config = RestirPtEnhancedConfig::for_upscaler(upscaler.active_upscaler);
        let extractor = DoubleBufferedExtractor::new(self.max_instances);
        let profiler = GpuTimestampProfiler::new(
            self.target,
            Some(self.hardware_label),
            SHOWCASE_WARMUP_FRAMES,
            SHOWCASE_MEASURED_FRAMES,
        );
        let safe_width = self.width.max(1);
        let safe_height = self.height.max(1);
        let frame_config = RendererFrameConfig {
            aspect_ratio: (safe_width as f32) / (safe_height as f32),
            ..RendererFrameConfig::default()
        };

        app.insert_resource(graph)
            .insert_resource(upscaler)
            .insert_resource(restir_config)
            .insert_resource(extractor)
            .insert_resource(profiler)
            .insert_resource(frame_config)
            .insert_resource(RendererTelemetry::default())
            .insert_resource(SwarmComputeTelemetry::default())
            .add_systems(
                bevy::prelude::PostUpdate,
                (
                    extract_frame_to_double_buffer,
                    sync_swarm_compute_telemetry_system,
                ),
            );

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            if !app.is_plugin_added::<NeuralFrontierRenderPlugin>() {
                app.add_plugins(NeuralFrontierRenderPlugin {
                    config: NeuralFrontierRenderConfig {
                        target: self.target,
                        width: self.width,
                        height: self.height,
                        ..NeuralFrontierRenderConfig::default()
                    },
                });
            }
            return;
        };

        let render_telemetry = RendererTelemetry {
            render_graph_registered: true,
            ..RendererTelemetry::default()
        };
        let swarm_telemetry = SwarmComputeTelemetry {
            render_app_compute_registered: true,
            render_app_fallback_active: false,
            ..SwarmComputeTelemetry::default()
        };
        render_app.insert_resource(render_telemetry);
        render_app.insert_resource(swarm_telemetry);
        render_app.add_systems(ExtractSchedule, mark_render_extract_tick);

        render_app.init_schedule(RenderGraph);
        let mut schedules = render_app
            .world_mut()
            .resource_mut::<bevy::ecs::schedule::Schedules>();
        if let Some(schedule) = schedules.get_mut(RenderGraph) {
            configure_bevy_render_graph_sets(schedule);
        }

        render_app.add_systems(
            RenderGraph,
            (
                noop_bvh_refit.in_set(EfBvhRefitNode),
                noop_gbuffer_hosiery.in_set(EfGbufferHosieryNode),
                noop_restir_di_gi.in_set(EfRestirDiGiNode),
                noop_nrc_cache.in_set(EfNrcCacheNode),
                noop_upscaler_composite.in_set(EfUpscalerCompositeNode),
                mark_render_graph_tick.in_set(EfVfxTabletopNode),
            ),
        );

        if !app.is_plugin_added::<NeuralFrontierRenderPlugin>() {
            app.add_plugins(NeuralFrontierRenderPlugin {
                config: NeuralFrontierRenderConfig {
                    target: self.target,
                    width: self.width,
                    height: self.height,
                    ..NeuralFrontierRenderConfig::default()
                },
            });
        }
    }
}

fn mark_render_extract_tick(mut telemetry: ResMut<RendererTelemetry>) {
    telemetry.render_extract_ticks = telemetry.render_extract_ticks.saturating_add(1);
}

fn mark_render_graph_tick(mut telemetry: ResMut<RendererTelemetry>) {
    telemetry.render_graph_ticks = telemetry.render_graph_ticks.saturating_add(1);
}

fn noop_bvh_refit() {}
fn noop_gbuffer_hosiery() {}
fn noop_restir_di_gi() {}
fn noop_nrc_cache() {}
fn noop_upscaler_composite() {}
