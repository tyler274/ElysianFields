//! Pure-Rust bridge mapping storm wetness, thunder delay, lightning flash, and
//! intaglio gem optical scores into bounded 3D tabletop card/arena FX descriptors.

use bevy::prelude::{Res, ResMut, Resource};
use ef_vfx_summon::{
    WeatherGemVfxDescriptor, WeatherGemVfxInput, build_weather_gem_vfx_descriptor,
};
use serde::{Deserialize, Serialize};

use crate::fx_math::sanitize_dt_secs;
use crate::gemcut_bridge::{
    GEM_STELLARON_MAX_HDR_EMISSIVE, StellaronGemVariant, clamp_emissive_preserving_hue,
};
use crate::resources::{ClarityTransitionState, RuntimeTimeStep};

/// Maximum tracked thunder delay in milliseconds.
pub const TABLETOP_MAX_THUNDER_DELAY_MS: f32 = 60_000.0;

/// Minimum PBR roughness clamp applied to wet card clearcoats to avoid aliasing shimmer.
pub const TABLETOP_WET_ROUGHNESS_FLOOR: f32 = 0.04;

/// Maximum dry card clearcoat roughness baseline.
pub const TABLETOP_DRY_ROUGHNESS_BASELINE: f32 = 0.65;

/// Maximum lightning flash emissive multiplier permitted under `reduced_motion`.
pub const TABLETOP_REDUCED_MOTION_FLASH_CAP: f32 = 0.15;

/// Maximum normalized intaglio optical score in basis points (`100.00%`).
pub const TABLETOP_INTAGLIO_SCORE_MAX_BPS: u16 = 10_000;

/// Maximum craftsmanship tier rank (`0..=4`).
pub const TABLETOP_INTAGLIO_MAX_TIER_RANK: u8 = 4;

/// Half-attenuation delay constant in milliseconds for thunder impulse falloff.
const THUNDER_HALF_DELAY_MS: f32 = 6_000.0;

/// Input state for computing a deterministic 3D tabletop atmosphere + gem-foil FX descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopAtmosphereFxInput {
    /// Accumulated storm wetness across cards and arena table (`0.0..=1.0`).
    pub storm_wetness: f32,
    /// Speed-of-sound delay since lightning strike (`0.0..=60_000.0` ms).
    pub thunder_delay_ms: f32,
    /// Raw lightning flash intensity (`0.0..=1.0`).
    pub lightning_flash: f32,
    /// Intaglio / GemCAD normalized optical score (`0..=10_000` bps).
    pub intaglio_optical_score_bps: u16,
    /// Ordered craftsmanship tier rank (`0..=4`).
    pub intaglio_tier_rank: u8,
    /// `true` when reverse-pavilion intaglio relief is active on the card/crystal.
    pub is_reverse_intaglio: bool,
    /// Enables WebGL2 hue-preserving LDR emissive clamping.
    pub ldr_safe: bool,
    /// Enforces reduced-motion caps (zero camera shake, zero ripple animation, capped flash).
    pub reduced_motion: bool,
}

impl Default for TabletopAtmosphereFxInput {
    fn default() -> Self {
        Self {
            storm_wetness: 0.0,
            thunder_delay_ms: 0.0,
            lightning_flash: 0.0,
            intaglio_optical_score_bps: 5_000,
            intaglio_tier_rank: 1,
            is_reverse_intaglio: false,
            ldr_safe: false,
            reduced_motion: false,
        }
    }
}

