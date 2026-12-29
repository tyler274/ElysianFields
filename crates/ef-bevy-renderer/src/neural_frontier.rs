//! Bevy `0.20.1` `RenderApp` `RenderGraph` compute-pass bridge for the neural
//! rendering frontier:
//! - `TTB-DVSM` zero-KV-cache fast-weight configuration (`kv_cache_bytes == 0`)
//! - `8DNA` cooperative-vector MLP tile width (`8`)
//! - Anisotropic hosiery PSR dispatch parameters and bounded workgroup budgets
//!
//! Uses Bevy `0.20.1`'s schedule-based `RenderGraph` (`SystemSet` ordering) and
//! `ExtractResourcePlugin` (guarded safely when `RenderApp` is absent in
//! headless CI/test builds). Zero `unsafe`, zero new external dependencies,
//! zero local FNV-1a helpers.

use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, SystemSet};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::renderer::{RenderGraph, RenderGraphSystems};
use bevy::render::{ExtractSchedule, RenderApp};
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::graph::{EfNrcCacheNode, EfUpscalerCompositeNode};

/// Canonical `8DNA` cooperative-vector MLP tile width.
pub const NEURAL_COOP_VEC_TILE_WIDTH: u32 = 8;
/// Strict zero-KV-cache footprint invariant required by `TTB-DVSM`.
pub const NEURAL_TTB_DVSM_KV_CACHE_BYTES: u64 = 0;
/// Compute workgroup width along X for screen-space neural frontier dispatches.
pub const NEURAL_WORKGROUP_SIZE_X: u32 = 8;
/// Compute workgroup height along Y for screen-space neural frontier dispatches.
pub const NEURAL_WORKGROUP_SIZE_Y: u32 = 8;
/// Upper bound on dispatched compute workgroups per axis to keep memory bounded.
pub const NEURAL_MAX_WORKGROUPS_PER_AXIS: u32 = 4_096;
/// Stable render-graph node label string for diagnostics and telemetry.
pub const NEURAL_FRONTIER_NODE_LABEL: &str = "neural_frontier_view_node";
/// Canonical validated DLSS 5 3D-guided neural radiance WGSL shader stem.
pub const DLSS5_RADIANCE_SHADER_STEM: &str = "dlss5_3d_guided_neural_radiance";
/// Canonical validated DLSS 5 neural ray reconstruction WGSL shader stem.
pub const DLSS5_RAY_RECON_SHADER_STEM: &str = "dlss5_neural_ray_reconstruction";
/// Backward-compatible alias referencing [`DLSS5_RADIANCE_SHADER_STEM`].
pub const NEURAL_FRONTIER_SHADER_STEM: &str = DLSS5_RADIANCE_SHADER_STEM;
/// Number of unconditional `#[cfg(kani)]` harnesses verifying config validation bounds.
pub const NEURAL_FRONTIER_KANI_HARNESS_COUNT: usize = 2;

/// Honest runtime capability status for the neural frontier render-graph node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeuralRenderGraphStatus {
    /// `RenderApp` is active on desktop hardware RT with Solari RT capability verified.
    SolariRenderGraphReady,
    /// `RenderApp` is active without Solari RT enablement (deferred PBR fallback).
    DeferredPbrFallback,
    /// Headless CI/unit-test app without a `RenderApp` sub-app.
    HeadlessNoRenderApp,
}

/// Validation errors emitted when checking neural frontier configuration or budgets.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NeuralFrontierError {
    /// `TTB-DVSM` rejected a non-zero KV-cache footprint.
    #[error("TTB-DVSM requires zero KV cache bytes (observed {observed_bytes})")]
    NonZeroKvCache { observed_bytes: u64 },
    /// `8DNA` cooperative-vector tile width must be a positive multiple of `8`.
    #[error("invalid 8DNA MLP tile width {width}: must be a non-zero multiple of 8")]
    InvalidMlpTileWidth { width: u32 },
    /// Hosiery PSR anisotropy strength must be finite and within `0.0..=1.0`.
    #[error("hosiery anisotropy strength must be finite in 0.0..=1.0")]
    InvalidAnisotropyStrength,
    /// Fast-weight dimension must be within `8..=256` and divisible by `8`.
    #[error("invalid TTB-DVSM fast-weight dimension {dim}: must be in 8..=256 and multiple of 8")]
    InvalidFastWeightDim { dim: u32 },
}

