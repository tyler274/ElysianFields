//! Opt-in Bevy `0.20.1` plugin bridging neural rendering frontier capabilities
//! (`TTB-DVSM` zero-KV-cache fast weights, *DiffusionRenderer* manifests, `8DNA`
//! cooperative-vector BRDFs, and multi-layer reservoir splatting) onto upstream
//! `bevy_solari` and `bevy_pbr`.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::ResMut;
use bevy::render::RenderApp;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use bevy::solari::prelude::{SolariLighting, SolariPlugins};

use crate::coop_vec_mlp::{COOP_VEC_TILE_WIDTH, MultiLayerReservoirSplatConfig};
use crate::diffusion_renderer::{DiffusionRelightManifest, ForwardRelightPreset};
use crate::dvsm::{BakedFastWeightMlp, DvsmFastWeightConfig};

/// Ordered [`Update`] stages registered by [`NeuralRenderFrontierBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NeuralFrontierSystemSet {
    /// Apply config updates and enforce the zero-KV-cache invariant.
    ProbeCapabilities,
    /// Validate offline *DiffusionRenderer* manifests and sync frontier status.
    SyncPlan,
}

/// Active rendering path selected for neural frontier execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NeuralFrontierBackendMode {
    /// Hardware ray tracing via upstream `bevy_solari::prelude::SolariPlugins`.
    SolariNeuralAssisted,
    /// Deferred `bevy_pbr` fallback when RT features or `RenderApp` are unavailable.
    DeferredPbrNeuralFallback,
    /// Pure headless CPU evaluation with zero GPU device initialization.
    HeadlessSoftware,
}

/// Updates `TTB-DVSM` fast-weight and multi-layer reservoir splatting configurations.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct UpdateNeuralFrontierConfigCommand {
    /// Candidate `TTB-DVSM` configuration (non-zero `kv_cache_bytes` fails closed).
    pub dvsm_config: DvsmFastWeightConfig,
    /// Candidate multi-layer reservoir splatting configuration.
    pub splat_config: MultiLayerReservoirSplatConfig,
    /// Optional explicit `WgpuFeatures` override for capability probing tests.
    pub probe_wgpu_features: Option<WgpuFeatures>,
}

/// Validates an offline *DiffusionRenderer* relighting manifest and records its digest.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ValidateDiffusionManifestCommand {
    /// Logical asset identifier.
    pub asset_id: String,
    /// G-buffer width in pixels.
    pub width: u32,
    /// G-buffer height in pixels.
    pub height: u32,
    /// Forward relighting presets to include.
    pub presets: Vec<ForwardRelightPreset>,
    /// Deterministic denoising step count.
    pub diffusion_steps: u32,
    /// Deterministic seed.
    pub seed: u64,
}

/// Canonical ECS resource tracking `bevy_solari` / `bevy_pbr` neural frontier capability state.
#[derive(Resource, Debug, Clone)]
pub struct NeuralFrontierCapabilityResource {
    /// Validated zero-KV-cache `TTB-DVSM` configuration.
    pub dvsm_config: DvsmFastWeightConfig,
    /// Observed KV-cache byte footprint (invariant: always `0`).
    pub dvsm_kv_cache_bytes: usize,
    /// Exact `O(1)` multiply-add FLOP count per ray for the baked fast-weight MLP.
    pub dvsm_flops_per_ray: usize,
    /// Validated multi-layer reservoir splatting thresholds.
    pub splat_config: MultiLayerReservoirSplatConfig,
    /// Cooperative-vector tile width (`8`).
    pub coop_vec_tile_width: usize,
    /// Active backend execution mode.
    pub backend_mode: NeuralFrontierBackendMode,
    /// Whether live `WgpuFeatures` satisfy [`SolariPlugins::required_wgpu_features`].
    pub solari_supported: bool,
    /// Names of missing `WgpuFeatures` preventing hardware `bevy_solari` activation.
    pub missing_wgpu_features: Vec<String>,
    /// Digest of the most recently validated *DiffusionRenderer* manifest.
    pub last_manifest_digest: Option<u64>,
    /// Pass count of the most recently validated *DiffusionRenderer* manifest.
    pub last_manifest_pass_count: usize,
    /// Most recent validation error when a command failed closed.
    pub last_error: Option<String>,
    /// Total configuration and manifest updates processed.
    pub update_count: u64,
}

impl Default for NeuralFrontierCapabilityResource {
    fn default() -> Self {
        let dvsm_config = DvsmFastWeightConfig::default();
        let mlp = BakedFastWeightMlp::bake_deterministic("frontier_default", dvsm_config, 0x5EED)
            .expect("default DVSM config must bake cleanly");
        Self {
            dvsm_config,
            dvsm_kv_cache_bytes: mlp.kv_cache_bytes(),
            dvsm_flops_per_ray: mlp.flops_per_ray(),
            splat_config: MultiLayerReservoirSplatConfig::default(),
            coop_vec_tile_width: COOP_VEC_TILE_WIDTH,
            backend_mode: NeuralFrontierBackendMode::HeadlessSoftware,
            solari_supported: false,
            missing_wgpu_features: Vec::new(),
            last_manifest_digest: None,
            last_manifest_pass_count: 0,
            last_error: None,
            update_count: 0,
        }
    }
}

/// Returns the exact upstream [`WgpuFeatures`] required by [`SolariPlugins`].
#[must_use]
pub fn required_frontier_solari_features() -> WgpuFeatures {
    SolariPlugins::required_wgpu_features()
}

