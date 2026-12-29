//! Per-entity dynamic character wetness and anatomical runoff flow ODE.
//!
//! Models rainfall deposition modulated by `sky_occlusion` (without freezing
//! evaporation under shelter), configurable face exposure preservation, gravity
//! runoff across zones (`shoulders`/`upper_chest` -> `clavicle_pool` ->
//! `cleavage_channel_flux` -> `bodice_wicking_level` / `skirt_hem_wetness`),
//! and slower evaporation from deeply wicked porous fabric than surface skin.

#[cfg(feature = "bevy-plugin")]
use bevy::ecs::component::Component;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::resource::Resource;
use serde::{Deserialize, Serialize};

use crate::state::clamp_finite;

/// Tunable coupling and evaporation coefficients for [`CharacterWetnessState`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetnessOdeParams {
    /// Rain intake rate on fully exposed shoulders (`1/s`).
    pub rain_intake_shoulder: f32,
    /// Rain intake rate on exposed upper chest (`1/s`).
    pub rain_intake_chest: f32,
    /// Runoff transfer rate from shoulders into clavicle pool (`1/s`).
    pub shoulder_to_clavicle_rate: f32,
    /// Runoff transfer rate from upper chest into clavicle pool (`1/s`).
    pub chest_to_clavicle_rate: f32,
    /// Clavicle saturation threshold before runoff spills into the cleavage channel.
    pub clavicle_overflow_threshold: f32,
    /// Gravity transfer rate from clavicle pool overflow into cleavage channel (`1/s`).
    pub clavicle_to_cleavage_rate: f32,
    /// Capillary wicking rate from cleavage channel into bodice fabric (`1/s`).
    pub cleavage_to_bodice_rate: f32,
    /// Drip bypass rate from cleavage channel down to skirt hem (`1/s`).
    pub cleavage_to_skirt_rate: f32,
    /// Downward saturation creep rate from bodice to skirt hem (`1/s`).
    pub bodice_to_skirt_rate: f32,
    /// Ground puddle accumulation rate under rainfall (`1/s`).
    pub ground_puddle_gain_rate: f32,
    /// Evaporation rate for surface skin film (`1/s` at `drying_rate == 1.0`).
    pub skin_evap_rate: f32,
    /// Evaporation rate for deeply wicked porous fabric (`1/s` at `drying_rate == 1.0`).
    pub fabric_evap_rate: f32,
    /// Ground puddle drainage/evaporation rate (`1/s` at `drying_rate == 1.0`).
    pub puddle_drain_rate: f32,
    /// Maximum integration substep duration in seconds.
    pub max_substep_dt: f32,
    /// Maximum number of substeps executed per call to [`CharacterWetnessState::step`].
    pub max_substeps: u32,
}

impl Default for WetnessOdeParams {
    fn default() -> Self {
        Self {
            rain_intake_shoulder: 0.42,
            rain_intake_chest: 0.36,
            shoulder_to_clavicle_rate: 0.55,
            chest_to_clavicle_rate: 0.48,
            clavicle_overflow_threshold: 0.08,
            clavicle_to_cleavage_rate: 0.85,
            cleavage_to_bodice_rate: 0.72,
            cleavage_to_skirt_rate: 0.25,
            bodice_to_skirt_rate: 0.14,
            ground_puddle_gain_rate: 0.22,
            skin_evap_rate: 0.24,
            fabric_evap_rate: 0.045,
            puddle_drain_rate: 0.06,
            max_substep_dt: 0.05,
            max_substeps: 12,
        }
    }
}

/// ECS resource carrying global [`WetnessOdeParams`] for headless ticking.
#[cfg_attr(feature = "bevy-plugin", derive(Resource))]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct WetnessOdeConfig {
    /// Active ODE rate parameters.
    pub params: WetnessOdeParams,
}