/// Main-world configuration extracted into `RenderApp` via `ExtractResourcePlugin`.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralFrontierRenderConfig {
    /// Target rendering platform envelope.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Verified KV-cache footprint for `TTB-DVSM` (strictly `0`).
    pub ttb_dvsm_kv_cache_bytes: u64,
    /// `TTB-DVSM` fast-weight state width (`8..=256`, multiple of `8`).
    pub ttb_dvsm_fast_weight_dim: u32,
    /// `8DNA` cooperative-vector MLP tile width (`>= 8`, multiple of `8`).
    pub mlp_tile_width: u32,
    /// Whether anisotropic hosiery PSR dispatch parameters are active.
    pub hosiery_psr_enabled: bool,
    /// Finite normalized hosiery anisotropy strength (`0.0..=1.0`).
    pub hosiery_anisotropy_strength: f32,
    /// Explicit caller flag confirming Solari RT / cooperative-vector capability.
    /// Defaults to `false` so headless/fallback builds never over-claim RT readiness.
    pub solari_rt_available: bool,
}

impl ExtractResource<RenderApp> for NeuralFrontierRenderConfig {
    type Source = Self;

    fn extract_resource(source: &Self::Source) -> Self {
        source.clone()
    }
}

impl Default for NeuralFrontierRenderConfig {
    fn default() -> Self {
        Self {
            target: PlatformRenderTarget::DesktopHardwareRt,
            width: 1920,
            height: 1080,
            ttb_dvsm_kv_cache_bytes: NEURAL_TTB_DVSM_KV_CACHE_BYTES,
            ttb_dvsm_fast_weight_dim: 64,
            mlp_tile_width: NEURAL_COOP_VEC_TILE_WIDTH,
            hosiery_psr_enabled: true,
            hosiery_anisotropy_strength: 0.72,
            solari_rt_available: false,
        }
    }
}

impl NeuralFrontierRenderConfig {
    /// Validates zero-KV-cache, tile-width alignment, fast-weight width, and finite scalars.
    pub fn validate(&self) -> Result<(), NeuralFrontierError> {
        if self.ttb_dvsm_kv_cache_bytes != NEURAL_TTB_DVSM_KV_CACHE_BYTES {
            return Err(NeuralFrontierError::NonZeroKvCache {
                observed_bytes: self.ttb_dvsm_kv_cache_bytes,
            });
        }
        if self.mlp_tile_width == 0
            || !self
                .mlp_tile_width
                .is_multiple_of(NEURAL_COOP_VEC_TILE_WIDTH)
        {
            return Err(NeuralFrontierError::InvalidMlpTileWidth {
                width: self.mlp_tile_width,
            });
        }
        if self.ttb_dvsm_fast_weight_dim < NEURAL_COOP_VEC_TILE_WIDTH
            || self.ttb_dvsm_fast_weight_dim > 256
            || !self
                .ttb_dvsm_fast_weight_dim
                .is_multiple_of(NEURAL_COOP_VEC_TILE_WIDTH)
        {
            return Err(NeuralFrontierError::InvalidFastWeightDim {
                dim: self.ttb_dvsm_fast_weight_dim,
            });
        }
        if !self.hosiery_anisotropy_strength.is_finite()
            || !(0.0..=1.0).contains(&self.hosiery_anisotropy_strength)
        {
            return Err(NeuralFrontierError::InvalidAnisotropyStrength);
        }
        Ok(())
    }

    /// Computes the honest capability status given whether `RenderApp` is attached.
    #[must_use]
    pub const fn resolve_status(&self, render_app_present: bool) -> NeuralRenderGraphStatus {
        if !render_app_present {
            NeuralRenderGraphStatus::HeadlessNoRenderApp
        } else if matches!(self.target, PlatformRenderTarget::DesktopHardwareRt)
            && self.solari_rt_available
        {
            NeuralRenderGraphStatus::SolariRenderGraphReady
        } else {
            NeuralRenderGraphStatus::DeferredPbrFallback
        }
    }
}

