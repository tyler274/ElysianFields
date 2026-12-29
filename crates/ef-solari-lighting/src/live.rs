//! Opt-in live Bevy `0.20.1` `bevy_solari` integration (`--features solari-live`).
//!
//! Bridges [`SolariPolicyConfig`] contracts and all six G95.4
//! [`PlanetaryDestination`] lighting presets onto upstream
//! [`bevy::solari::prelude::*`] (`SolariPlugins`, `SolariLighting`,
//! `RaytracingMesh3d`) with explicit hardware RT capability checks and a clean
//! deferred-PBR fallback when required `WgpuFeatures` are absent.

use bevy::camera::CameraMainTextureUsages;
use bevy::color::Color;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::light::{DirectionalLight, GlobalAmbientLight};
use bevy::mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::{App, Handle, Plugin, Resource, Transform, Update};
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use bevy::render::view::Msaa;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};
use serde::{Deserialize, Serialize};

use crate::planetary_presets::{
    DestinationSolariPreset, HosierySheenMode, PlanetaryDestination,
    apply_reduced_motion_calm_lock, destination_preset_to_bevy_lights, destination_solari_preset,
    destination_solari_preset_digest,
};
use crate::policy::SolariPolicyConfig;

fn compute_ambient_rgb(preset: &DestinationSolariPreset) -> [f32; 3] {
    [
        (preset.key_sun_rgb[0] * 0.35 + preset.rim_rgb[0] * 0.65).clamp(0.0, 1.0),
        (preset.key_sun_rgb[1] * 0.35 + preset.rim_rgb[1] * 0.65).clamp(0.0, 1.0),
        (preset.key_sun_rgb[2] * 0.35 + preset.rim_rgb[2] * 0.65).clamp(0.0, 1.0),
    ]
}

fn compute_ambient_brightness(preset: &DestinationSolariPreset) -> f32 {
    (preset.envmap_intensity * 0.5 / preset.bounds.contrast.max(0.75)).clamp(80.0, 600.0)
}

/// Currently active planetary Solari lighting preset snapshot for live rendering.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivePlanetarySolariPreset {
    /// Active planetary destination identifier.
    pub destination: PlanetaryDestination,
    /// Full validated preset snapshot (with reduced-motion calm lock applied when enabled).
    pub preset: DestinationSolariPreset,
    /// Whether reduced-motion calm lock is engaged for this active preset.
    pub reduced_motion_locked: bool,
    /// Deterministic 64-bit FNV-1a digest of [`Self::preset`].
    pub preset_digest: u64,
    /// Number of preset switch transitions applied since plugin initialization.
    pub switch_count: u64,
}

impl Default for ActivePlanetarySolariPreset {
    fn default() -> Self {
        Self::from_destination(PlanetaryDestination::HertaSpaceStation, false)
    }
}

impl ActivePlanetarySolariPreset {
    /// Build an active preset snapshot for `destination` with optional reduced-motion calm lock.
    #[must_use]
    pub fn from_destination(
        destination: PlanetaryDestination,
        reduced_motion_locked: bool,
    ) -> Self {
        let base = destination_solari_preset(destination);
        let preset = if reduced_motion_locked {
            apply_reduced_motion_calm_lock(&base)
        } else {
            base
        };
        Self::from_preset(preset)
    }

    /// Build an active preset snapshot directly from an existing [`DestinationSolariPreset`].
    #[must_use]
    pub fn from_preset(preset: DestinationSolariPreset) -> Self {
        let preset_digest = destination_solari_preset_digest(&preset);
        Self {
            destination: preset.destination,
            reduced_motion_locked: preset.reduced_motion_locked,
            preset,
            preset_digest,
            switch_count: 0,
        }
    }
}

/// Bevy `0.20.1` message requesting a live switch to one of the six planetary Solari presets.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SwitchPlanetarySolariPreset {
    /// Target planetary destination to activate.
    pub destination: PlanetaryDestination,
    /// When `true`, apply reduced-motion calm lock bounds to the target preset.
    pub reduced_motion_locked: bool,
}

impl SwitchPlanetarySolariPreset {
    /// Construct a switch request for `destination` without reduced-motion calm lock.
    #[must_use]
    pub const fn new(destination: PlanetaryDestination) -> Self {
        Self {
            destination,
            reduced_motion_locked: false,
        }
    }