/// Per-character dynamic wetness state updated by fixed-dt continuity flow equations.
#[cfg_attr(feature = "bevy-plugin", derive(Component))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharacterWetnessState {
    /// Overhead shelter occlusion (`0.0` fully exposed .. `1.0` fully sheltered).
    /// Modulates rain intake without freezing evaporation.
    pub sky_occlusion: f32,
    /// Configurable face exposure multiplier (`0.0` fully preserved .. `1.0` full intake).
    pub face_exposure_mask: f32,
    /// Facial skin wetness film in `[0.0, 1.0]`.
    pub face_wetness: f32,
    /// Shoulder surface wetness in `[0.0, 1.0]`.
    pub shoulder_wetness: f32,
    /// Upper chest surface wetness in `[0.0, 1.0]`.
    pub upper_chest_wetness: f32,
    /// Pooled water at the collarbone/clavicle hollow in `[0.0, 1.0]`.
    pub clavicle_pool: f32,
    /// Active downward channel runoff flux in `[0.0, 1.0]`.
    pub cleavage_channel_flux: f32,
    /// Porous garment saturation level wicked from channel runoff in `[0.0, 1.0]`.
    pub bodice_wicking_level: f32,
    /// Lower hem saturation accumulated from bodice creep and drips in `[0.0, 1.0]`.
    pub skirt_hem_wetness: f32,
    /// Local ground puddle wetness under the character in `[0.0, 1.0]`.
    pub ground_puddle_wetness: f32,
}

impl Default for CharacterWetnessState {
    fn default() -> Self {
        Self::dry()
    }
}

impl CharacterWetnessState {
    /// Constructs a completely dry character with default anime face preservation (`0.25`).
    #[must_use]
    pub const fn dry() -> Self {
        Self {
            sky_occlusion: 0.0,
            face_exposure_mask: 0.25,
            face_wetness: 0.0,
            shoulder_wetness: 0.0,
            upper_chest_wetness: 0.0,
            clavicle_pool: 0.0,
            cleavage_channel_flux: 0.0,
            bodice_wicking_level: 0.0,
            skirt_hem_wetness: 0.0,
            ground_puddle_wetness: 0.0,
        }
    }