/// Bounded compute dispatch budget computed deterministically from [`NeuralFrontierRenderConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeuralDispatchBudget {
    /// Clamped X workgroup count (`1..=NEURAL_MAX_WORKGROUPS_PER_AXIS`).
    pub workgroups_x: u32,
    /// Clamped Y workgroup count (`1..=NEURAL_MAX_WORKGROUPS_PER_AXIS`).
    pub workgroups_y: u32,
    /// Z workgroup count (always `1`).
    pub workgroups_z: u32,
    /// Verified `8DNA` cooperative-vector MLP tile width.
    pub mlp_tile_width: u32,
    /// Estimated screen-space ray/evaluation invocations per frame.
    pub estimated_evals_per_frame: u64,
    /// Verified `TTB-DVSM` KV-cache bytes (always `0`).
    pub kv_cache_bytes: u64,
    /// Whether every float parameter passed finiteness validation.
    pub finite_verified: bool,
}

/// Validates `config` and computes a strictly bounded compute dispatch budget.
pub fn compute_neural_dispatch_budget(
    config: &NeuralFrontierRenderConfig,
) -> Result<NeuralDispatchBudget, NeuralFrontierError> {
    config.validate()?;
    let w = config.width.max(1);
    let h = config.height.max(1);
    let wg_x = w
        .div_ceil(NEURAL_WORKGROUP_SIZE_X)
        .clamp(1, NEURAL_MAX_WORKGROUPS_PER_AXIS);
    let wg_y = h
        .div_ceil(NEURAL_WORKGROUP_SIZE_Y)
        .clamp(1, NEURAL_MAX_WORKGROUPS_PER_AXIS);
    let tiles_x = u64::from(wg_x);
    let tiles_y = u64::from(wg_y);
    let lanes = u64::from(NEURAL_WORKGROUP_SIZE_X) * u64::from(NEURAL_WORKGROUP_SIZE_Y);
    Ok(NeuralDispatchBudget {
        workgroups_x: wg_x,
        workgroups_y: wg_y,
        workgroups_z: 1,
        mlp_tile_width: config.mlp_tile_width,
        estimated_evals_per_frame: tiles_x.saturating_mul(tiles_y).saturating_mul(lanes),
        kv_cache_bytes: config.ttb_dvsm_kv_cache_bytes,
        finite_verified: true,
    })
}

/// Typed pass descriptor exposing `TTB-DVSM`, `8DNA`, and hosiery-PSR dispatch parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralFrontierNodeDescriptor {
    /// Stable diagnostic node label.
    pub node_label: String,
    /// Canonical neural radiance shader stem wired by this pass.
    pub shader_stem: String,
    /// Canonical neural ray reconstruction shader stem wired by this pass.
    pub ray_recon_shader_stem: String,
    /// Active honest capability status.
    pub status: NeuralRenderGraphStatus,
    /// Verified `TTB-DVSM` fast-weight width.
    pub ttb_dvsm_fast_weight_dim: u32,
    /// Verified `8DNA` MLP tile width.
    pub mlp_tile_width: u32,
    /// Whether anisotropic hosiery PSR dispatch is enabled.
    pub hosiery_psr_enabled: bool,
    /// Verified finite anisotropy scalar (`0.0..=1.0`).
    pub hosiery_anisotropy_strength: f32,
    /// Bounded workgroup dispatch budget.
    pub budget: NeuralDispatchBudget,
}

/// Bevy `0.20.1` schedule-based `RenderGraph` `SystemSet` marker ordered between
/// [`EfNrcCacheNode`] and [`EfUpscalerCompositeNode`].
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NeuralFrontierRenderGraphNode;

/// Live capability and dispatch telemetry stored in both main world and `RenderApp` (when present).
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralFrontierRenderState {
    /// Active honest capability status.
    pub status: NeuralRenderGraphStatus,
    /// Whether `NeuralFrontierRenderGraphNode` was registered inside `RenderApp`.
    pub render_app_registered: bool,
    /// Number of `ExtractSchedule` sync executions observed in `RenderApp`.
    pub extract_ticks: u64,
    /// Number of `RenderGraph` view-node executions observed in `RenderApp`.
    pub view_node_ticks: u64,
    /// Last validated dispatch descriptor.
    pub last_descriptor: NeuralFrontierNodeDescriptor,
    /// Last validation error string if an extracted config failed closed.
    pub last_error: Option<String>,
}