    /// Construct a switch request for `destination` with explicit reduced-motion calm lock state.
    #[must_use]
    pub const fn with_reduced_motion(
        destination: PlanetaryDestination,
        reduced_motion_locked: bool,
    ) -> Self {
        Self {
            destination,
            reduced_motion_locked,
        }
    }
}

/// Selected live lighting backend after inspecting GPU RT capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolariFallbackMode {
    /// Upstream `bevy_solari` hardware raytraced lighting is active.
    HardwareSolari,
    /// Graceful fallback to Bevy `0.20.1` deferred/forward PBR lighting.
    DeferredPbrFallback,
}

/// Live configuration resource for [`EfSolariLivePlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolariLiveConfig {
    /// Whether spatiotemporal ReSTIR is enabled on [`SolariLighting`].
    pub restir: bool,
    /// Maximum ray bounces traced per initial path.
    pub max_bounces: u32,
    /// Direct-light samples at primary camera hit.
    pub primary_di_samples: u32,
    /// Direct-light samples at indirect bounce hits.
    pub secondary_di_samples: u32,
    /// Explicitly bypass `SolariPlugins` registration and stay on PBR fallback.
    pub force_pbr_fallback: bool,
    /// Currently configured planetary destination preset.
    pub active_destination: PlanetaryDestination,
    /// Whether reduced-motion calm lock bounds are engaged on the active preset.
    pub reduced_motion_locked: bool,
    /// Directional key light illuminance in lux derived from the active preset.
    pub key_illuminance_lux: f32,
    /// Linear RGB tint for the directional key light.
    pub key_color_rgb: [f32; 3],
    /// Linear RGB tint for [`GlobalAmbientLight`].
    pub ambient_color_rgb: [f32; 3],
    /// Brightness scalar for [`GlobalAmbientLight`].
    pub ambient_brightness: f32,
    /// Nominal exposure offset in EV derived from the active preset.
    pub exposure_ev: f32,
    /// Effective contrast multiplier (clamped under reduced-motion calm lock).
    pub contrast: f32,
    /// Maximum bloom intensity (capped at `0.15` under reduced-motion calm lock).
    pub max_bloom_intensity: f32,
    /// Maximum ambient flash/strobe frequency in Hz (`0.0` under reduced-motion calm lock).
    pub max_strobe_hz: f32,
}

impl Default for SolariLiveConfig {
    fn default() -> Self {
        let preset = destination_solari_preset(PlanetaryDestination::HertaSpaceStation);
        let derived = Self::from_planetary_preset(&preset, false);
        Self {
            restir: false,
            max_bounces: 3,
            primary_di_samples: 8,
            secondary_di_samples: 4,
            force_pbr_fallback: false,
            ..derived
        }
    }
}

impl SolariLiveConfig {
    /// Derive a [`SolariLiveConfig`] directly from a validated [`SolariPolicyConfig`].
    #[must_use]
    pub fn from_policy(policy: &SolariPolicyConfig) -> Self {
        let rt_allowed = policy.hooks.dual_tlas_enabled && policy.max_bounces > 0;
        let spp = u32::from(policy.samples_per_pixel.max(1));
        let default_preset = destination_solari_preset(PlanetaryDestination::HertaSpaceStation);
        let derived = Self::from_planetary_preset(&default_preset, !rt_allowed);
        Self {
            restir: policy.restir_policy.uses_unified_reservoir(),
            max_bounces: u32::from(policy.max_bounces),
            primary_di_samples: spp.saturating_mul(4),
            secondary_di_samples: spp.saturating_mul(2),
            force_pbr_fallback: !rt_allowed,
            ..derived
        }
    }

    /// Derive a [`SolariLiveConfig`] from a G95.4 [`DestinationSolariPreset`].
    ///
    /// Preserves explicit PBR fallback mode while translating sheen routing,
    /// VRPT weights, key/ambient lighting values, and reduced-motion bounds.
    #[must_use]
    pub fn from_planetary_preset(
        preset: &DestinationSolariPreset,
        force_pbr_fallback: bool,
    ) -> Self {
        let (primary_di_samples, secondary_di_samples, max_bounces) =
            match preset.sheen.hosiery_sheen_mode {
                HosierySheenMode::Off => (8, 4, 2),
                HosierySheenMode::AlphaMaskedSheer => (10, 5, 3),
                HosierySheenMode::SheerAndFishnetAnyHit => (12, 6, 4),
            };
        let restir = !force_pbr_fallback
            && !preset.reduced_motion_locked
            && preset.psr_hosiery_vrpt_weight >= 2.0;

        Self {
            restir,
            max_bounces,
            primary_di_samples,
            secondary_di_samples,
            force_pbr_fallback,
            active_destination: preset.destination,
            reduced_motion_locked: preset.reduced_motion_locked,
            key_illuminance_lux: preset.key_illuminance_lux,
            key_color_rgb: preset.key_sun_rgb,
            ambient_color_rgb: compute_ambient_rgb(preset),
            ambient_brightness: compute_ambient_brightness(preset),
            exposure_ev: preset.bounds.exposure_ev,
            contrast: preset.bounds.contrast,
            max_bloom_intensity: preset.bounds.max_bloom_intensity,
            max_strobe_hz: preset.bounds.max_strobe_hz,
        }
    }
}

