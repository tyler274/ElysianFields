//! Bevy `0.20.1` bridge wiring live [`WeatherDirector`] (8 presets) and
//! `PendingThunderQueue` / `LightningSystemState` telemetry into the Tabletop top HUD bar
//! and (under `feature = "native-window"`) into `ef_bevy_table_3d::TabletopWeatherGemState`.
//!
//! Enforces strict reduced-motion safety: whenever reduced motion is active,
//! `lightning_flash` is clamped to `0.0` on both the HUD state and 3D tabletop gem state.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy_weather_core::{LightningSystemState, WeatherDirector, WeatherPreset};
use ef_raytraced_audio_bevy::PendingThunderQueue;

use crate::g115_unified_mount::G115UnifiedGuiState;
use crate::kinetic_stage::ReducedMotion;

/// Maximum thunder delay displayed in the Tabletop HUD readout (milliseconds).
pub const G144_MAX_THUNDER_DELAY_MS: u32 = 60_000;

/// Quick-select weather presets exposed in the Audio Mixer / Atmosphere strip.
pub const QUICK_WEATHER_PRESETS: [WeatherPreset; 3] = [
    WeatherPreset::Clear,
    WeatherPreset::Drizzle,
    WeatherPreset::Thunderstorm,
];

/// Canonical thunder distance stepper presets in meters (`0s`, `1s`, `3s`, `10s` @ `343 m/s`).
pub const THUNDER_DISTANCE_PRESETS_M: [u32; 4] = [0, 343, 1_029, 3_430];

/// Converts a bounded thunder distance in meters into rounded milliseconds at `343 m/s`.
#[must_use]
pub fn thunder_distance_m_to_delay_ms(distance_m: u32) -> u32 {
    let clamped = distance_m.min(3_430);
    let ms = ((clamped as f32 / bevy_weather_core::SPEED_OF_SOUND_MPS) * 1_000.0).round();
    if ms.is_finite() && ms >= 0.0 {
        (ms as u32).min(G144_MAX_THUNDER_DELAY_MS)
    } else {
        0
    }
}

/// Ordered system sets executed by [`G144WeatherHudBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G144WeatherHudSystems {
    /// Synchronizes live `WeatherDirector`, lightning/thunder telemetry, reduced-motion
    /// clamping, and optional `TabletopWeatherGemState` before the UI tree rebuilds.
    SyncWeatherHud,
}

/// Advances deterministically through all 8 [`WeatherPreset::ALL`] entries with wraparound.
#[must_use]
pub fn next_weather_preset(current: WeatherPreset) -> WeatherPreset {
    let idx = WeatherPreset::ALL
        .iter()
        .position(|p| *p == current)
        .unwrap_or(0);
    WeatherPreset::ALL[(idx + 1) % WeatherPreset::ALL.len()]
}

