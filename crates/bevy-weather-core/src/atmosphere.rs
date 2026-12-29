//! Native Bevy `0.20.1` atmospheric fog and directional-light synchronization.
//!
//! All helpers operate purely on component structs (`VolumetricFog`, `FogVolume`,
//! `VolumetricLight`, `DistanceFog`, `DirectionalLight`) without requiring a GPU
//! or `RenderPlugin`, making them safe to run under `MinimalPlugins`.

#[cfg(feature = "bevy-plugin")]
use bevy::color::Color;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::component::Component;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::query::With;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::resource::Resource;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::system::{Query, Res, ResMut};
#[cfg(feature = "bevy-plugin")]
use bevy::light::{DirectionalLight, FogVolume, VolumetricFog, VolumetricLight};
#[cfg(feature = "bevy-plugin")]
use bevy::pbr::{DistanceFog, FogFalloff};
use serde::{Deserialize, Serialize};

#[cfg(feature = "bevy-plugin")]
use crate::lightning::LightningSystemState;
#[cfg(feature = "bevy-plugin")]
use crate::state::WeatherDirector;
use crate::state::{WeatherParameters, clamp_finite};

/// Marker component identifying the primary sun/moon [`DirectionalLight`] driven by weather.
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WeatherSunLight;

/// Marker component identifying a camera carrying [`DistanceFog`] and/or [`VolumetricFog`].
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WeatherFogCamera;

/// Marker component identifying a [`FogVolume`] entity modulated by weather density.
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WeatherFogVolumeTag;

/// Bitmask selecting which native Bevy `0.20.1` components are synchronized each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AtmosphereSyncMask(pub u8);

impl AtmosphereSyncMask {
    /// Sync tagged [`DirectionalLight`] components.
    pub const DIRECTIONAL_LIGHT: u8 = 1 << 0;
    /// Sync tagged [`DistanceFog`] components.
    pub const DISTANCE_FOG: u8 = 1 << 1;
    /// Sync tagged [`VolumetricFog`] components.
    pub const VOLUMETRIC_FOG: u8 = 1 << 2;
    /// Sync tagged [`FogVolume`] components.
    pub const FOG_VOLUME: u8 = 1 << 3;
    /// Enable all supported light and fog sync targets.
    pub const ALL: Self = Self(
        Self::DIRECTIONAL_LIGHT | Self::DISTANCE_FOG | Self::VOLUMETRIC_FOG | Self::FOG_VOLUME,
    );

    /// Returns `true` when `flag` is enabled.
    #[must_use]
    pub const fn contains(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    /// Returns a mask with `flag` enabled or cleared.
    #[must_use]
    pub const fn with_flag(self, flag: u8, enabled: bool) -> Self {
        if enabled {
            Self(self.0 | flag)
        } else {
            Self(self.0 & !flag)
        }
    }
}

impl Default for AtmosphereSyncMask {
    fn default() -> Self {
        Self::ALL
    }
}

/// Configuration controlling how [`WeatherParameters`] map onto Bevy light and fog structs.
#[cfg_attr(feature = "bevy-plugin", derive(Resource))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AtmosphereSyncConfig {
    /// Multiplier applied to [`WeatherParameters::ambient_lux`] for directional illuminance.
    pub sun_intensity_scale: f32,
    /// Upper clamp for lightning flash lux contribution added to sun illuminance.
    pub max_flash_lux: f32,
    /// Raymarching step count written into synced [`VolumetricFog`] components.
    pub volumetric_step_count: u32,
    /// Baseline scattering asymmetry for synced [`FogVolume`] components.
    pub scattering_asymmetry: f32,
    /// Bitmask controlling which native Bevy components are updated.
    pub sync_mask: AtmosphereSyncMask,
}

impl Default for AtmosphereSyncConfig {
    fn default() -> Self {
        Self {
            sun_intensity_scale: 1.0,
            max_flash_lux: 24_000.0,
            volumetric_step_count: 64,
            scattering_asymmetry: 0.65,
            sync_mask: AtmosphereSyncMask::ALL,
        }
    }
}

/// Headless-readable snapshot of the most recently synced atmospheric values.
#[cfg_attr(feature = "bevy-plugin", derive(Resource))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AtmosphereSnapshot {
    /// Effective directional sun/sky illuminance in lux (including lightning flash boost).
    pub directional_illuminance_lux: f32,
    /// Effective linear RGB fog color.
    pub fog_color_rgb: [f32; 3],
    /// Effective exponential distance-fog density.
    pub fog_density: f32,
    /// Effective fog volume density factor.
    pub fog_volume_density: f32,
    /// Effective volumetric ambient intensity.
    pub volumetric_ambient_intensity: f32,
    /// Effective lightning flash contribution in lux.
    pub flash_lux: f32,
    /// Whether the synced directional light carried a [`VolumetricLight`] marker.
    pub volumetric_light_attached: bool,
}

