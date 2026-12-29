//! Unified live 3D visual fidelity coordinator for Bevy `0.20.1`.
//!
//! Aligns weather wetness parameters, GemCAD optical specular attributes,
//! HoYoverse PMX character rig / hosiery / hair / cloth frame uniforms, and
//! Solari GI lighting hints behind strict finite clamping, `0 ms` reduced-motion
//! settling, WebGL2-safe LDR emissive bounds, and deterministic FNV-1a digests.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, headless `MinimalPlugins`-compatible,
//! zero external crate churn, zero `unsafe`, and strictly pure ASCII.

use bevy::prelude::{App, Plugin, Res, ResMut, Resource, Time, Update};
use ef_bevy_table_3d::{
    BRIDGE_MAX_DENIER, BRIDGE_MAX_DISPERSION, BRIDGE_MAX_HDR_EMISSIVE, BRIDGE_MAX_IOR,
    BRIDGE_MAX_ROUGHNESS, BRIDGE_MIN_DENIER, BRIDGE_MIN_IOR, BRIDGE_MIN_ROUGHNESS,
    BRIDGE_REDUCED_MOTION_FLASH_CAP, CommanderFrameOpticsInput, CommanderFrameOpticsUniforms,
    TABLETOP_DRY_ROUGHNESS_BASELINE, TABLETOP_WET_ROUGHNESS_FLOOR, TabletopLiveMaterialDescriptor,
    compute_commander_frame_optics, step_storm_flash_peak,
};
use serde::{Deserialize, Serialize};

/// Canonical speed of sound in dry air at 20 C (`m/s`).
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;
/// Maximum thunder propagation distance clamped for delay calculation (`m`).
pub const MAX_THUNDER_DISTANCE_M: f32 = 20_000.0;
/// Maximum atmospheric fog density permitted in linear units.
pub const MAX_FOG_DENSITY: f32 = 0.25;
/// Maximum gravity rivulet drip phase velocity (`cycles/s`).
pub const MAX_DRIP_PHASE_VELOCITY: f32 = 4.0;
/// Maximum skindentation depth for hosiery garter contact (`mm`).
pub const MAX_SKINDENTATION_DEPTH_MM: f32 = 6.0;
/// Maximum frame delta accepted when advancing animation phase (`s`).
pub const MAX_FIDELITY_DT_SECS: f32 = 0.25;
/// Fixed high-frequency cloth/hair physics substep rate (`Hz`).
pub const CLOTH_SUBSTEP_HZ: f32 = 120.0;
/// Minimum allowed Solari exposure compensation (`EV`).
pub const MIN_EXPOSURE_EV: f32 = -4.0;
/// Maximum allowed Solari exposure compensation (`EV`).
pub const MAX_EXPOSURE_EV: f32 = 4.0;
/// Maximum allowed GI bounce budget.
pub const MAX_GI_BOUNCE_BUDGET: u8 = 8;

/// Weather wetness uniform block driving skin/cloth clearcoat, drip flow, and fog.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherWetnessUniforms {
    /// Clamped rain intensity (`0.0..=1.0`).
    pub rain_intensity: f32,
    /// Accumulated surface wetness (`0.0..=1.0`).
    pub surface_wetness: f32,
    /// Clearcoat specular weight derived from wetness (`0.0..=1.0`).
    pub clearcoat_weight: f32,
    /// Skin specular roughness floor lowered as wetness rises.
    pub skin_roughness: f32,
    /// Porous cloth darkening multiplier (`0.55..=1.0`).
    pub cloth_albedo_scale: f32,
    /// Gravity drip / cleavage rivulet phase velocity (`0.0` under `reduced_motion`).
    pub drip_phase_velocity: f32,
    /// Wrapped drip animation phase (`0.0..1.0`).
    pub drip_phase: f32,
    /// Linear exponential fog density (`0.0..=MAX_FOG_DENSITY`).
    pub fog_density: f32,
    /// Effective lightning flash intensity (`<= BRIDGE_REDUCED_MOTION_FLASH_CAP` under reduced motion).
    pub effective_flash: f32,
    /// Puddle ripple amplitude (`0.0` under `reduced_motion`).
    pub ripple_amp: f32,
    /// Acoustic thunder arrival delay (`ms`) at `343 m/s`.
    pub thunder_delay_ms: f32,
}