/// Sanitizes a floating-point intensity into finite `[0.0, 1.0]`.
#[must_use]
pub fn sanitize_unit_f32(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Formats the compact pure-ASCII Tabletop weather HUD readout.
///
/// Example: `Wx: Clear | Thunder: 0ms`.
#[must_use]
pub fn format_weather_hud_readout(preset: WeatherPreset, thunder_delay_ms: u32) -> String {
    let clamped_ms = thunder_delay_ms.min(G144_MAX_THUNDER_DELAY_MS);
    format!("Wx: {} | Thunder: {clamped_ms}ms", preset.name())
}

fn hash_bytes(state: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

fn compute_weather_hud_digest(
    active_preset: WeatherPreset,
    rain_intensity: f32,
    wetness_target: f32,
    lightning_flash: f32,
    thunder_delay_ms: u32,
    reduced_motion: bool,
) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325_u64;
    hash_bytes(&mut h, active_preset.name().as_bytes());
    hash_bytes(&mut h, &rain_intensity.to_bits().to_le_bytes());
    hash_bytes(&mut h, &wetness_target.to_bits().to_le_bytes());
    hash_bytes(&mut h, &lightning_flash.to_bits().to_le_bytes());
    hash_bytes(&mut h, &thunder_delay_ms.to_le_bytes());
    hash_bytes(&mut h, &[u8::from(reduced_motion)]);
    h
}

/// Live ECS resource backing the Tabletop top-bar weather cycle pill and atmosphere readout.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct G144WeatherHudState {
    /// Active weather preset mirrored from [`WeatherDirector`].
    pub active_preset: WeatherPreset,
    /// Instantaneous sanitized rainfall intensity in `[0.0, 1.0]`.
    pub rain_intensity: f32,
    /// Target surface wetness in `[0.0, 1.0]`.
    pub wetness_target: f32,
    /// Effective lightning flash intensity in `[0.0, 1.0]` (`0.0` when `reduced_motion` is ON).
    pub lightning_flash: f32,
    /// Soonest in-flight thunder delay in milliseconds (`0..=60_000`).
    pub thunder_delay_ms: u32,
    /// Optional user-selected thunder preview distance in meters (`0..=3430`).
    pub preview_thunder_distance_m: Option<u32>,
    /// Effective reduced-motion flag controlling flash suppression.
    pub reduced_motion: bool,
    /// Pure-ASCII HUD readout string (`Wx: <Preset> | Thunder: <ms>ms`).
    pub hud_readout_ascii: String,
    /// Total user-triggered weather cycles performed.
    pub cycle_count: u64,
    /// Total sync ticks processed.
    pub observed_ticks: u64,
    /// Deterministic 64-bit snapshot digest for UI dirty tracking and QA checks.
    pub snapshot_digest: u64,
}

impl Default for G144WeatherHudState {
    fn default() -> Self {
        let mut state = Self {
            active_preset: WeatherPreset::Clear,
            rain_intensity: 0.0,
            wetness_target: 0.0,
            lightning_flash: 0.0,
            thunder_delay_ms: 0,
            preview_thunder_distance_m: None,
            reduced_motion: false,
            hud_readout_ascii: String::new(),
            cycle_count: 0,
            observed_ticks: 0,
            snapshot_digest: 0,
        };
        state.refresh_derived();
        state
    }
}

impl G144WeatherHudState {
    /// Recomputes sanitized bounds, reduced-motion flash suppression, ASCII readout, and digest.
    pub fn refresh_derived(&mut self) {
        self.rain_intensity = sanitize_unit_f32(self.rain_intensity);
        self.wetness_target = sanitize_unit_f32(self.wetness_target);
        self.lightning_flash = if self.reduced_motion {
            0.0
        } else {
            sanitize_unit_f32(self.lightning_flash)
        };
        self.thunder_delay_ms = self.thunder_delay_ms.min(G144_MAX_THUNDER_DELAY_MS);
        self.hud_readout_ascii =
            format_weather_hud_readout(self.active_preset, self.thunder_delay_ms);
        self.snapshot_digest = compute_weather_hud_digest(
            self.active_preset,
            self.rain_intensity,
            self.wetness_target,
            self.lightning_flash,
            self.thunder_delay_ms,
            self.reduced_motion,
        );
    }

    /// Sets an explicit weather preset, snapping `director` if present.
    pub fn set_preset(&mut self, preset: WeatherPreset, director: Option<&mut WeatherDirector>) {
        let params = preset.target_parameters();
        if let Some(d) = director {
            d.snap_to_preset(preset);
        }
        self.active_preset = preset;
        self.rain_intensity = params.rain_intensity;
        self.wetness_target = params.wetness_target;
        if self.reduced_motion || !preset.has_lightning() {
            self.lightning_flash = 0.0;
        }
        self.cycle_count = self.cycle_count.saturating_add(1);
        self.refresh_derived();
    }

    /// Sets an explicit preview thunder distance in meters and recomputes delay @ `343 m/s`.
    pub fn set_preview_thunder_distance_m(&mut self, distance_m: Option<u32>) {
        self.preview_thunder_distance_m = distance_m.map(|d| d.min(3_430));
        self.thunder_delay_ms = self
            .preview_thunder_distance_m
            .map_or(0, thunder_distance_m_to_delay_ms);
        self.refresh_derived();
    }

