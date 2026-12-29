//! Pure-Rust weather and intaglio gem-foil VFX descriptor bridge mapping storm
//! wetness, thunder delay, lightning flash, and gem optical scores into strictly
//! bounded, non-finite-safe, reduced-motion-compliant VFX descriptors.

use serde::{Deserialize, Serialize};

/// Maximum thunder speed-of-sound propagation delay tracked in milliseconds.
pub const MAX_THUNDER_DELAY_MS: f32 = 60_000.0;

/// Maximum lightning flash intensity permitted when `reduced_motion` is active.
pub const MAX_REDUCED_MOTION_FLASH: f32 = 0.15;

/// Maximum normalized rain streak density when `reduced_motion` is active.
pub const MAX_REDUCED_MOTION_RAIN_DENSITY: f32 = 0.25;

/// Maximum normalized gem optical score in basis points (`100.00%`).
pub const WEATHER_GEM_SCORE_MAX_BPS: u16 = 10_000;

/// Maximum integer craftsmanship tier rank (`0..=4`).
pub const WEATHER_GEM_MAX_TIER_RANK: u8 = 4;

/// Maximum rivulet scroll speed multiplier in normal motion mode.
pub const MAX_RIVULET_SCROLL_SPEED: f32 = 2.0;

/// Half-attenuation distance delay in milliseconds for thunder flash/rumble falloff.
const THUNDER_HALF_DELAY_MS: f32 = 6_000.0;

/// Input state for computing a deterministic weather + gem-foil VFX descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherGemVfxInput {
    /// Instantaneous rainfall intensity (`0.0..=1.0`).
    pub rain_intensity: f32,
    /// Accumulated surface storm wetness (`0.0..=1.0`).
    pub storm_wetness: f32,
    /// Acoustic speed-of-sound delay since lightning strike (`0.0..=60_000.0` ms).
    pub thunder_delay_ms: f32,
    /// Raw lightning flash pulse (`0.0..=1.0`).
    pub lightning_flash: f32,
    /// Normalized GemCAD / intaglio optical score (`0..=10_000` bps).
    pub gem_optical_score_bps: u16,
    /// Ordered craftsmanship tier rank (`0..=4`).
    pub gem_quality_rank: u8,
    /// `true` for reverse-pavilion intaglio carvings viewed through the crown.
    pub is_reverse_intaglio: bool,
    /// When `true`, caps flash intensity, halts scroll animation, and reduces density.
    pub reduced_motion: bool,
}

impl Default for WeatherGemVfxInput {
    fn default() -> Self {
        Self {
            rain_intensity: 0.0,
            storm_wetness: 0.0,
            thunder_delay_ms: 0.0,
            lightning_flash: 0.0,
            gem_optical_score_bps: 5_000,
            gem_quality_rank: 1,
            is_reverse_intaglio: false,
            reduced_motion: false,
        }
    }
}

/// Bounded VFX intensity descriptor suitable for summon circles, rain streaks,
/// wet-surface rivulets, and intaglio gem-foil shaders.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherGemVfxDescriptor {
    /// Bounded rain streak spawn density (`0.0..=1.0`).
    pub rain_streak_density: f32,
    /// Specular clearcoat wetness boost (`0.0..=1.0`).
    pub wet_sheen_boost: f32,
    /// Animated gravity rivulet scroll speed (`0.0..=2.0`; `0.0` when reduced motion).
    pub rivulet_scroll_speed: f32,
    /// Sanitized thunder propagation delay (`0.0..=60_000.0` ms).
    pub thunder_delay_ms: f32,
    /// Monotonically non-increasing delay attenuation factor (`0.0..=1.0`).
    pub thunder_attenuation: f32,
    /// Bounded lightning flash intensity (`0.0..=1.0`; `<= 0.15` when reduced motion).
    pub flash_intensity: f32,
    /// Gem-foil shimmer strength (`0.0..=1.0`), monotone in optical score and tier.
    pub gem_foil_shimmer: f32,
    /// Normalized intaglio parallax depth (`0.0..=1.0`), higher for reverse intaglio.
    pub intaglio_parallax_depth: f32,
    /// Global particle count multiplier (`0.25..=1.0`).
    pub particle_scale_factor: f32,
    /// Echoed reduced-motion flag.
    pub reduced_motion: bool,
}