/// Builds a calibrated Bevy [`DirectionalLight`] from a [`DestinationSolariPreset`].
///
/// Reuses [`destination_preset_to_bevy_lights`] for illuminance and shadow flags
/// and applies the preset's linear RGB key tint.
#[must_use]
pub fn build_directional_light_from_preset(preset: &DestinationSolariPreset) -> DirectionalLight {
    let (_atmosphere, _envmap, mut key_light) = destination_preset_to_bevy_lights(preset);
    key_light.color = Color::linear_rgb(
        preset.key_sun_rgb[0],
        preset.key_sun_rgb[1],
        preset.key_sun_rgb[2],
    );
    key_light
}

/// Builds a calibrated Bevy [`GlobalAmbientLight`] from a [`DestinationSolariPreset`].
#[must_use]
pub fn build_global_ambient_light_from_preset(
    preset: &DestinationSolariPreset,
) -> GlobalAmbientLight {
    let rgb = compute_ambient_rgb(preset);
    GlobalAmbientLight {
        color: Color::linear_rgb(rgb[0], rgb[1], rgb[2]),
        brightness: compute_ambient_brightness(preset),
        ..GlobalAmbientLight::default()
    }
}

/// Bevy `Update` system applying queued [`SwitchPlanetarySolariPreset`] messages to
/// [`ActivePlanetarySolariPreset`], [`SolariLiveConfig`], [`GlobalAmbientLight`],
/// and every live [`DirectionalLight`] entity.
///
/// Runs identically in both [`SolariFallbackMode::HardwareSolari`] and
/// [`SolariFallbackMode::DeferredPbrFallback`] modes.
pub fn apply_planetary_solari_preset_system(
    mut messages: MessageReader<SwitchPlanetarySolariPreset>,
    mut active_preset: ResMut<ActivePlanetarySolariPreset>,
    mut live_config: ResMut<SolariLiveConfig>,
    mut ambient_light: Option<ResMut<GlobalAmbientLight>>,
    mut directional_lights: Query<&mut DirectionalLight>,
) {
    let Some(request) = messages.read().last().copied() else {
        return;
    };

    let base = destination_solari_preset(request.destination);
    let preset = if request.reduced_motion_locked {
        apply_reduced_motion_calm_lock(&base)
    } else {
        base
    };

    let next_config =
        SolariLiveConfig::from_planetary_preset(&preset, live_config.force_pbr_fallback);
    let next_directional = build_directional_light_from_preset(&preset);
    let next_ambient = build_global_ambient_light_from_preset(&preset);

    for mut light in &mut directional_lights {
        light.color = next_directional.color;
        light.illuminance = next_directional.illuminance;
        light.shadow_maps_enabled = next_directional.shadow_maps_enabled;
        light.contact_shadows_enabled = next_directional.contact_shadows_enabled;
    }

    if let Some(ref mut ambient) = ambient_light {
        ambient.color = next_ambient.color;
        ambient.brightness = next_ambient.brightness;
    }

    *live_config = next_config;
    active_preset.destination = preset.destination;
    active_preset.reduced_motion_locked = preset.reduced_motion_locked;
    active_preset.preset_digest = destination_solari_preset_digest(&preset);
    active_preset.preset = preset;
    active_preset.switch_count = active_preset.switch_count.saturating_add(1);
}

/// GPU capability probe snapshot recorded during [`EfSolariLivePlugin`] initialization.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolariCapabilityReport {
    /// Whether the active `RenderDevice` exposed every feature required by `SolariPlugins`.
    pub hardware_rt_supported: bool,
    /// Whether upstream `SolariPlugins` was registered into the Bevy `App`.
    pub solari_plugins_active: bool,
    /// Debug names of any missing `WgpuFeatures` preventing hardware RT.
    pub missing_wgpu_features: Vec<String>,
    /// Active lighting mode (`HardwareSolari` or `DeferredPbrFallback`).
    pub fallback_mode: SolariFallbackMode,
}