    /// Advances to the next preset across [`WeatherPreset::ALL`], snapping `director` if present.
    pub fn cycle_next_preset(&mut self, director: Option<&mut WeatherDirector>) -> WeatherPreset {
        let base = director
            .as_ref()
            .map_or(self.active_preset, |d| d.active_preset);
        let next = next_weather_preset(base);
        self.set_preset(next, director);
        next
    }
}

fn soonest_thunder_delay_ms(queue: &PendingThunderQueue) -> u32 {
    let mut best_s: Option<f32> = None;
    for entry in &queue.entries {
        if entry.remaining_s.is_finite() && entry.remaining_s > 0.0 {
            best_s = Some(best_s.map_or(entry.remaining_s, |cur| cur.min(entry.remaining_s)));
        }
    }
    match best_s {
        Some(secs) => {
            let ms = (secs * 1_000.0).round();
            if ms.is_finite() && ms >= 0.0 {
                (ms as u32).min(G144_MAX_THUNDER_DELAY_MS)
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Synchronizes [`G144WeatherHudState`] (and `TabletopWeatherGemState` under `native-window`)
/// from live [`WeatherDirector`], [`LightningSystemState`], [`PendingThunderQueue`], and
/// reduced-motion state.
#[allow(clippy::too_many_arguments)]
pub fn sync_g144_weather_hud_system(
    weather: Option<Res<WeatherDirector>>,
    lightning: Option<Res<LightningSystemState>>,
    thunder_queue: Option<Res<PendingThunderQueue>>,
    reduced_motion: Option<Res<ReducedMotion>>,
    unified: Option<Res<G115UnifiedGuiState>>,
    mut hud_state: ResMut<G144WeatherHudState>,
    #[cfg(feature = "native-window")] mut tabletop_gem: Option<
        ResMut<ef_bevy_table_3d::TabletopWeatherGemState>,
    >,
) {
    let effective_rm =
        reduced_motion.is_some_and(|r| r.enabled) || unified.is_some_and(|u| u.last_reduced_motion);

    if let Some(director) = weather.as_deref() {
        hud_state.active_preset = director.active_preset;
        hud_state.rain_intensity = sanitize_unit_f32(director.current.rain_intensity);
        hud_state.wetness_target = sanitize_unit_f32(director.current.wetness_target);
    }

    let queued_delay_ms = thunder_queue.as_deref().map_or(0, soonest_thunder_delay_ms);
    hud_state.thunder_delay_ms = if queued_delay_ms > 0 {
        queued_delay_ms
    } else if let Some(preview_m) = hud_state.preview_thunder_distance_m {
        thunder_distance_m_to_delay_ms(preview_m)
    } else {
        0
    };
    hud_state.reduced_motion = effective_rm;
    hud_state.lightning_flash = if effective_rm {
        0.0
    } else {
        lightning.as_deref().map_or(0.0, |l| {
            sanitize_unit_f32(l.last_flash.normalized_intensity)
        })
    };
    hud_state.observed_ticks = hud_state.observed_ticks.saturating_add(1);
    hud_state.refresh_derived();

    #[cfg(feature = "native-window")]
    if let Some(gem) = tabletop_gem.as_deref_mut() {
        gem.rain_intensity = hud_state.rain_intensity;
        gem.storm_wetness = hud_state.wetness_target;
        gem.thunder_delay_ms = hud_state.thunder_delay_ms as f32;
        gem.lightning_flash = if effective_rm {
            0.0
        } else {
            hud_state.lightning_flash
        };
        gem.reduced_motion = effective_rm;
    }
}

/// Bevy `0.20.1` plugin mounting [`G144WeatherHudState`] and [`sync_g144_weather_hud_system`].
#[derive(Debug, Default, Clone, Copy)]
pub struct G144WeatherHudBridgePlugin;

impl Plugin for G144WeatherHudBridgePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<G144WeatherHudState>().add_systems(
            Update,
            sync_g144_weather_hud_system.in_set(G144WeatherHudSystems::SyncWeatherHud),
        );
    }
}