/// GemCAD optical specular uniform block driving card foil and crystal reflections.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GemOpticalUniforms {
    /// White-light return brilliance (`0.0..=1.0`).
    pub brilliance: f32,
    /// Spectral fire dispersion score (`0.0..=1.0`).
    pub fire: f32,
    /// Dynamic glint scintillation score (`0.0..=1.0`).
    pub scintillation: f32,
    /// Clamped dielectric index of refraction (`BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR`).
    pub ior: f32,
    /// Clamped Abbe-scale dispersion (`0.0..=BRIDGE_MAX_DISPERSION`).
    pub dispersion: f32,
    /// Dielectric gem-to-air critical angle in radians.
    pub critical_angle_rad: f32,
    /// Normalized intaglio carving depth (`0.0..=1.0`).
    pub intaglio_relief_depth: f32,
    /// Reverse-pavilion parallax relief active flag.
    pub is_reverse_intaglio: bool,
    /// Combined finite foil/gem specular strength (`0.0..=1.0`).
    pub foil_specular_weight: f32,
    /// Hue-preserving clamped emissive RGB (`<= 1.0` when `ldr_safe`).
    pub emissive_rgb: [f32; 3],
}

/// HoYoverse PMX character rig, hosiery, hair, and cloth frame uniform block.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PmxRigVisualUniforms {
    /// Clamped hosiery yarn denier (`BRIDGE_MIN_DENIER..=BRIDGE_MAX_DENIER`).
    pub denier: f32,
    /// Clamped sheer optical transmission (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Clamped garter skindentation contact depth (`0.0..=MAX_SKINDENTATION_DEPTH_MM`).
    pub skindentation_depth_mm: f32,
    /// Anisotropic hair highlight shift (`-0.5..=0.5`).
    pub hair_anisotropy_shift: f32,
    /// Porous wet garment darkening factor (`0.55..=1.0`).
    pub cloth_wet_darkening: f32,
    /// Fixed cloth/hair solver substep frequency (`Hz`).
    pub cloth_substep_hz: f32,
}

/// Solari GI and tone-mapping hint block fed into downstream render graph passes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SolariFrameHints {
    /// Clamped camera exposure compensation (`EV`).
    pub exposure_ev: f32,
    /// Clamped GI bounce budget (`1..=MAX_GI_BOUNCE_BUDGET`).
    pub gi_bounce_budget: u8,
    /// Specular gloss bias adjusted by wetness and brilliance (`0.0..=1.0`).
    pub specular_gloss_bias: f32,
    /// Henyey-Greenstein fog scattering anisotropy (`0.0..=0.9`).
    pub fog_scattering_anisotropy: f32,
}

/// Raw per-frame input consumed by [`VisualFidelityFrameUniforms`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VisualFidelityInput {
    /// Raw storm rain intensity (`0.0..=1.0`).
    pub rain_intensity: f32,
    /// Raw lightning bolt distance (`m`, clamped to `0.0..=MAX_THUNDER_DISTANCE_M`).
    pub thunder_distance_m: f32,
    /// Raw lightning flash intensity (`0.0..=1.0`).
    pub lightning_flash: f32,
    /// Raw GemCAD brilliance metric (`0.0..=1.0`).
    pub gem_brilliance: f32,
    /// Raw GemCAD fire metric (`0.0..=1.0`).
    pub gem_fire: f32,
    /// Raw GemCAD scintillation metric (`0.0..=1.0`).
    pub gem_scintillation: f32,
    /// Raw dielectric IOR (`BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR`).
    pub gem_ior: f32,
    /// Raw spectral dispersion (`0.0..=BRIDGE_MAX_DISPERSION`).
    pub gem_dispersion: f32,
    /// Raw normalized intaglio relief depth (`0.0..=1.0`).
    pub intaglio_relief_depth: f32,
    /// Enables reverse-pavilion intaglio relief parallax.
    pub is_reverse_intaglio: bool,
    /// Raw linear HDR emissive RGB.
    pub emissive_hdr_rgb: [f32; 3],
    /// Raw hosiery yarn denier.
    pub denier: f32,
    /// Raw sheer optical transmission.
    pub sheer_transmission: f32,
    /// Raw garter skindentation contact depth (`mm`).
    pub skindentation_depth_mm: f32,
    /// Raw hair anisotropic shift (`-0.5..=0.5`).
    pub hair_anisotropy_shift: f32,
    /// Raw Solari exposure compensation (`EV`).
    pub exposure_ev: f32,
    /// Requested GI bounce count.
    pub gi_bounce_budget: u8,
    /// Enables WebGL2-safe LDR emissive clamping (`<= 1.0`).
    pub ldr_safe: bool,
    /// Enables instant `0 ms` reduced-motion settling.
    pub reduced_motion: bool,
}