impl Default for AtmosphereSnapshot {
    fn default() -> Self {
        Self::from_weather(
            &WeatherParameters::default(),
            0.0,
            &AtmosphereSyncConfig::default(),
        )
    }
}

impl AtmosphereSnapshot {
    /// Evaluates an atmosphere snapshot directly from weather parameters and lightning flash lux.
    #[must_use]
    pub fn from_weather(
        params: &WeatherParameters,
        flash_lux: f32,
        cfg: &AtmosphereSyncConfig,
    ) -> Self {
        let p = params.sanitized();
        let safe_flash = clamp_finite(
            flash_lux,
            0.0,
            clamp_finite(cfg.max_flash_lux, 0.0, 200_000.0),
        );
        let fog_color_rgb = compute_fog_color(&p, safe_flash);
        let directional_illuminance_lux = compute_sun_illuminance(&p, safe_flash, cfg);
        let volumetric_ambient_intensity = compute_volumetric_ambient_intensity(&p, safe_flash);
        let fog_volume_density = (p.fog_density * 8.0).clamp(0.0, 2.0);
        Self {
            directional_illuminance_lux,
            fog_color_rgb,
            fog_density: p.fog_density,
            fog_volume_density,
            volumetric_ambient_intensity,
            flash_lux: safe_flash,
            volumetric_light_attached: false,
        }
    }
}

/// Computes linear RGB fog color from sun color, cloud overcast, and lightning flash boost.
#[must_use]
pub fn compute_fog_color(params: &WeatherParameters, flash_lux: f32) -> [f32; 3] {
    let p = params.sanitized();
    let flash_boost = (clamp_finite(flash_lux, 0.0, 50_000.0) / 30_000.0).clamp(0.0, 0.45);
    let overcast_dim = 1.0 - 0.35 * p.cloud_coverage;
    [
        (p.sun_color_rgb[0] * overcast_dim + flash_boost * 0.88).clamp(0.0, 1.0),
        (p.sun_color_rgb[1] * overcast_dim + flash_boost * 0.93).clamp(0.0, 1.0),
        (p.sun_color_rgb[2] * overcast_dim + flash_boost).clamp(0.0, 1.0),
    ]
}

/// Computes effective directional light illuminance including flash boost.
#[must_use]
pub fn compute_sun_illuminance(
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) -> f32 {
    let p = params.sanitized();
    let scale = clamp_finite(cfg.sun_intensity_scale, 0.0, 10.0);
    let max_flash = clamp_finite(cfg.max_flash_lux, 0.0, 200_000.0);
    let flash = clamp_finite(flash_lux, 0.0, max_flash);
    (p.ambient_lux * scale + flash).max(0.0)
}

/// Computes volumetric ambient intensity scaled by lux and flash contribution.
#[must_use]
pub fn compute_volumetric_ambient_intensity(params: &WeatherParameters, flash_lux: f32) -> f32 {
    let p = params.sanitized();
    let base = (p.ambient_lux / 12_000.0).clamp(0.02, 1.25);
    let flash = (clamp_finite(flash_lux, 0.0, 50_000.0) / 20_000.0).clamp(0.0, 0.8);
    (base * 0.25 + flash * 0.35).clamp(0.01, 2.0)
}

/// Builds a native Bevy `0.20.1` [`DistanceFog`] configured from `params`.
#[cfg(feature = "bevy-plugin")]
#[must_use]
pub fn build_distance_fog(params: &WeatherParameters, flash_lux: f32) -> DistanceFog {
    let p = params.sanitized();
    let rgb = compute_fog_color(&p, flash_lux);
    DistanceFog {
        color: Color::linear_rgb(rgb[0], rgb[1], rgb[2]),
        directional_light_color: Color::linear_rgba(
            p.sun_color_rgb[0],
            p.sun_color_rgb[1],
            p.sun_color_rgb[2],
            0.5,
        ),
        directional_light_exponent: 12.0 + 18.0 * (1.0 - p.cloud_coverage),
        falloff: FogFalloff::Exponential {
            density: p.fog_density,
        },
    }
}

/// Builds a native Bevy `0.20.1` [`VolumetricFog`] configured from `params`.
#[cfg(feature = "bevy-plugin")]
#[must_use]
pub fn build_volumetric_fog(
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) -> VolumetricFog {
    let p = params.sanitized();
    let rgb = compute_fog_color(&p, flash_lux);
    VolumetricFog {
        ambient_color: Color::linear_rgb(rgb[0], rgb[1], rgb[2]),
        ambient_intensity: compute_volumetric_ambient_intensity(&p, flash_lux),
        jitter: if p.fog_density > 0.01 { 0.35 } else { 0.15 },
        step_count: cfg.volumetric_step_count.clamp(16, 128),
    }
}