    /// Sets `sky_occlusion` clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn with_shelter(mut self, sky_occlusion: f32) -> Self {
        self.sky_occlusion = clamp_finite(sky_occlusion, 0.0, 1.0);
        self
    }

    /// Sets `face_exposure_mask` clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn with_face_exposure_mask(mut self, face_exposure_mask: f32) -> Self {
        self.face_exposure_mask = clamp_finite(face_exposure_mask, 0.0, 1.0);
        self
    }

    /// Clamps every field to `[0.0, 1.0]` and eliminates any non-finite value.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            sky_occlusion: clamp_finite(self.sky_occlusion, 0.0, 1.0),
            face_exposure_mask: clamp_finite(self.face_exposure_mask, 0.0, 1.0),
            face_wetness: clamp_finite(self.face_wetness, 0.0, 1.0),
            shoulder_wetness: clamp_finite(self.shoulder_wetness, 0.0, 1.0),
            upper_chest_wetness: clamp_finite(self.upper_chest_wetness, 0.0, 1.0),
            clavicle_pool: clamp_finite(self.clavicle_pool, 0.0, 1.0),
            cleavage_channel_flux: clamp_finite(self.cleavage_channel_flux, 0.0, 1.0),
            bodice_wicking_level: clamp_finite(self.bodice_wicking_level, 0.0, 1.0),
            skirt_hem_wetness: clamp_finite(self.skirt_hem_wetness, 0.0, 1.0),
            ground_puddle_wetness: clamp_finite(self.ground_puddle_wetness, 0.0, 1.0),
        }
    }

    /// Returns `true` when every field is finite and inside `[0.0, 1.0]`.
    #[must_use]
    pub fn is_finite_and_bounded(&self) -> bool {
        let fields = [
            self.sky_occlusion,
            self.face_exposure_mask,
            self.face_wetness,
            self.shoulder_wetness,
            self.upper_chest_wetness,
            self.clavicle_pool,
            self.cleavage_channel_flux,
            self.bodice_wicking_level,
            self.skirt_hem_wetness,
            self.ground_puddle_wetness,
        ];
        fields
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }

    /// Returns the total summed wetness across all body and garment zones.
    #[must_use]
    pub fn total_moisture(&self) -> f32 {
        let s = self.sanitized();
        s.face_wetness
            + s.shoulder_wetness
            + s.upper_chest_wetness
            + s.clavicle_pool
            + s.cleavage_channel_flux
            + s.bodice_wicking_level
            + s.skirt_hem_wetness
    }

    /// Advances the wetness ODE using bounded fixed substeps for numerical stability.
    pub fn step(
        &mut self,
        dt_s: f32,
        rain_intensity: f32,
        base_drying_rate: f32,
        params: &WetnessOdeParams,
    ) {
        let total_dt = clamp_finite(dt_s, 0.0, 1.0);
        if total_dt <= 0.0 {
            *self = self.sanitized();
            return;
        }
        let max_sub = clamp_finite(params.max_substep_dt, 0.005, 0.25);
        let max_steps = params.max_substeps.clamp(1, 32);
        let needed = (total_dt / max_sub).ceil().clamp(1.0, max_steps as f32) as u32;
        let sub_dt = total_dt / needed as f32;
        for _ in 0..needed {
            self.step_single_dt(sub_dt, rain_intensity, base_drying_rate, params);
        }
    }

    /// Executes one bounded explicit continuity integration step.
    pub fn step_single_dt(
        &mut self,
        dt_s: f32,
        rain_intensity: f32,
        base_drying_rate: f32,
        params: &WetnessOdeParams,
    ) {
        let mut s = self.sanitized();
        let dt = clamp_finite(dt_s, 0.0, 0.25);
        let dry = clamp_finite(base_drying_rate, 0.0, 4.0);
        let intake_factor = effective_rain_intake(rain_intensity, s.sky_occlusion);

        // 1. Direct rainfall deposition onto exposed reservoirs.
        let face_in = intake_factor
            * s.face_exposure_mask
            * clamp_finite(params.rain_intake_shoulder, 0.0, 4.0)
            * dt;
        let shoulder_in = intake_factor * clamp_finite(params.rain_intake_shoulder, 0.0, 4.0) * dt;
        let chest_in = intake_factor * clamp_finite(params.rain_intake_chest, 0.0, 4.0) * dt;
        let puddle_in = intake_factor * clamp_finite(params.ground_puddle_gain_rate, 0.0, 4.0) * dt;

        s.face_wetness = (s.face_wetness + face_in).clamp(0.0, 1.0);
        s.shoulder_wetness = (s.shoulder_wetness + shoulder_in).clamp(0.0, 1.0);
        s.upper_chest_wetness = (s.upper_chest_wetness + chest_in).clamp(0.0, 1.0);
        s.ground_puddle_wetness = (s.ground_puddle_wetness + puddle_in).clamp(0.0, 1.0);

        // 2. Mass-conserving gravity-driven anatomical flow:
        //    shoulders + upper_chest -> clavicle_pool -> cleavage_channel_flux
        //    -> bodice_wicking_level -> skirt_hem_wetness.
        let (sh_after, clav_after_sh, _) = conservative_flux_transfer(
            s.shoulder_wetness,
            s.clavicle_pool,
            params.shoulder_to_clavicle_rate,
            dt,
        );
        s.shoulder_wetness = sh_after;
        s.clavicle_pool = clav_after_sh;

        let (ch_after, clav_after_ch, _) = conservative_flux_transfer(
            s.upper_chest_wetness,
            s.clavicle_pool,
            params.chest_to_clavicle_rate,
            dt,
        );
        s.upper_chest_wetness = ch_after;
        s.clavicle_pool = clav_after_ch;

        let threshold = clamp_finite(params.clavicle_overflow_threshold, 0.0, 0.95);
        let clav_excess = (s.clavicle_pool - threshold).max(0.0);
        if clav_excess > 0.0 {
            let max_rate = clamp_finite(params.clavicle_to_cleavage_rate, 0.0, 4.0);
            let raw_flow = clav_excess * max_rate * dt;
            let capacity = (1.0 - s.cleavage_channel_flux).max(0.0);
            let flow = raw_flow.min(clav_excess).min(capacity).max(0.0);
            s.clavicle_pool = (s.clavicle_pool - flow).clamp(0.0, 1.0);
            s.cleavage_channel_flux = (s.cleavage_channel_flux + flow).clamp(0.0, 1.0);
        }

        let (clv_after_b, bodice_after, _) = conservative_flux_transfer(
            s.cleavage_channel_flux,
            s.bodice_wicking_level,
            params.cleavage_to_bodice_rate,
            dt,
        );
        s.cleavage_channel_flux = clv_after_b;
        s.bodice_wicking_level = bodice_after;

        let (clv_after_s, skirt_after_clv, _) = conservative_flux_transfer(
            s.cleavage_channel_flux,
            s.skirt_hem_wetness,
            params.cleavage_to_skirt_rate,
            dt,
        );
        s.cleavage_channel_flux = clv_after_s;
        s.skirt_hem_wetness = skirt_after_clv;

        let (bodice_after_s, skirt_after_b, _) = conservative_flux_transfer(
            s.bodice_wicking_level,
            s.skirt_hem_wetness,
            params.bodice_to_skirt_rate,
            dt,
        );
        s.bodice_wicking_level = bodice_after_s;
        s.skirt_hem_wetness = skirt_after_b;

        // 3. Evaporation is NOT frozen by `sky_occlusion` so sheltered entities still dry.
        //    Surface skin evaporates faster than deeply wicked porous fabric.
        let skin_keep = (-clamp_finite(params.skin_evap_rate, 0.0, 4.0) * dry * dt).exp();
        let fabric_keep = (-clamp_finite(params.fabric_evap_rate, 0.0, 4.0) * dry * dt).exp();
        let puddle_keep = (-clamp_finite(params.puddle_drain_rate, 0.0, 4.0) * dry * dt).exp();

        s.face_wetness = (s.face_wetness * skin_keep).clamp(0.0, 1.0);
        s.shoulder_wetness = (s.shoulder_wetness * skin_keep).clamp(0.0, 1.0);
        s.upper_chest_wetness = (s.upper_chest_wetness * skin_keep).clamp(0.0, 1.0);
        s.clavicle_pool = (s.clavicle_pool * skin_keep).clamp(0.0, 1.0);
        s.cleavage_channel_flux = (s.cleavage_channel_flux * skin_keep).clamp(0.0, 1.0);
        s.bodice_wicking_level = (s.bodice_wicking_level * fabric_keep).clamp(0.0, 1.0);
        s.skirt_hem_wetness = (s.skirt_hem_wetness * fabric_keep).clamp(0.0, 1.0);
        s.ground_puddle_wetness = (s.ground_puddle_wetness * puddle_keep).clamp(0.0, 1.0);

        *self = s.sanitized();
    }
}