fn sanitize_unit(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_delay_ms(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(0.0, MAX_THUNDER_DELAY_MS)
    } else {
        MAX_THUNDER_DELAY_MS
    }
}

/// Computes delay-attenuated lightning flash intensity in `[0.0, 1.0]` with
/// non-finite sanitization and strict `reduced_motion` capping.
#[must_use]
pub fn lightning_flash_at_delay_ms(raw_flash: f32, raw_delay_ms: f32, reduced_motion: bool) -> f32 {
    let flash = sanitize_unit(raw_flash);
    let delay = sanitize_delay_ms(raw_delay_ms);
    let atten = 1.0 / (1.0 + delay / THUNDER_HALF_DELAY_MS);
    let raw_out = (flash * atten).clamp(0.0, 1.0);
    if reduced_motion {
        raw_out.min(MAX_REDUCED_MOTION_FLASH)
    } else {
        raw_out
    }
}

/// Builds a bounded, strictly finite [`WeatherGemVfxDescriptor`] from raw
/// weather, lightning, and intaglio gem optical inputs.
#[must_use]
pub fn build_weather_gem_vfx_descriptor(input: &WeatherGemVfxInput) -> WeatherGemVfxDescriptor {
    let rain = sanitize_unit(input.rain_intensity);
    let wetness = sanitize_unit(input.storm_wetness);
    let delay_ms = sanitize_delay_ms(input.thunder_delay_ms);
    let thunder_attenuation = (1.0 / (1.0 + delay_ms / THUNDER_HALF_DELAY_MS)).clamp(0.0, 1.0);

    let flash_intensity =
        lightning_flash_at_delay_ms(input.lightning_flash, delay_ms, input.reduced_motion);

    let rain_streak_density = if input.reduced_motion {
        rain.min(MAX_REDUCED_MOTION_RAIN_DENSITY)
    } else {
        rain
    };
    let rivulet_scroll_speed = if input.reduced_motion {
        0.0
    } else {
        (wetness * MAX_RIVULET_SCROLL_SPEED).clamp(0.0, MAX_RIVULET_SCROLL_SPEED)
    };

    let score_norm = (input.gem_optical_score_bps.min(WEATHER_GEM_SCORE_MAX_BPS) as f32)
        / (WEATHER_GEM_SCORE_MAX_BPS as f32);
    let tier_norm = (input.gem_quality_rank.min(WEATHER_GEM_MAX_TIER_RANK) as f32)
        / (WEATHER_GEM_MAX_TIER_RANK as f32);
    let raw_shimmer = (0.70 * score_norm + 0.30 * tier_norm).clamp(0.0, 1.0);
    let gem_foil_shimmer = if input.reduced_motion {
        (raw_shimmer * 0.5).clamp(0.0, 0.5)
    } else {
        raw_shimmer
    };

    let reverse_boost = if input.is_reverse_intaglio { 0.25 } else { 0.0 };
    let raw_parallax = (0.15 + 0.60 * score_norm + reverse_boost).clamp(0.0, 1.0);
    let intaglio_parallax_depth = if input.reduced_motion {
        raw_parallax.min(0.35)
    } else {
        raw_parallax
    };

    let particle_scale_factor = if input.reduced_motion {
        0.25
    } else {
        (0.45 + 0.35 * rain + 0.20 * gem_foil_shimmer).clamp(0.25, 1.0)
    };

    WeatherGemVfxDescriptor {
        rain_streak_density,
        wet_sheen_boost: wetness,
        rivulet_scroll_speed,
        thunder_delay_ms: delay_ms,
        thunder_attenuation,
        flash_intensity,
        gem_foil_shimmer,
        intaglio_parallax_depth,
        particle_scale_factor,
        reduced_motion: input.reduced_motion,
    }
}