/// Builds a native Bevy `0.20.1` [`FogVolume`] configured from `params`.
#[cfg(feature = "bevy-plugin")]
#[must_use]
pub fn build_fog_volume(
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) -> FogVolume {
    let p = params.sanitized();
    let rgb = compute_fog_color(&p, flash_lux);
    let density_factor = (p.fog_density * 8.0).clamp(0.0, 2.0);
    let absorption = (0.18 + 0.32 * p.ash_intensity + 0.12 * p.rain_intensity).clamp(0.05, 0.9);
    let scattering = (0.28 + 0.42 * p.snow_intensity + 0.20 * p.cloud_coverage).clamp(0.05, 0.95);
    FogVolume {
        fog_color: Color::linear_rgb(rgb[0], rgb[1], rgb[2]),
        density_factor,
        absorption,
        scattering,
        scattering_asymmetry: clamp_finite(cfg.scattering_asymmetry, -0.95, 0.95),
        light_tint: Color::linear_rgb(p.sun_color_rgb[0], p.sun_color_rgb[1], p.sun_color_rgb[2]),
        light_intensity: (p.ambient_lux / 8_000.0).clamp(0.15, 2.0),
        ..FogVolume::default()
    }
}

/// Updates an existing [`DirectionalLight`] in place.
#[cfg(feature = "bevy-plugin")]
pub fn sync_directional_light_component(
    light: &mut DirectionalLight,
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) {
    let p = params.sanitized();
    light.color = Color::linear_rgb(p.sun_color_rgb[0], p.sun_color_rgb[1], p.sun_color_rgb[2]);
    light.illuminance = compute_sun_illuminance(&p, flash_lux, cfg);
}

/// Updates an existing [`DistanceFog`] in place.
#[cfg(feature = "bevy-plugin")]
pub fn sync_distance_fog_component(
    fog: &mut DistanceFog,
    params: &WeatherParameters,
    flash_lux: f32,
) {
    *fog = build_distance_fog(params, flash_lux);
}

/// Updates an existing [`VolumetricFog`] in place.
#[cfg(feature = "bevy-plugin")]
pub fn sync_volumetric_fog_component(
    fog: &mut VolumetricFog,
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) {
    *fog = build_volumetric_fog(params, flash_lux, cfg);
}

/// Updates an existing [`FogVolume`] in place.
#[cfg(feature = "bevy-plugin")]
pub fn sync_fog_volume_component(
    volume: &mut FogVolume,
    params: &WeatherParameters,
    flash_lux: f32,
    cfg: &AtmosphereSyncConfig,
) {
    let built = build_fog_volume(params, flash_lux, cfg);
    volume.fog_color = built.fog_color;
    volume.density_factor = built.density_factor;
    volume.absorption = built.absorption;
    volume.scattering = built.scattering;
    volume.scattering_asymmetry = built.scattering_asymmetry;
    volume.light_tint = built.light_tint;
    volume.light_intensity = built.light_intensity;
}

/// Headless-safe ECS system syncing [`WeatherDirector`] and [`LightningSystemState`]
/// onto [`AtmosphereSnapshot`] and any tagged Bevy light/fog components present.
#[cfg(feature = "bevy-plugin")]
pub fn sync_atmosphere_system(
    director: Res<WeatherDirector>,
    lightning: Res<LightningSystemState>,
    cfg: Res<AtmosphereSyncConfig>,
    mut snapshot: ResMut<AtmosphereSnapshot>,
    mut suns: Query<(&mut DirectionalLight, Option<&VolumetricLight>), With<WeatherSunLight>>,
    mut fog_cameras: Query<
        (Option<&mut DistanceFog>, Option<&mut VolumetricFog>),
        With<WeatherFogCamera>,
    >,
    mut fog_volumes: Query<&mut FogVolume, With<WeatherFogVolumeTag>>,
) {
    let params = &director.current;
    let flash_lux = lightning.last_flash.flash_lux;
    let mut next_snapshot = AtmosphereSnapshot::from_weather(params, flash_lux, &cfg);

    if cfg
        .sync_mask
        .contains(AtmosphereSyncMask::DIRECTIONAL_LIGHT)
    {
        for (mut light, vol_marker) in &mut suns {
            sync_directional_light_component(&mut light, params, flash_lux, &cfg);
            if vol_marker.is_some() {
                next_snapshot.volumetric_light_attached = true;
            }
        }
    }

    let want_dist = cfg.sync_mask.contains(AtmosphereSyncMask::DISTANCE_FOG);
    let want_vol = cfg.sync_mask.contains(AtmosphereSyncMask::VOLUMETRIC_FOG);
    if want_dist || want_vol {
        for (dist_fog, vol_fog) in &mut fog_cameras {
            if want_dist && let Some(mut fog) = dist_fog {
                sync_distance_fog_component(&mut fog, params, flash_lux);
            }
            if want_vol && let Some(mut fog) = vol_fog {
                sync_volumetric_fog_component(&mut fog, params, flash_lux, &cfg);
            }
        }
    }

    if cfg.sync_mask.contains(AtmosphereSyncMask::FOG_VOLUME) {
        for mut volume in &mut fog_volumes {
            sync_fog_volume_component(&mut volume, params, flash_lux, &cfg);
        }
    }

    *snapshot = next_snapshot;
}