/// Bounded 3D tabletop card and arena atmosphere FX descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopAtmosphereFxDescriptor {
    /// Clearcoat wetness blend weight (`0.0..=1.0`).
    pub card_wet_coat_weight: f32,
    /// Smoothly lowered clearcoat roughness floor (`0.04..=0.65`).
    pub card_wet_roughness_floor: f32,
    /// Animated cobblestone/tabletop puddle ripple amplitude (`0.0..=1.0`).
    pub arena_puddle_ripple_amp: f32,
    /// Hue-preserving clamped lightning/crystal emissive RGB.
    pub arena_flash_emissive_rgb: [f32; 3],
    /// Monotone gem-foil emissive multiplier (`0.5..=2.2`, capped for LDR/reduced motion).
    pub gem_foil_emissive_scale: f32,
    /// Normalized intaglio carving parallax depth offset (`0.0..=1.0`).
    pub intaglio_depth_offset: f32,
    /// Thunder shockwave camera shake amplitude (`0.0..=1.0`; `0.0` under reduced motion).
    pub thunder_camera_shake_amp: f32,
    /// Echoed `ldr_safe` flag.
    pub ldr_safe: bool,
    /// Echoed `reduced_motion` flag.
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
        raw.clamp(0.0, TABLETOP_MAX_THUNDER_DELAY_MS)
    } else {
        TABLETOP_MAX_THUNDER_DELAY_MS
    }
}

/// Builds a bounded, strictly finite [`TabletopAtmosphereFxDescriptor`] combining
/// weather wetness/thunder inputs with an intaglio gem tier and crystal palette.
#[must_use]
pub fn build_tabletop_atmosphere_fx(
    input: &TabletopAtmosphereFxInput,
    base_variant: StellaronGemVariant,
) -> TabletopAtmosphereFxDescriptor {
    let wetness = sanitize_unit(input.storm_wetness);
    let delay_ms = sanitize_delay_ms(input.thunder_delay_ms);
    let delay_atten = (1.0 / (1.0 + delay_ms / THUNDER_HALF_DELAY_MS)).clamp(0.0, 1.0);

    let raw_flash = (sanitize_unit(input.lightning_flash) * delay_atten).clamp(0.0, 1.0);
    let flash = if input.reduced_motion {
        raw_flash.min(TABLETOP_REDUCED_MOTION_FLASH_CAP)
    } else {
        raw_flash
    };

    let card_wet_roughness_floor = (TABLETOP_DRY_ROUGHNESS_BASELINE * (1.0 - wetness)
        + TABLETOP_WET_ROUGHNESS_FLOOR * wetness)
        .clamp(
            TABLETOP_WET_ROUGHNESS_FLOOR,
            TABLETOP_DRY_ROUGHNESS_BASELINE,
        );

    let arena_puddle_ripple_amp = if input.reduced_motion {
        0.0
    } else {
        (wetness * 0.85 + flash * 0.15).clamp(0.0, 1.0)
    };

    let thunder_camera_shake_amp = if input.reduced_motion {
        0.0
    } else {
        (flash * delay_atten).clamp(0.0, 1.0)
    };

    let base_hdr = base_variant.emissive_rgb_hdr();
    let scaled_flash = [
        (base_hdr[0] * flash).clamp(0.0, GEM_STELLARON_MAX_HDR_EMISSIVE),
        (base_hdr[1] * flash).clamp(0.0, GEM_STELLARON_MAX_HDR_EMISSIVE),
        (base_hdr[2] * flash).clamp(0.0, GEM_STELLARON_MAX_HDR_EMISSIVE),
    ];
    let arena_flash_emissive_rgb = clamp_emissive_preserving_hue(scaled_flash, input.ldr_safe);

    let score_norm = (input
        .intaglio_optical_score_bps
        .min(TABLETOP_INTAGLIO_SCORE_MAX_BPS) as f32)
        / (TABLETOP_INTAGLIO_SCORE_MAX_BPS as f32);
    let tier_norm = (input
        .intaglio_tier_rank
        .min(TABLETOP_INTAGLIO_MAX_TIER_RANK) as f32)
        / (TABLETOP_INTAGLIO_MAX_TIER_RANK as f32);
    let mut gem_foil_emissive_scale = (0.5 + 1.15 * score_norm + 0.55 * tier_norm).clamp(0.5, 2.2);
    if input.ldr_safe {
        gem_foil_emissive_scale = gem_foil_emissive_scale.min(1.0);
    }
    if input.reduced_motion {
        gem_foil_emissive_scale = gem_foil_emissive_scale.min(1.1);
    }

    let reverse_bonus = if input.is_reverse_intaglio { 0.25 } else { 0.0 };
    let intaglio_depth_offset = (0.10 + 0.65 * score_norm + reverse_bonus).clamp(0.0, 1.0);

    TabletopAtmosphereFxDescriptor {
        card_wet_coat_weight: wetness,
        card_wet_roughness_floor,
        arena_puddle_ripple_amp,
        arena_flash_emissive_rgb,
        gem_foil_emissive_scale,
        intaglio_depth_offset,
        thunder_camera_shake_amp,
        ldr_safe: input.ldr_safe,
        reduced_motion: input.reduced_motion,
    }
}