/// Evaluates whether `available` [`WgpuFeatures`] satisfy upstream `bevy_solari` requirements.
#[must_use]
pub fn evaluate_frontier_solari_bridge(
    available: WgpuFeatures,
) -> (NeuralFrontierBackendMode, bool, Vec<String>) {
    let required = required_frontier_solari_features();
    let missing = required.difference(available);
    let missing_names: Vec<String> = missing
        .iter_names()
        .map(|(name, _)| name.to_owned())
        .collect();
    if missing.is_empty() {
        (
            NeuralFrontierBackendMode::SolariNeuralAssisted,
            true,
            Vec::new(),
        )
    } else {
        (
            NeuralFrontierBackendMode::DeferredPbrNeuralFallback,
            false,
            missing_names,
        )
    }
}

/// Builds an upstream `bevy_solari` [`SolariLighting`] component tuned for neural frontier passes.
#[must_use]
pub fn build_neural_solari_lighting(enable_restir: bool, max_bounces: u32) -> SolariLighting {
    SolariLighting {
        restir: enable_restir,
        max_bounces: max_bounces.max(1),
        ..SolariLighting::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing neural rendering frontier capability probing
/// bridged onto `bevy_solari` and `bevy_pbr` (safe under headless CI without `RenderApp`).
#[derive(Debug, Default, Clone, Copy)]
pub struct NeuralRenderFrontierBevyPlugin {
    /// Request registration of upstream [`SolariPlugins`] when `RenderApp` is present.
    pub enable_solari_when_available: bool,
}

impl NeuralRenderFrontierBevyPlugin {
    /// Constructs a plugin configured to attach [`SolariPlugins`] whenever `RenderApp` exists.
    #[must_use]
    pub const fn with_solari() -> Self {
        Self {
            enable_solari_when_available: true,
        }
    }
}

impl Plugin for NeuralRenderFrontierBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<NeuralFrontierCapabilityResource>()
        {
            app.init_resource::<NeuralFrontierCapabilityResource>();
        }

        app.add_message::<UpdateNeuralFrontierConfigCommand>()
            .add_message::<ValidateDiffusionManifestCommand>()
            .configure_sets(
                Update,
                NeuralFrontierSystemSet::ProbeCapabilities
                    .before(NeuralFrontierSystemSet::SyncPlan),
            )
            .add_systems(
                Update,
                apply_frontier_config_commands.in_set(NeuralFrontierSystemSet::ProbeCapabilities),
            )
            .add_systems(
                Update,
                apply_manifest_commands.in_set(NeuralFrontierSystemSet::SyncPlan),
            );

        // Guard SolariPlugins behind RenderApp presence so headless CI apps never panic.
        if self.enable_solari_when_available && app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(SolariPlugins);
        }
    }

    fn finish(&self, app: &mut App) {
        let available = app
            .get_sub_app(RenderApp)
            .and_then(|sub| sub.world().get_resource::<RenderDevice>())
            .map(RenderDevice::features);

        let mut res = app
            .world_mut()
            .resource_mut::<NeuralFrontierCapabilityResource>();
        match available {
            Some(features) => {
                let (mode, supported, missing) = evaluate_frontier_solari_bridge(features);
                res.backend_mode = mode;
                res.solari_supported = supported;
                res.missing_wgpu_features = missing;
            }
            None => {
                res.backend_mode = NeuralFrontierBackendMode::HeadlessSoftware;
                res.solari_supported = false;
                res.missing_wgpu_features = vec!["RenderDeviceUnavailable".to_owned()];
            }
        }
    }
}

fn apply_frontier_config_commands(
    mut commands: MessageReader<UpdateNeuralFrontierConfigCommand>,
    mut res: ResMut<NeuralFrontierCapabilityResource>,
) {
    for cmd in commands.read() {
        if let Err(err) = cmd.dvsm_config.validate() {
            res.last_error = Some(err.to_string());
            res.update_count = res.update_count.saturating_add(1);
            continue;
        }
        if let Err(err) = cmd.splat_config.validate() {
            res.last_error = Some(err.to_string());
            res.update_count = res.update_count.saturating_add(1);
            continue;
        }
        match BakedFastWeightMlp::bake_deterministic("frontier_probe", cmd.dvsm_config, 0x5EED) {
            Ok(mlp) => {
                res.dvsm_config = cmd.dvsm_config;
                res.dvsm_kv_cache_bytes = mlp.kv_cache_bytes();
                res.dvsm_flops_per_ray = mlp.flops_per_ray();
                res.splat_config = cmd.splat_config;
                if let Some(features) = cmd.probe_wgpu_features {
                    let (mode, supported, missing) = evaluate_frontier_solari_bridge(features);
                    res.backend_mode = mode;
                    res.solari_supported = supported;
                    res.missing_wgpu_features = missing;
                }
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        res.update_count = res.update_count.saturating_add(1);
    }
}

fn apply_manifest_commands(
    mut commands: MessageReader<ValidateDiffusionManifestCommand>,
    mut res: ResMut<NeuralFrontierCapabilityResource>,
) {
    for cmd in commands.read() {
        match DiffusionRelightManifest::build_manifest(
            &cmd.asset_id,
            cmd.width,
            cmd.height,
            &cmd.presets,
            cmd.diffusion_steps,
            cmd.seed,
        ) {
            Ok(manifest) => {
                res.last_manifest_digest = Some(manifest.manifest_digest);
                res.last_manifest_pass_count = manifest.relight_passes.len();
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        res.update_count = res.update_count.saturating_add(1);
    }
}