impl Default for VisualFidelityInput {
    fn default() -> Self {
        Self {
            rain_intensity: 0.0,
            thunder_distance_m: 1_029.0,
            lightning_flash: 0.0,
            gem_brilliance: 0.72,
            gem_fire: 0.35,
            gem_scintillation: 0.45,
            gem_ior: 1.54,
            gem_dispersion: 0.018,
            intaglio_relief_depth: 0.0,
            is_reverse_intaglio: false,
            emissive_hdr_rgb: [0.0, 0.0, 0.0],
            denier: 15.0,
            sheer_transmission: 0.65,
            skindentation_depth_mm: 1.2,
            hair_anisotropy_shift: 0.08,
            exposure_ev: 0.0,
            gi_bounce_budget: 3,
            ldr_safe: false,
            reduced_motion: false,
        }
    }
}

/// Unified, strictly finite, digest-sealed frame uniform bundle registered in Bevy.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VisualFidelityFrameUniforms {
    /// Weather wetness and acoustic thunder parameters.
    pub weather: WeatherWetnessUniforms,
    /// GemCAD optical specular and intaglio foil parameters.
    pub gem: GemOpticalUniforms,
    /// HoYoverse PMX rig, hosiery, hair, and cloth parameters.
    pub pmx_rig: PmxRigVisualUniforms,
    /// Solari GI lighting hints.
    pub solari: SolariFrameHints,
    /// Echoed `ldr_safe` clamp flag.
    pub ldr_safe: bool,
    /// Echoed `reduced_motion` instant-settle flag.
    pub reduced_motion: bool,
    /// Monotonic count of stepped frames.
    pub frame_index: u64,
    /// Deterministic 64-bit FNV-1a digest sealing all canonical uniform fields.
    pub digest_u64: u64,
}

impl Default for VisualFidelityFrameUniforms {
    fn default() -> Self {
        Self::from_input(&VisualFidelityInput::default(), 0.0, 0.0, 0)
    }
}

fn clamp_finite(raw: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(lo, hi)
    } else {
        fallback
    }
}