impl Default for SolariCapabilityReport {
    fn default() -> Self {
        Self {
            hardware_rt_supported: false,
            solari_plugins_active: false,
            missing_wgpu_features: Vec::new(),
            fallback_mode: SolariFallbackMode::DeferredPbrFallback,
        }
    }
}

/// Returns the exact upstream [`WgpuFeatures`] required by [`SolariPlugins`].
#[must_use]
pub fn required_solari_wgpu_features() -> WgpuFeatures {
    SolariPlugins::required_wgpu_features()
}

/// Evaluates whether a given [`WgpuFeatures`] bitset satisfies `SolariPlugins`.
#[must_use]
pub fn inspect_solari_wgpu_support(
    available: WgpuFeatures,
    force_pbr_fallback: bool,
) -> SolariCapabilityReport {
    let required = required_solari_wgpu_features();
    let missing = required.difference(available);
    let hardware_rt_supported = missing.is_empty();
    let use_solari = hardware_rt_supported && !force_pbr_fallback;

    let missing_wgpu_features = if missing.is_empty() {
        Vec::new()
    } else {
        missing
            .iter_names()
            .map(|(name, _)| name.to_owned())
            .collect()
    };

    SolariCapabilityReport {
        hardware_rt_supported,
        solari_plugins_active: use_solari,
        missing_wgpu_features,
        fallback_mode: if use_solari {
            SolariFallbackMode::HardwareSolari
        } else {
            SolariFallbackMode::DeferredPbrFallback
        },
    }
}

/// Real Bevy `0.20.1` plugin registering upstream [`SolariPlugins`] when `RenderApp` is
/// present and hardware ray-query features are enabled, with clean PBR fallback otherwise.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EfSolariLivePlugin {
    /// Policy-derived Solari runtime settings.
    pub config: SolariLiveConfig,
}

impl EfSolariLivePlugin {
    /// Construct a live plugin configured from a [`SolariPolicyConfig`].
    #[must_use]
    pub fn from_policy(policy: &SolariPolicyConfig) -> Self {
        Self {
            config: SolariLiveConfig::from_policy(policy),
        }
    }

    /// Construct a live plugin initialized to one of the six planetary destination presets.
    #[must_use]
    pub fn from_planetary_preset(
        destination: PlanetaryDestination,
        reduced_motion_locked: bool,
    ) -> Self {
        let base = destination_solari_preset(destination);
        let preset = if reduced_motion_locked {
            apply_reduced_motion_calm_lock(&base)
        } else {
            base
        };
        Self {
            config: SolariLiveConfig::from_planetary_preset(&preset, false),
        }
    }
}

impl Plugin for EfSolariLivePlugin {
    fn build(&self, app: &mut App) {
        let initial_active = ActivePlanetarySolariPreset::from_destination(
            self.config.active_destination,
            self.config.reduced_motion_locked,
        );
        let initial_ambient = build_global_ambient_light_from_preset(&initial_active.preset);

        app.insert_resource(self.config.clone())
            .insert_resource(SolariCapabilityReport::default())
            .insert_resource(initial_active)
            .add_message::<SwitchPlanetarySolariPreset>()
            .add_systems(Update, apply_planetary_solari_preset_system);

        if !app.world().contains_resource::<GlobalAmbientLight>() {
            app.insert_resource(initial_ambient);
        }

        if self.config.force_pbr_fallback {
            return;
        }

        // Upstream `RaytracingScenePlugin::finish` accesses `RenderApp` directly; guard
        // registration so headless CI apps without a `RenderApp` sub-app never panic.
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(SolariPlugins);
        }
    }

    fn finish(&self, app: &mut App) {
        let report = match app
            .get_sub_app(RenderApp)
            .and_then(|sub| sub.world().get_resource::<RenderDevice>())
        {
            Some(render_device) => inspect_solari_wgpu_support(
                render_device.features(),
                self.config.force_pbr_fallback,
            ),
            None => SolariCapabilityReport {
                hardware_rt_supported: false,
                solari_plugins_active: false,
                missing_wgpu_features: vec!["RenderDeviceUnavailable".to_owned()],
                fallback_mode: SolariFallbackMode::DeferredPbrFallback,
            },
        };
        app.insert_resource(report);
    }
}