impl NeuralFrontierRenderState {
    /// Constructs an initialized state matching `config` and whether `RenderApp` exists.
    ///
    /// If `compute_neural_dispatch_budget(config)` fails validation, records the error
    /// string in `last_error` and forces `status = NeuralRenderGraphStatus::DeferredPbrFallback`
    /// so invalid initial configs never fail silently.
    #[must_use]
    pub fn from_config(config: &NeuralFrontierRenderConfig, render_app_present: bool) -> Self {
        let (status, budget, last_error) = match compute_neural_dispatch_budget(config) {
            Ok(budget) => (config.resolve_status(render_app_present), budget, None),
            Err(err) => (
                NeuralRenderGraphStatus::DeferredPbrFallback,
                NeuralDispatchBudget {
                    workgroups_x: 1,
                    workgroups_y: 1,
                    workgroups_z: 1,
                    mlp_tile_width: NEURAL_COOP_VEC_TILE_WIDTH,
                    estimated_evals_per_frame: 64,
                    kv_cache_bytes: NEURAL_TTB_DVSM_KV_CACHE_BYTES,
                    finite_verified: false,
                },
                Some(err.to_string()),
            ),
        };
        Self {
            status,
            render_app_registered: render_app_present,
            extract_ticks: 0,
            view_node_ticks: 0,
            last_descriptor: NeuralFrontierNodeDescriptor {
                node_label: NEURAL_FRONTIER_NODE_LABEL.to_owned(),
                shader_stem: DLSS5_RADIANCE_SHADER_STEM.to_owned(),
                ray_recon_shader_stem: DLSS5_RAY_RECON_SHADER_STEM.to_owned(),
                status,
                ttb_dvsm_fast_weight_dim: config.ttb_dvsm_fast_weight_dim,
                mlp_tile_width: config.mlp_tile_width,
                hosiery_psr_enabled: config.hosiery_psr_enabled,
                hosiery_anisotropy_strength: if config.hosiery_anisotropy_strength.is_finite() {
                    config.hosiery_anisotropy_strength.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                budget,
            },
            last_error,
        }
    }
}

#[derive(Resource, Default)]
struct NeuralFrontierPluginInstalled;

/// Idempotent Bevy `0.20.1` plugin wiring [`NeuralFrontierRenderConfig`] extraction
/// and [`NeuralFrontierRenderGraphNode`] into `RenderApp` when present.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NeuralFrontierRenderPlugin {
    /// Initial main-world configuration.
    pub config: NeuralFrontierRenderConfig,
}

