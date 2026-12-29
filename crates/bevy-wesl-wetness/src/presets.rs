//! Eight physically grounded, clean-room wetness and weather material presets.

use serde::{Deserialize, Serialize};

use crate::WetnessPermutation;
use crate::uniforms::{
    IDENTITY_MAT4, PuddleOpticalConfig, PuddleUniforms, WeatherFxOpticalConfig, WeatherFxUniforms,
    WetnessMaterialUniforms, WetnessOpticalConfig,
};

/// Shader family backing a [`WetnessPreset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PresetDomain {
    /// Character skin, cloth, or satin boning wetness shader.
    Character,
    /// Wet cobblestone and Voronoi puddle shader.
    Ground,
    /// Wind-slanted rain streaks or branching lightning bolt shader.
    WeatherFx,
}

/// Built-in clean-room presets covering skin, garments, ground puddles, and storm FX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WetnessPreset {
    /// Baseline matte dry skin with zero clearcoat film.
    DrySkin,
    /// Matte anime face paired with glossy low-roughness clearcoat neck/collarbone/shoulders.
    AnimeFacePreservedWetSkin,
    /// Deeply darkened soaked black satin corset with sharp vertical boning specular ribs.
    SatinCorsetSoaked,
    /// Saturated damp crimson lace ruffles with Lagarde darkening and sheer boost hook.
    CrimsonLaceWet,
    /// Heavy damp matte wool outerwear showing porosity darkening and soft grazing sheen.
    MatteWoolCoatDamp,
    /// Darkened wet cobblestone street with pooled Voronoi raindrop impact ripples.
    WetCobblestonePuddle,
    /// Wind-slanted soft motion-blurred rain streak ribbons.
    SlantedRainStreak,
    /// HDR branching lightning bolt core and violet-blue corona emissive.
    LightningCore,
}

impl WetnessPreset {
    /// Exhaustive list of all eight built-in presets.
    pub const ALL: [Self; 8] = [
        Self::DrySkin,
        Self::AnimeFacePreservedWetSkin,
        Self::SatinCorsetSoaked,
        Self::CrimsonLaceWet,
        Self::MatteWoolCoatDamp,
        Self::WetCobblestonePuddle,
        Self::SlantedRainStreak,
        Self::LightningCore,
    ];