/// Computes effective rainfall intake factor modulated by overhead shelter occlusion.
#[must_use]
pub fn effective_rain_intake(rain_intensity: f32, sky_occlusion: f32) -> f32 {
    let rain = clamp_finite(rain_intensity, 0.0, 1.0);
    let occ = clamp_finite(sky_occlusion, 0.0, 1.0);
    (rain * (1.0 - occ)).clamp(0.0, 1.0)
}

/// Transfers non-negative moisture from `src` to `dst` without creating negative
/// moisture or overflowing `[0.0, 1.0]`. Returns `(new_src, new_dst, transferred)`.
#[must_use]
pub fn conservative_flux_transfer(src: f32, dst: f32, rate: f32, dt_s: f32) -> (f32, f32, f32) {
    let s = clamp_finite(src, 0.0, 1.0);
    let d = clamp_finite(dst, 0.0, 1.0);
    let r = clamp_finite(rate, 0.0, 4.0);
    let dt = clamp_finite(dt_s, 0.0, 0.25);
    let capacity = (1.0 - d).max(0.0);
    let desired = (s * r * dt).max(0.0);
    let transferred = desired.min(s).min(capacity).max(0.0);
    let new_src = (s - transferred).clamp(0.0, 1.0);
    let new_dst = (d + transferred).clamp(0.0, 1.0);
    (new_src, new_dst, transferred)
}