impl Plugin for NeuralFrontierRenderPlugin {
    fn build(&self, app: &mut App) {
        if app
            .world()
            .contains_resource::<NeuralFrontierPluginInstalled>()
        {
            return;
        }
        app.insert_resource(NeuralFrontierPluginInstalled);

        if !app
            .world()
            .contains_resource::<NeuralFrontierRenderConfig>()
        {
            app.insert_resource(self.config.clone());
        }

        let has_render_app = app.get_sub_app(RenderApp).is_some();
        let initial_state = NeuralFrontierRenderState::from_config(&self.config, has_render_app);
        app.insert_resource(initial_state.clone());

        if !has_render_app {
            return;
        }

        app.add_plugins(ExtractResourcePlugin::<NeuralFrontierRenderConfig>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app.insert_resource(initial_state);
        render_app.add_systems(ExtractSchedule, mark_neural_extract_tick);

        render_app.init_schedule(RenderGraph);
        let mut schedules = render_app
            .world_mut()
            .resource_mut::<bevy::ecs::schedule::Schedules>();
        if let Some(schedule) = schedules.get_mut(RenderGraph) {
            schedule.configure_sets(
                NeuralFrontierRenderGraphNode
                    .after(EfNrcCacheNode)
                    .before(EfUpscalerCompositeNode)
                    .in_set(RenderGraphSystems::Render),
            );
        }

        render_app.add_systems(
            RenderGraph,
            neural_frontier_view_node_system.in_set(NeuralFrontierRenderGraphNode),
        );
    }
}

fn mark_neural_extract_tick(mut state: ResMut<NeuralFrontierRenderState>) {
    state.extract_ticks = state.extract_ticks.saturating_add(1);
}

fn neural_frontier_view_node_system(
    extracted: Option<Res<NeuralFrontierRenderConfig>>,
    mut state: ResMut<NeuralFrontierRenderState>,
) {
    state.view_node_ticks = state.view_node_ticks.saturating_add(1);
    let Some(cfg) = extracted else {
        return;
    };
    match compute_neural_dispatch_budget(&cfg) {
        Ok(budget) => {
            let status = cfg.resolve_status(true);
            state.status = status;
            state.last_descriptor = NeuralFrontierNodeDescriptor {
                node_label: NEURAL_FRONTIER_NODE_LABEL.to_owned(),
                shader_stem: DLSS5_RADIANCE_SHADER_STEM.to_owned(),
                ray_recon_shader_stem: DLSS5_RAY_RECON_SHADER_STEM.to_owned(),
                status,
                ttb_dvsm_fast_weight_dim: cfg.ttb_dvsm_fast_weight_dim,
                mlp_tile_width: cfg.mlp_tile_width,
                hosiery_psr_enabled: cfg.hosiery_psr_enabled,
                hosiery_anisotropy_strength: cfg.hosiery_anisotropy_strength,
                budget,
            };
            state.last_error = None;
        }
        Err(err) => {
            state.status = NeuralRenderGraphStatus::DeferredPbrFallback;
            state.last_error = Some(err.to_string());
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `NeuralFrontierRenderConfig::validate` rejects non-zero KV cache,
    /// misaligned tile width, out-of-range fast-weight dimension, and non-finite or
    /// out-of-range anisotropy without assumption escapes.
    #[kani::proof]
    fn prove_neural_config_validate_scalar_bounds() {
        let kv_cache_bytes: u64 = kani::any();
        let mlp_tile_width: u32 = kani::any();
        let fast_weight_dim: u32 = kani::any();
        let anisotropy_bits: u32 = kani::any();
        let anisotropy = f32::from_bits(anisotropy_bits);

        let cfg = NeuralFrontierRenderConfig {
            target: PlatformRenderTarget::DesktopHardwareRt,
            width: 1280,
            height: 720,
            ttb_dvsm_kv_cache_bytes: kv_cache_bytes,
            ttb_dvsm_fast_weight_dim: fast_weight_dim,
            mlp_tile_width,
            hosiery_psr_enabled: true,
            hosiery_anisotropy_strength: anisotropy,
            solari_rt_available: false,
        };

        let result = cfg.validate();
        let kv_ok = kv_cache_bytes == NEURAL_TTB_DVSM_KV_CACHE_BYTES;
        let tile_ok = mlp_tile_width != 0 && mlp_tile_width % NEURAL_COOP_VEC_TILE_WIDTH == 0;
        let dim_ok = fast_weight_dim >= NEURAL_COOP_VEC_TILE_WIDTH
            && fast_weight_dim <= 256
            && fast_weight_dim % NEURAL_COOP_VEC_TILE_WIDTH == 0;
        let aniso_ok = anisotropy.is_finite() && anisotropy >= 0.0 && anisotropy <= 1.0;

        assert_eq!(result.is_ok(), kv_ok && tile_ok && dim_ok && aniso_ok);
    }

    /// Proves that `compute_neural_dispatch_budget` always clamps workgroups to
    /// `1..=NEURAL_MAX_WORKGROUPS_PER_AXIS` and preserves zero KV cache bytes
    /// without assumption escapes.
    #[kani::proof]
    fn prove_dispatch_budget_workgroups_bounded() {
        let width: u32 = kani::any();
        let height: u32 = kani::any();

        let cfg = NeuralFrontierRenderConfig {
            width,
            height,
            ..NeuralFrontierRenderConfig::default()
        };
        let budget = compute_neural_dispatch_budget(&cfg);
        assert!(budget.is_ok());
        let b = budget.unwrap();
        assert!(b.workgroups_x >= 1 && b.workgroups_x <= NEURAL_MAX_WORKGROUPS_PER_AXIS);
        assert!(b.workgroups_y >= 1 && b.workgroups_y <= NEURAL_MAX_WORKGROUPS_PER_AXIS);
        assert!(b.workgroups_z == 1);
        assert!(b.kv_cache_bytes == NEURAL_TTB_DVSM_KV_CACHE_BYTES);
        assert!(b.finite_verified);
    }
}