    /// Stable snake_case preset identifier.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::DrySkin => "dry_skin",
            Self::AnimeFacePreservedWetSkin => "anime_face_preserved_wet_skin",
            Self::SatinCorsetSoaked => "satin_corset_soaked",
            Self::CrimsonLaceWet => "crimson_lace_wet",
            Self::MatteWoolCoatDamp => "matte_wool_coat_damp",
            Self::WetCobblestonePuddle => "wet_cobblestone_puddle",
            Self::SlantedRainStreak => "slanted_rain_streak",
            Self::LightningCore => "lightning_core",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::DrySkin => "Dry Skin",
            Self::AnimeFacePreservedWetSkin => "Anime Face Preserved Wet Skin",
            Self::SatinCorsetSoaked => "Satin Corset Soaked",
            Self::CrimsonLaceWet => "Crimson Lace Wet",
            Self::MatteWoolCoatDamp => "Matte Wool Coat Damp",
            Self::WetCobblestonePuddle => "Wet Cobblestone Puddle",
            Self::SlantedRainStreak => "Slanted Rain Streak",
            Self::LightningCore => "Lightning Core",
        }
    }

    /// Target shader family for this preset.
    #[must_use]
    pub const fn domain(self) -> PresetDomain {
        match self {
            Self::DrySkin
            | Self::AnimeFacePreservedWetSkin
            | Self::SatinCorsetSoaked
            | Self::CrimsonLaceWet
            | Self::MatteWoolCoatDamp => PresetDomain::Character,
            Self::WetCobblestonePuddle => PresetDomain::Ground,
            Self::SlantedRainStreak | Self::LightningCore => PresetDomain::WeatherFx,
        }
    }

    /// Default validated WESL permutation paired with this preset.
    #[must_use]
    pub const fn default_permutation(self) -> WetnessPermutation {
        match self {
            Self::DrySkin | Self::AnimeFacePreservedWetSkin => WetnessPermutation::CharacterSkinHdr,
            Self::SatinCorsetSoaked => WetnessPermutation::CharacterSatinHdr,
            Self::CrimsonLaceWet | Self::MatteWoolCoatDamp => {
                WetnessPermutation::CharacterPorousHdr
            }
            Self::WetCobblestonePuddle => WetnessPermutation::GroundPuddlesRipplesHdr,
            Self::SlantedRainStreak => WetnessPermutation::WeatherRainStreaksHdr,
            Self::LightningCore => WetnessPermutation::WeatherLightningBoltLdr,
        }
    }

    /// Return the character wetness optical config for character-domain presets.
    #[must_use]
    pub const fn character_config(self) -> Option<WetnessOpticalConfig> {
        match self {
            Self::DrySkin => Some(WetnessOpticalConfig {
                base_albedo: [0.86, 0.70, 0.62],
                global_wetness: 0.0,
                clearcoat_ior: 1.333,
                film_roughness: 0.62,
                film_thickness: 0.0,
                face_suppression: 0.90,
                rivulet_speed: 0.0,
                rivulet_density: 10.0,
                droplet_size: 0.18,
                wake_roughness: 0.45,
                clavicle_pool_strength: 0.0,
                cleavage_channel_strength: 0.0,
                neckline_drip_handoff: 0.0,
                micro_normal_strength: 0.02,
                porosity: 0.25,
                darkening_floor: 0.85,
                saturation_boost: 0.05,
                damp_sheen_strength: 0.10,
                boning_rib_freq: 8.0,
                boning_spec_intensity: 0.25,
                boning_roughness: 0.35,
                seam_sharpness: 4.0,
                sheer_transmission_boost: 0.0,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                ambient_fill: 0.20,
                gravity_dir: [0.0, -1.0, 0.0],
                gravity_strength: 1.0,
                env_tint: [0.84, 0.86, 0.92],
                grazing_rim_boost: 0.12,
                face_mask_center_v: 0.14,
                face_mask_half_span: 0.12,
                neckline_v: 0.42,
                handoff_band: 0.08,
            }),
            Self::AnimeFacePreservedWetSkin => Some(WetnessOpticalConfig {
                base_albedo: [0.85, 0.68, 0.60],
                global_wetness: 0.88,
                clearcoat_ior: 1.333,
                film_roughness: 0.068,
                film_thickness: 1.25,
                face_suppression: 0.88,
                rivulet_speed: 0.72,
                rivulet_density: 14.0,
                droplet_size: 0.24,
                wake_roughness: 0.038,
                clavicle_pool_strength: 1.10,
                cleavage_channel_strength: 1.05,
                neckline_drip_handoff: 1.0,
                micro_normal_strength: 0.16,
                porosity: 0.30,
                darkening_floor: 0.72,
                saturation_boost: 0.18,
                damp_sheen_strength: 0.35,
                boning_rib_freq: 10.0,
                boning_spec_intensity: 0.40,
                boning_roughness: 0.22,
                seam_sharpness: 4.0,
                sheer_transmission_boost: 0.10,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                ambient_fill: 0.20,
                gravity_dir: [0.0, -1.0, 0.0],
                gravity_strength: 1.0,
                env_tint: [0.76, 0.84, 0.96],
                grazing_rim_boost: 0.42,
                face_mask_center_v: 0.14,
                face_mask_half_span: 0.12,
                neckline_v: 0.42,
                handoff_band: 0.08,
            }),
            Self::SatinCorsetSoaked => Some(WetnessOpticalConfig {
                base_albedo: [0.042, 0.040, 0.048],
                global_wetness: 0.94,
                clearcoat_ior: 1.333,
                film_roughness: 0.055,
                film_thickness: 1.40,
                face_suppression: 0.0,
                rivulet_speed: 0.58,
                rivulet_density: 16.0,
                droplet_size: 0.20,
                wake_roughness: 0.035,
                clavicle_pool_strength: 0.25,
                cleavage_channel_strength: 0.65,
                neckline_drip_handoff: 1.25,
                micro_normal_strength: 0.10,
                porosity: 0.32,
                darkening_floor: 0.28,
                saturation_boost: 0.22,
                damp_sheen_strength: 0.68,
                boning_rib_freq: 12.0,
                boning_spec_intensity: 2.15,
                boning_roughness: 0.075,
                seam_sharpness: 9.0,
                sheer_transmission_boost: 0.0,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.05,
                ambient_fill: 0.10,
                gravity_dir: [0.0, -1.0, 0.0],
                gravity_strength: 1.0,
                env_tint: [0.78, 0.84, 0.95],
                grazing_rim_boost: 0.55,
                face_mask_center_v: 0.10,
                face_mask_half_span: 0.05,
                neckline_v: 0.36,
                handoff_band: 0.10,
            }),
            Self::CrimsonLaceWet => Some(WetnessOpticalConfig {
                base_albedo: [0.56, 0.055, 0.085],
                global_wetness: 0.84,
                clearcoat_ior: 1.333,
                film_roughness: 0.18,
                film_thickness: 0.85,
                face_suppression: 0.0,
                rivulet_speed: 0.45,
                rivulet_density: 11.0,
                droplet_size: 0.19,
                wake_roughness: 0.08,
                clavicle_pool_strength: 0.20,
                cleavage_channel_strength: 0.30,
                neckline_drip_handoff: 1.10,
                micro_normal_strength: 0.08,
                porosity: 0.82,
                darkening_floor: 0.34,
                saturation_boost: 0.72,
                damp_sheen_strength: 0.64,
                boning_rib_freq: 8.0,
                boning_spec_intensity: 0.35,
                boning_roughness: 0.24,
                seam_sharpness: 3.0,
                sheer_transmission_boost: 0.62,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                ambient_fill: 0.16,
                gravity_dir: [0.0, -1.0, 0.0],
                gravity_strength: 1.0,
                env_tint: [0.85, 0.76, 0.82],
                grazing_rim_boost: 0.34,
                face_mask_center_v: 0.10,
                face_mask_half_span: 0.05,
                neckline_v: 0.40,
                handoff_band: 0.09,
            }),
            Self::MatteWoolCoatDamp => Some(WetnessOpticalConfig {
                base_albedo: [0.16, 0.18, 0.22],
                global_wetness: 0.62,
                clearcoat_ior: 1.333,
                film_roughness: 0.42,
                film_thickness: 0.45,
                face_suppression: 0.0,
                rivulet_speed: 0.28,
                rivulet_density: 7.0,
                droplet_size: 0.16,
                wake_roughness: 0.22,
                clavicle_pool_strength: 0.15,
                cleavage_channel_strength: 0.15,
                neckline_drip_handoff: 0.65,
                micro_normal_strength: 0.06,
                porosity: 0.92,
                darkening_floor: 0.30,
                saturation_boost: 0.38,
                damp_sheen_strength: 0.48,
                boning_rib_freq: 6.0,
                boning_spec_intensity: 0.15,
                boning_roughness: 0.40,
                seam_sharpness: 2.0,
                sheer_transmission_boost: 0.0,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                ambient_fill: 0.18,
                gravity_dir: [0.0, -1.0, 0.0],
                gravity_strength: 0.85,
                env_tint: [0.68, 0.74, 0.84],
                grazing_rim_boost: 0.22,
                face_mask_center_v: 0.10,
                face_mask_half_span: 0.05,
                neckline_v: 0.38,
                handoff_band: 0.10,
            }),
            Self::WetCobblestonePuddle | Self::SlantedRainStreak | Self::LightningCore => None,
        }
    }

    /// Return the ground puddle optical config for ground-domain presets.
    #[must_use]
    pub const fn puddle_config(self) -> Option<PuddleOpticalConfig> {
        match self {
            Self::WetCobblestonePuddle => Some(PuddleOpticalConfig {
                cobble_albedo: [0.20, 0.22, 0.26],
                wetness: 0.92,
                sky_lamp_tint: [0.66, 0.73, 0.86],
                fog_density: 0.052,
                puddle_height_threshold: 0.44,
                puddle_edge_softness: 0.08,
                puddle_ior: 1.333,
                cobble_porosity: 0.80,
                ripple_freq: 7.0,
                ripple_speed: 1.45,
                ripple_amp: 0.58,
                ldr_shoulder: 0.98,
            }),
            _ => None,
        }
    }

    /// Return the weather FX optical config for weather-FX-domain presets.
    #[must_use]
    pub const fn weather_fx_config(self) -> Option<WeatherFxOpticalConfig> {
        match self {
            Self::SlantedRainStreak => Some(WeatherFxOpticalConfig {
                wind_dir: [0.26, -0.95, 0.10],
                rain_density: 0.78,
                tint: [0.76, 0.84, 0.96],
                emissive_intensity: 1.15,
                streak_length: 0.92,
                streak_softness: 0.34,
                bolt_flash_phase: 0.0,
                ldr_shoulder: 0.98,
            }),
            Self::LightningCore => Some(WeatherFxOpticalConfig {
                wind_dir: [0.0, -1.0, 0.0],
                rain_density: 1.0,
                tint: [0.58, 0.72, 1.0],
                emissive_intensity: 8.5,
                streak_length: 1.4,
                streak_softness: 0.22,
                bolt_flash_phase: 0.92,
                ldr_shoulder: 0.96,
            }),
            _ => None,
        }
    }

    /// Pack character presets into default 256-byte GPU uniforms.
    #[must_use]
    pub fn to_wetness_uniforms(self) -> Option<WetnessMaterialUniforms> {
        let cfg = self.character_config()?;
        Some(WetnessMaterialUniforms::from_config(
            &cfg,
            IDENTITY_MAT4,
            [0.0, 1.4, 2.2],
            0.0,
            [0.35, 0.78, 0.52],
            1.4,
        ))
    }

    /// Pack ground puddle presets into default 160-byte GPU uniforms.
    #[must_use]
    pub fn to_puddle_uniforms(self) -> Option<PuddleUniforms> {
        let cfg = self.puddle_config()?;
        Some(PuddleUniforms::from_config(
            &cfg,
            IDENTITY_MAT4,
            [0.0, 1.7, 3.8],
            0.0,
            [0.25, 0.85, 0.45],
            1.2,
        ))
    }

    /// Pack weather FX presets into default 128-byte GPU uniforms.
    #[must_use]
    pub fn to_weather_fx_uniforms(self) -> Option<WeatherFxUniforms> {
        let cfg = self.weather_fx_config()?;
        Some(WeatherFxUniforms::from_config(
            &cfg,
            IDENTITY_MAT4,
            [0.0, 1.6, 3.0],
            0.0,
        ))
    }
}