/// Maps a validated [`SolariPolicyConfig`] onto Bevy's real [`SolariLighting`] camera component.
#[must_use]
pub fn build_solari_lighting_component(policy: &SolariPolicyConfig) -> SolariLighting {
    let live = SolariLiveConfig::from_policy(policy);
    SolariLighting {
        restir: live.restir,
        max_bounces: live.max_bounces,
        primary_di_samples: live.primary_di_samples,
        secondary_di_samples: live.secondary_di_samples,
        ..SolariLighting::default()
    }
}

/// Builds the complete camera component tuple required by upstream `bevy_solari`:
/// `SolariLighting`, `CameraMainTextureUsages` with `STORAGE_BINDING`, and `Msaa::Off`.
#[must_use]
pub fn prepare_solari_camera_components(
    policy: &SolariPolicyConfig,
) -> (SolariLighting, CameraMainTextureUsages, Msaa) {
    (
        build_solari_lighting_component(policy),
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        Msaa::Off,
    )
}

/// Verifies a [`Mesh`] satisfies upstream `bevy_solari` BLAS requirements:
/// `enable_raytracing == true`, `TriangleList`, `{POSITION, NORMAL, UV_0, TANGENT}`,
/// and `Indices::U32`.
#[must_use]
pub fn is_mesh_solari_raytracing_ready(mesh: &Mesh) -> bool {
    let triangle_list = mesh.primitive_topology() == PrimitiveTopology::TriangleList;
    let vertex_attributes = mesh
        .attributes()
        .map(|(attribute, _)| (attribute.id, attribute.format))
        .eq([
            (Mesh::ATTRIBUTE_POSITION.id, Mesh::ATTRIBUTE_POSITION.format),
            (Mesh::ATTRIBUTE_NORMAL.id, Mesh::ATTRIBUTE_NORMAL.format),
            (Mesh::ATTRIBUTE_UV_0.id, Mesh::ATTRIBUTE_UV_0.format),
            (Mesh::ATTRIBUTE_TANGENT.id, Mesh::ATTRIBUTE_TANGENT.format),
        ]);
    let indexed_32 = matches!(mesh.indices(), Some(Indices::U32(..)));
    mesh.enable_raytracing && triangle_list && vertex_attributes && indexed_32
}

/// Spawns a PBR mesh entity and optionally attaches upstream [`RaytracingMesh3d`] when
/// hardware ray tracing is enabled for that entity.
pub fn spawn_raytracing_mesh_3d(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    transform: Transform,
    attach_raytracing: bool,
) -> Entity {
    let mut entity = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material), transform));
    if attach_raytracing {
        entity.insert(RaytracingMesh3d(mesh));
    }
    entity.id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::policy_for_platform;
    use ef_render_viewport_plan::PlatformRenderTarget;

    #[test]
    fn capability_check_falls_back_cleanly_without_rt_features() {
        let report = inspect_solari_wgpu_support(WgpuFeatures::empty(), false);
        assert!(!report.hardware_rt_supported);
        assert!(!report.solari_plugins_active);
        assert_eq!(
            report.fallback_mode,
            SolariFallbackMode::DeferredPbrFallback
        );
        assert!(!report.missing_wgpu_features.is_empty());
    }

    #[test]
    fn capability_check_activates_solari_when_all_features_present() {
        let required = required_solari_wgpu_features();
        let report = inspect_solari_wgpu_support(required, false);
        assert!(report.hardware_rt_supported);
        assert!(report.solari_plugins_active);
        assert_eq!(report.fallback_mode, SolariFallbackMode::HardwareSolari);
        assert!(report.missing_wgpu_features.is_empty());
    }

    #[test]
    fn policy_maps_to_real_solari_lighting_component() {
        let policy = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 128);
        let (lighting, usages, msaa) = prepare_solari_camera_components(&policy);
        assert!(lighting.restir);
        assert_eq!(lighting.max_bounces, u32::from(policy.max_bounces));
        assert!(usages.0.contains(TextureUsages::STORAGE_BINDING));
        assert_eq!(msaa, Msaa::Off);
    }

    #[test]
    fn headless_app_without_render_app_falls_back_without_panic() {
        let mut app = App::new();
        app.add_plugins(EfSolariLivePlugin::default());
        app.finish();
        let report = app.world().resource::<SolariCapabilityReport>();
        assert!(!report.solari_plugins_active);
        assert_eq!(
            report.fallback_mode,
            SolariFallbackMode::DeferredPbrFallback
        );
    }
}