fn sanitize_phase(raw: f32) -> f32 {
    if !raw.is_finite() {
        return 0.0;
    }
    let wrapped = raw.rem_euclid(1.0);
    if wrapped >= 1.0 { 0.0 } else { wrapped }
}

/// Live ECS input resource driving both tabletop atmosphere PBR descriptors and
/// `ef-vfx-summon` weather/gem-foil VFX descriptors.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopWeatherGemState {
    /// Instantaneous rainfall intensity (`0.0..=1.0`).
    pub rain_intensity: f32,
    /// Accumulated storm wetness across cards and arena table (`0.0..=1.0`).
    pub storm_wetness: f32,
    /// Speed-of-sound delay since lightning strike (`0.0..=60_000.0` ms).
    pub thunder_delay_ms: f32,
    /// Raw lightning flash intensity (`0.0..=1.0`).
    pub lightning_flash: f32,
    /// Intaglio / GemCAD normalized optical score (`0..=10_000` bps).
    pub intaglio_optical_score_bps: u16,
    /// Ordered craftsmanship tier rank (`0..=4`).
    pub intaglio_tier_rank: u8,
    /// `true` when reverse-pavilion intaglio relief is active on the card/crystal.
    pub is_reverse_intaglio: bool,
    /// Crystal palette tint used for lightning/gem emissive synthesis.
    pub base_variant: StellaronGemVariant,
    /// Enables WebGL2 hue-preserving LDR emissive clamping.
    pub ldr_safe: bool,
    /// Explicitly requests reduced-motion clamping on weather/gem FX.
    pub reduced_motion: bool,
}

impl Default for TabletopWeatherGemState {
    fn default() -> Self {
        Self {
            rain_intensity: 0.0,
            storm_wetness: 0.0,
            thunder_delay_ms: 0.0,
            lightning_flash: 0.0,
            intaglio_optical_score_bps: 5_000,
            intaglio_tier_rank: 1,
            is_reverse_intaglio: false,
            base_variant: StellaronGemVariant::AmberGold,
            ldr_safe: cfg!(target_arch = "wasm32"),
            reduced_motion: false,
        }
    }
}

impl TabletopWeatherGemState {
    /// Projects this resource into a [`TabletopAtmosphereFxInput`].
    #[must_use]
    pub const fn atmosphere_input(
        &self,
        effective_reduced_motion: bool,
    ) -> TabletopAtmosphereFxInput {
        TabletopAtmosphereFxInput {
            storm_wetness: self.storm_wetness,
            thunder_delay_ms: self.thunder_delay_ms,
            lightning_flash: self.lightning_flash,
            intaglio_optical_score_bps: self.intaglio_optical_score_bps,
            intaglio_tier_rank: self.intaglio_tier_rank,
            is_reverse_intaglio: self.is_reverse_intaglio,
            ldr_safe: self.ldr_safe,
            reduced_motion: effective_reduced_motion,
        }
    }