fn clamp_emissive(rgb: [f32; 3], ldr_safe: bool) -> [f32; 3] {
    let clamped = [
        clamp_finite(rgb[0], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite(rgb[1], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite(rgb[2], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
    ];
    if !ldr_safe {
        return clamped;
    }
    let peak = clamped[0].max(clamped[1]).max(clamped[2]);
    if peak > 1.0 {
        let scale = 1.0 / peak;
        [clamped[0] * scale, clamped[1] * scale, clamped[2] * scale]
    } else {
        clamped
    }
}

fn mix_bytes(state: &mut u64, bytes: &[u8]) {
    const PRIME: u64 = 0x0100_0000_01b3;
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(PRIME);
    }
}

fn mix_f32(state: &mut u64, value: f32) {
    let norm = if value == 0.0 { 0.0_f32 } else { value };
    mix_bytes(state, &norm.to_bits().to_le_bytes());
}

fn compute_uniforms_digest(u: &VisualFidelityFrameUniforms) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    mix_f32(&mut h, u.weather.rain_intensity);
    mix_f32(&mut h, u.weather.surface_wetness);
    mix_f32(&mut h, u.weather.clearcoat_weight);
    mix_f32(&mut h, u.weather.skin_roughness);
    mix_f32(&mut h, u.weather.cloth_albedo_scale);
    mix_f32(&mut h, u.weather.drip_phase_velocity);
    mix_f32(&mut h, u.weather.drip_phase);
    mix_f32(&mut h, u.weather.fog_density);
    mix_f32(&mut h, u.weather.effective_flash);
    mix_f32(&mut h, u.weather.ripple_amp);
    mix_f32(&mut h, u.weather.thunder_delay_ms);
    mix_f32(&mut h, u.gem.brilliance);
    mix_f32(&mut h, u.gem.fire);
    mix_f32(&mut h, u.gem.scintillation);
    mix_f32(&mut h, u.gem.ior);
    mix_f32(&mut h, u.gem.dispersion);
    mix_f32(&mut h, u.gem.critical_angle_rad);
    mix_f32(&mut h, u.gem.intaglio_relief_depth);
    mix_bytes(&mut h, &[u8::from(u.gem.is_reverse_intaglio)]);
    mix_f32(&mut h, u.gem.foil_specular_weight);
    for c in u.gem.emissive_rgb {
        mix_f32(&mut h, c);
    }
    mix_f32(&mut h, u.pmx_rig.denier);
    mix_f32(&mut h, u.pmx_rig.sheer_transmission);
    mix_f32(&mut h, u.pmx_rig.skindentation_depth_mm);
    mix_f32(&mut h, u.pmx_rig.hair_anisotropy_shift);
    mix_f32(&mut h, u.pmx_rig.cloth_wet_darkening);
    mix_f32(&mut h, u.pmx_rig.cloth_substep_hz);
    mix_f32(&mut h, u.solari.exposure_ev);
    mix_bytes(&mut h, &[u.solari.gi_bounce_budget]);
    mix_f32(&mut h, u.solari.specular_gloss_bias);
    mix_f32(&mut h, u.solari.fog_scattering_anisotropy);
    mix_bytes(&mut h, &[u8::from(u.ldr_safe), u8::from(u.reduced_motion)]);
    mix_bytes(&mut h, &u.frame_index.to_le_bytes());
    h
}

impl VisualFidelityFrameUniforms {
    /// Builds sanitized uniforms for a single frame from `input` and previous phase.
    #[must_use]
    pub fn from_input(
        input: &VisualFidelityInput,
        prev_drip_phase: f32,
        dt_secs: f32,
        frame_index: u64,
    ) -> Self {
        let rain = clamp_finite(input.rain_intensity, 0.0, 1.0, 0.0);
        let safe_dt = clamp_finite(dt_secs, 0.0, MAX_FIDELITY_DT_SECS, 0.0);
        let thunder_dist = clamp_finite(input.thunder_distance_m, 0.0, MAX_THUNDER_DISTANCE_M, 0.0);
        let thunder_delay_ms = (thunder_dist / SPEED_OF_SOUND_MPS) * 1_000.0;

        let raw_flash = clamp_finite(input.lightning_flash, 0.0, 1.0, 0.0);
        let effective_flash = if input.reduced_motion {
            raw_flash.min(BRIDGE_REDUCED_MOTION_FLASH_CAP)
        } else {
            raw_flash
        };

        let surface_wetness = rain;
        let clearcoat_weight = (surface_wetness * 0.92).clamp(0.0, 1.0);
        let skin_roughness = (TABLETOP_DRY_ROUGHNESS_BASELINE * (1.0 - surface_wetness)
            + TABLETOP_WET_ROUGHNESS_FLOOR * surface_wetness)
            .clamp(BRIDGE_MIN_ROUGHNESS, BRIDGE_MAX_ROUGHNESS);
        let cloth_albedo_scale = (1.0 - 0.45 * surface_wetness).clamp(0.55, 1.0);
        let drip_phase_velocity = if input.reduced_motion {
            0.0
        } else {
            (surface_wetness * MAX_DRIP_PHASE_VELOCITY).clamp(0.0, MAX_DRIP_PHASE_VELOCITY)
        };
        let drip_phase = if input.reduced_motion {
            0.0
        } else {
            let base = clamp_finite(prev_drip_phase, 0.0, 1.0, 0.0);
            (base + drip_phase_velocity * safe_dt).rem_euclid(1.0)
        };
        let fog_density = (rain * MAX_FOG_DENSITY).clamp(0.0, MAX_FOG_DENSITY);
        let ripple_amp = if input.reduced_motion {
            0.0
        } else {
            (surface_wetness * 0.85 + effective_flash * 0.15).clamp(0.0, 1.0)
        };

        let brilliance = clamp_finite(input.gem_brilliance, 0.0, 1.0, 0.0);
        let fire = clamp_finite(input.gem_fire, 0.0, 1.0, 0.0);
        let scintillation = clamp_finite(input.gem_scintillation, 0.0, 1.0, 0.0);
        let ior = clamp_finite(input.gem_ior, BRIDGE_MIN_IOR, BRIDGE_MAX_IOR, 1.54);
        let dispersion = clamp_finite(input.gem_dispersion, 0.0, BRIDGE_MAX_DISPERSION, 0.0);
        let critical_angle_rad = (1.0 / ior).clamp(0.0, 1.0).asin();
        let intaglio_relief_depth = clamp_finite(input.intaglio_relief_depth, 0.0, 1.0, 0.0);
        let foil_specular_weight =
            (0.50 * brilliance + 0.30 * fire + 0.20 * scintillation).clamp(0.0, 1.0);
        let emissive_rgb = clamp_emissive(input.emissive_hdr_rgb, input.ldr_safe);

        let denier = clamp_finite(input.denier, BRIDGE_MIN_DENIER, BRIDGE_MAX_DENIER, 15.0);
        let sheer_transmission = clamp_finite(input.sheer_transmission, 0.0, 1.0, 0.0);
        let skindentation_depth_mm = clamp_finite(
            input.skindentation_depth_mm,
            0.0,
            MAX_SKINDENTATION_DEPTH_MM,
            0.0,
        );
        let hair_anisotropy_shift = clamp_finite(input.hair_anisotropy_shift, -0.5, 0.5, 0.0);

        let exposure_ev = clamp_finite(input.exposure_ev, MIN_EXPOSURE_EV, MAX_EXPOSURE_EV, 0.0);
        let gi_bounce_budget = input.gi_bounce_budget.clamp(1, MAX_GI_BOUNCE_BUDGET);
        let specular_gloss_bias =
            (0.5 * foil_specular_weight + 0.5 * clearcoat_weight).clamp(0.0, 1.0);
        let fog_scattering_anisotropy = (0.35 + 0.45 * rain).clamp(0.0, 0.9);

        let mut out = Self {
            weather: WeatherWetnessUniforms {
                rain_intensity: rain,
                surface_wetness,
                clearcoat_weight,
                skin_roughness,
                cloth_albedo_scale,
                drip_phase_velocity,
                drip_phase,
                fog_density,
                effective_flash,
                ripple_amp,
                thunder_delay_ms,
            },
            gem: GemOpticalUniforms {
                brilliance,
                fire,
                scintillation,
                ior,
                dispersion,
                critical_angle_rad,
                intaglio_relief_depth,
                is_reverse_intaglio: input.is_reverse_intaglio,
                foil_specular_weight,
                emissive_rgb,
            },
            pmx_rig: PmxRigVisualUniforms {
                denier,
                sheer_transmission,
                skindentation_depth_mm,
                hair_anisotropy_shift,
                cloth_wet_darkening: cloth_albedo_scale,
                cloth_substep_hz: CLOTH_SUBSTEP_HZ,
            },
            solari: SolariFrameHints {
                exposure_ev,
                gi_bounce_budget,
                specular_gloss_bias,
                fog_scattering_anisotropy,
            },
            ldr_safe: input.ldr_safe,
            reduced_motion: input.reduced_motion,
            frame_index,
            digest_u64: 0,
        };
        out.digest_u64 = compute_uniforms_digest(&out);
        out
    }

    /// Advances the coordinator by `dt_secs` with `input` and updates the sealed digest.
    pub fn step(&mut self, dt_secs: f32, input: &VisualFidelityInput) {
        let next_frame = self.frame_index.saturating_add(1);
        *self = Self::from_input(input, self.weather.drip_phase, dt_secs, next_frame);
    }

    /// Constructs a sanitized uniform bundle from an existing tabletop live material descriptor.
    #[must_use]
    pub fn from_tabletop_live_material(desc: &TabletopLiveMaterialDescriptor) -> Self {
        let disp_norm = (clamp_finite(desc.dispersion, 0.0, BRIDGE_MAX_DISPERSION, 0.0)
            / BRIDGE_MAX_DISPERSION)
            .clamp(0.0, 1.0);
        let input = VisualFidelityInput {
            rain_intensity: desc.wetness,
            thunder_distance_m: 1_029.0,
            lightning_flash: desc.effective_flash,
            gem_brilliance: desc.metallic,
            gem_fire: disp_norm,
            gem_scintillation: 1.0 - clamp_finite(desc.roughness_u, 0.0, 1.0, 0.5),
            gem_ior: desc.ior,
            gem_dispersion: desc.dispersion,
            intaglio_relief_depth: desc.normalized_relief_depth,
            is_reverse_intaglio: desc.is_reverse_intaglio,
            emissive_hdr_rgb: desc.emissive_rgb,
            denier: desc.denier,
            sheer_transmission: desc.sheer_transmission,
            skindentation_depth_mm: 1.2,
            hair_anisotropy_shift: 0.08,
            exposure_ev: 0.0,
            gi_bounce_budget: 3,
            ldr_safe: desc.ldr_safe,
            reduced_motion: desc.reduced_motion,
        };
        Self::from_input(&input, 0.0, 0.0, 0)
    }

    /// Verifies that every floating-point uniform is finite and inside its canonical bounds.
    #[must_use]
    pub fn all_finite_and_bounded(&self) -> bool {
        let w = self.weather;
        let g = self.gem;
        let p = self.pmx_rig;
        let s = self.solari;
        let emissive_ok = g.emissive_rgb.iter().all(|c| {
            c.is_finite()
                && *c >= 0.0
                && if self.ldr_safe {
                    *c <= 1.0 + 1.0e-6
                } else {
                    *c <= BRIDGE_MAX_HDR_EMISSIVE
                }
        });
        let weather_ok = (0.0..=1.0).contains(&w.rain_intensity)
            && (0.0..=1.0).contains(&w.surface_wetness)
            && (0.0..=1.0).contains(&w.clearcoat_weight)
            && (BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&w.skin_roughness)
            && (0.55..=1.0).contains(&w.cloth_albedo_scale)
            && (0.0..=MAX_DRIP_PHASE_VELOCITY).contains(&w.drip_phase_velocity)
            && (0.0..1.0).contains(&w.drip_phase)
            && (0.0..=MAX_FOG_DENSITY).contains(&w.fog_density)
            && (0.0..=1.0).contains(&w.effective_flash)
            && (0.0..=1.0).contains(&w.ripple_amp)
            && w.thunder_delay_ms.is_finite()
            && w.thunder_delay_ms >= 0.0;
        let gem_ok = (0.0..=1.0).contains(&g.brilliance)
            && (0.0..=1.0).contains(&g.fire)
            && (0.0..=1.0).contains(&g.scintillation)
            && (BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR).contains(&g.ior)
            && (0.0..=BRIDGE_MAX_DISPERSION).contains(&g.dispersion)
            && g.critical_angle_rad.is_finite()
            && g.critical_angle_rad >= 0.0
            && (0.0..=1.0).contains(&g.intaglio_relief_depth)
            && (0.0..=1.0).contains(&g.foil_specular_weight)
            && emissive_ok;
        let rig_ok = (BRIDGE_MIN_DENIER..=BRIDGE_MAX_DENIER).contains(&p.denier)
            && (0.0..=1.0).contains(&p.sheer_transmission)
            && (0.0..=MAX_SKINDENTATION_DEPTH_MM).contains(&p.skindentation_depth_mm)
            && (-0.5..=0.5).contains(&p.hair_anisotropy_shift)
            && (0.55..=1.0).contains(&p.cloth_wet_darkening)
            && p.cloth_substep_hz.is_finite()
            && p.cloth_substep_hz > 0.0;
        let solari_ok = (MIN_EXPOSURE_EV..=MAX_EXPOSURE_EV).contains(&s.exposure_ev)
            && (1..=MAX_GI_BOUNCE_BUDGET).contains(&s.gi_bounce_budget)
            && (0.0..=1.0).contains(&s.specular_gloss_bias)
            && (0.0..=0.9).contains(&s.fog_scattering_anisotropy);
        let motion_ok = if self.reduced_motion {
            w.effective_flash <= BRIDGE_REDUCED_MOTION_FLASH_CAP
                && w.ripple_amp == 0.0
                && w.drip_phase_velocity == 0.0
                && w.drip_phase == 0.0
        } else {
            true
        };
        weather_ok && gem_ok && rig_ok && solari_ok && motion_ok
    }

    /// Projects these unified frame uniforms into commander 3D card frame optics
    /// (rain wetness sheen, storm lightning flash peak decay, and GemCAD refraction rim tint).
    #[must_use]
    pub fn commander_frame_modulation(
        &self,
        base_rim_rgb: [f32; 3],
        prev_flash_peak: f32,
        dt_secs: f32,
    ) -> CommanderFrameOpticsUniforms {
        let input = CommanderFrameOpticsInput {
            rain_wetness: self.weather.surface_wetness,
            storm_flash_impulse: self.weather.effective_flash,
            gem_ior: self.gem.ior,
            gem_dispersion: self.gem.dispersion,
            gem_brilliance: self.gem.brilliance,
            base_rim_rgb,
            ldr_safe: self.ldr_safe,
            reduced_motion: self.reduced_motion,
        };
        compute_commander_frame_optics(&input, prev_flash_peak, dt_secs)
    }

    /// Returns the bounded rain wetness sheen weight aligned with `ef-bevy-table-3d`.
    #[must_use]
    pub fn rain_wetness_sheen(&self) -> f32 {
        self.commander_frame_modulation([0.95, 0.78, 0.32], 0.0, 0.0)
            .wetness_sheen
    }

    /// Returns the exponentially decayed storm lightning flash peak for one step.
    #[must_use]
    pub fn storm_flash_attenuated(&self, prev_flash_peak: f32, dt_secs: f32) -> f32 {
        step_storm_flash_peak(
            prev_flash_peak,
            self.weather.effective_flash,
            dt_secs,
            self.reduced_motion,
        )
    }

    /// Returns the GemCAD cut refraction rim tint RGB aligned with `ef-bevy-table-3d`.
    #[must_use]
    pub fn refraction_rim_tint(&self, base_rim_rgb: [f32; 3]) -> [f32; 3] {
        self.commander_frame_modulation(base_rim_rgb, 0.0, 0.0)
            .refraction_rim_tint
    }
}

/// Projects a [`VisualFidelityFrameUniforms`] bundle into [`CommanderFrameOpticsUniforms`].
#[must_use]
pub fn project_commander_frame_optics(
    uniforms: &VisualFidelityFrameUniforms,
    base_rim_rgb: [f32; 3],
    prev_flash_peak: f32,
    dt_secs: f32,
) -> CommanderFrameOpticsUniforms {
    uniforms.commander_frame_modulation(base_rim_rgb, prev_flash_peak, dt_secs)
}

/// Bevy `Update` system stepping [`VisualFidelityFrameUniforms`] from [`VisualFidelityInput`].
pub fn update_visual_fidelity_uniforms_system(
    time: Option<Res<Time>>,
    input: Res<VisualFidelityInput>,
    mut uniforms: ResMut<VisualFidelityFrameUniforms>,
) {
    let dt_secs = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    uniforms.step(dt_secs, &input);
}

/// Headless-compatible Bevy `0.20.1` plugin wiring the unified visual fidelity coordinator.
#[derive(Debug, Default, Clone, Copy)]
pub struct VisualFidelityCoordinatorPlugin;

impl Plugin for VisualFidelityCoordinatorPlugin {
    fn build(&self, app: &mut App) {
        let _ = app
            .init_resource::<VisualFidelityInput>()
            .init_resource::<VisualFidelityFrameUniforms>()
            .add_systems(Update, update_visual_fidelity_uniforms_system);
    }
}