    /// Projects this resource into an `ef-vfx-summon` [`WeatherGemVfxInput`].
    #[must_use]
    pub const fn vfx_input(&self, effective_reduced_motion: bool) -> WeatherGemVfxInput {
        WeatherGemVfxInput {
            rain_intensity: self.rain_intensity,
            storm_wetness: self.storm_wetness,
            thunder_delay_ms: self.thunder_delay_ms,
            lightning_flash: self.lightning_flash,
            gem_optical_score_bps: self.intaglio_optical_score_bps,
            gem_quality_rank: self.intaglio_tier_rank,
            is_reverse_intaglio: self.is_reverse_intaglio,
            reduced_motion: effective_reduced_motion,
        }
    }
}

/// Live ECS output resource updated each tick from [`TabletopWeatherGemState`],
/// [`ClarityTransitionState`], and [`RuntimeTimeStep`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopWeatherGemOutputs {
    /// Bounded 3D tabletop PBR atmosphere and intaglio gem-foil descriptor.
    pub atmosphere: TabletopAtmosphereFxDescriptor,
    /// Bounded `ef-vfx-summon` rain, rivulet, flash, and shimmer descriptor.
    pub vfx: WeatherGemVfxDescriptor,
    /// Effective reduced-motion gate (`state.reduced_motion || clarity_reduced_motion`).
    pub reduced_motion_effective: bool,
    /// Wrapped gravity rivulet scroll phase in `[0.0, 1.0)`.
    pub rivulet_phase: f32,
    /// Wrapped cobblestone/tabletop puddle ripple phase in `[0.0, 1.0)`.
    pub puddle_ripple_phase: f32,
    /// Cumulative number of ECS update ticks processed.
    pub tick_count: u64,
}

impl Default for TabletopWeatherGemOutputs {
    fn default() -> Self {
        let state = TabletopWeatherGemState::default();
        Self {
            atmosphere: build_tabletop_atmosphere_fx(
                &state.atmosphere_input(false),
                state.base_variant,
            ),
            vfx: build_weather_gem_vfx_descriptor(&state.vfx_input(false)),
            reduced_motion_effective: false,
            rivulet_phase: 0.0,
            puddle_ripple_phase: 0.0,
            tick_count: 0,
        }
    }
}

/// Synchronizes [`TabletopWeatherGemOutputs`] from [`TabletopWeatherGemState`],
/// [`ClarityTransitionState`], and [`RuntimeTimeStep`] with strict non-finite
/// sanitization and reduced-motion phase freezing/capping.
pub fn sync_tabletop_weather_gem_fx(
    time_step: Res<RuntimeTimeStep>,
    clarity: Res<ClarityTransitionState>,
    state: Res<TabletopWeatherGemState>,
    mut outputs: ResMut<TabletopWeatherGemOutputs>,
) {
    let dt = sanitize_dt_secs(time_step.dt_secs);
    let clarity_reduced_motion =
        !clarity.transition_duration_secs.is_finite() || clarity.transition_duration_secs <= 0.0;
    let effective_reduced_motion = state.reduced_motion || clarity_reduced_motion;

    let atmosphere = build_tabletop_atmosphere_fx(
        &state.atmosphere_input(effective_reduced_motion),
        state.base_variant,
    );
    let vfx = build_weather_gem_vfx_descriptor(&state.vfx_input(effective_reduced_motion));

    let cur_rivulet = sanitize_phase(outputs.rivulet_phase);
    let cur_ripple = sanitize_phase(outputs.puddle_ripple_phase);
    let (next_rivulet, next_ripple) = if effective_reduced_motion || dt <= 0.0 {
        (cur_rivulet, cur_ripple)
    } else {
        (
            sanitize_phase(cur_rivulet + dt * vfx.rivulet_scroll_speed),
            sanitize_phase(cur_ripple + dt * atmosphere.arena_puddle_ripple_amp),
        )
    };

    outputs.atmosphere = atmosphere;
    outputs.vfx = vfx;
    outputs.reduced_motion_effective = effective_reduced_motion;
    outputs.rivulet_phase = next_rivulet;
    outputs.puddle_ripple_phase = next_ripple;
    outputs.tick_count = outputs.tick_count.saturating_add(1);
}
