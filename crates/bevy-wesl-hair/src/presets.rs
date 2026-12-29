//! Six physically grounded, clean-room hair optical presets.

use serde::{Deserialize, Serialize};

use crate::uniforms::{HairMaterialUniforms, HairOpticalConfig};

/// Built-in hair color and scattering presets with zero proprietary IP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HairPreset {
    /// High-eumelanin jet black with crisp cool specular cuticle band.
    JetBlack,
    /// Warm espresso brown with subtle pheomelanin secondary bounce.
    EspressoBrown,
    /// Low-melanin platinum silver with broad luminous R/TT scattering.
    PlatinumSilver,
    /// Rich crimson auburn dominated by pheomelanin warmth.
    CrimsonAuburn,
    /// Stylized rose pink dye with bright tinted TRT lobe and angel ring.
    RosePink,
    /// Deep indigo violet dye with cool rim scatter and high contrast ring.
    IndigoViolet,
}

impl HairPreset {
    /// Exhaustive list of all six built-in hair presets.
    pub const ALL: [Self; 6] = [
        Self::JetBlack,
        Self::EspressoBrown,
        Self::PlatinumSilver,
        Self::CrimsonAuburn,
        Self::RosePink,
        Self::IndigoViolet,
    ];

    /// Stable snake_case preset identifier.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::JetBlack => "jet_black",
            Self::EspressoBrown => "espresso_brown",
            Self::PlatinumSilver => "platinum_silver",
            Self::CrimsonAuburn => "crimson_auburn",
            Self::RosePink => "rose_pink",
            Self::IndigoViolet => "indigo_violet",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::JetBlack => "Jet Black",
            Self::EspressoBrown => "Espresso Brown",
            Self::PlatinumSilver => "Platinum Silver",
            Self::CrimsonAuburn => "Crimson Auburn",
            Self::RosePink => "Rose Pink",
            Self::IndigoViolet => "Indigo Violet",
        }
    }

    /// Construct the physically grounded [`HairOpticalConfig`] for this preset.
    #[must_use]
    pub const fn config(self) -> HairOpticalConfig {
        match self {
            Self::JetBlack => HairOpticalConfig {
                root_color: [0.018, 0.018, 0.024],
                tip_color: [0.042, 0.044, 0.056],
                tint_color: [0.22, 0.25, 0.34],
                melanin: 0.96,
                pheomelanin: 0.06,
                scatter_weight: 0.22,
                cuticle_tilt_rad: 0.058,
                r_scale: 0.72,
                r_exponent: 68.0,
                r_shift: -0.07,
                trt_scale: 0.38,
                trt_exponent: 28.0,
                trt_shift: 0.09,
                tt_scale: 0.20,
                tt_exponent: 20.0,
                angel_ring_intensity: 0.62,
                angel_ring_shift: 0.07,
                angel_ring_exponent: 38.0,
                angel_ring_wrap: 0.58,
                flow_strength: 0.85,
                strand_width_m: 0.004,
                strand_depth_ao: 0.72,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                grazing_rim_boost: 0.32,
                ambient_fill: 0.14,
            },
            Self::EspressoBrown => HairOpticalConfig {
                root_color: [0.06, 0.032, 0.018],
                tip_color: [0.16, 0.092, 0.052],
                tint_color: [0.46, 0.24, 0.12],
                melanin: 0.74,
                pheomelanin: 0.30,
                scatter_weight: 0.44,
                cuticle_tilt_rad: 0.065,
                r_scale: 0.58,
                r_exponent: 48.0,
                r_shift: -0.06,
                trt_scale: 0.68,
                trt_exponent: 24.0,
                trt_shift: 0.10,
                tt_scale: 0.42,
                tt_exponent: 18.0,
                angel_ring_intensity: 0.50,
                angel_ring_shift: 0.08,
                angel_ring_exponent: 32.0,
                angel_ring_wrap: 0.64,
                flow_strength: 0.85,
                strand_width_m: 0.004,
                strand_depth_ao: 0.62,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                grazing_rim_boost: 0.28,
                ambient_fill: 0.18,
            },
            Self::PlatinumSilver => HairOpticalConfig {
                root_color: [0.48, 0.49, 0.54],
                tip_color: [0.80, 0.82, 0.88],
                tint_color: [0.86, 0.90, 0.98],
                melanin: 0.08,
                pheomelanin: 0.05,
                scatter_weight: 0.82,
                cuticle_tilt_rad: 0.062,
                r_scale: 0.62,
                r_exponent: 54.0,
                r_shift: -0.055,
                trt_scale: 0.74,
                trt_exponent: 26.0,
                trt_shift: 0.095,
                tt_scale: 0.78,
                tt_exponent: 14.0,
                angel_ring_intensity: 0.48,
                angel_ring_shift: 0.075,
                angel_ring_exponent: 30.0,
                angel_ring_wrap: 0.72,
                flow_strength: 0.80,
                strand_width_m: 0.004,
                strand_depth_ao: 0.50,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.96,
                hdr_exposure: 0.95,
                grazing_rim_boost: 0.36,
                ambient_fill: 0.24,
            },
            Self::CrimsonAuburn => HairOpticalConfig {
                root_color: [0.16, 0.024, 0.018],
                tip_color: [0.44, 0.085, 0.048],
                tint_color: [0.78, 0.18, 0.10],
                melanin: 0.42,
                pheomelanin: 0.88,
                scatter_weight: 0.64,
                cuticle_tilt_rad: 0.068,
                r_scale: 0.56,
                r_exponent: 44.0,
                r_shift: -0.062,
                trt_scale: 0.86,
                trt_exponent: 22.0,
                trt_shift: 0.11,
                tt_scale: 0.62,
                tt_exponent: 16.0,
                angel_ring_intensity: 0.54,
                angel_ring_shift: 0.085,
                angel_ring_exponent: 28.0,
                angel_ring_wrap: 0.66,
                flow_strength: 0.88,
                strand_width_m: 0.004,
                strand_depth_ao: 0.60,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                grazing_rim_boost: 0.30,
                ambient_fill: 0.18,
            },
            Self::RosePink => HairOpticalConfig {
                root_color: [0.48, 0.18, 0.28],
                tip_color: [0.84, 0.42, 0.56],
                tint_color: [0.98, 0.56, 0.72],
                melanin: 0.18,
                pheomelanin: 0.55,
                scatter_weight: 0.76,
                cuticle_tilt_rad: 0.064,
                r_scale: 0.60,
                r_exponent: 50.0,
                r_shift: -0.058,
                trt_scale: 0.82,
                trt_exponent: 24.0,
                trt_shift: 0.105,
                tt_scale: 0.68,
                tt_exponent: 15.0,
                angel_ring_intensity: 0.66,
                angel_ring_shift: 0.08,
                angel_ring_exponent: 34.0,
                angel_ring_wrap: 0.70,
                flow_strength: 0.82,
                strand_width_m: 0.004,
                strand_depth_ao: 0.54,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.96,
                hdr_exposure: 0.98,
                grazing_rim_boost: 0.34,
                ambient_fill: 0.22,
            },
            Self::IndigoViolet => HairOpticalConfig {
                root_color: [0.055, 0.032, 0.16],
                tip_color: [0.22, 0.14, 0.48],
                tint_color: [0.48, 0.34, 0.92],
                melanin: 0.66,
                pheomelanin: 0.18,
                scatter_weight: 0.56,
                cuticle_tilt_rad: 0.062,
                r_scale: 0.66,
                r_exponent: 58.0,
                r_shift: -0.065,
                trt_scale: 0.78,
                trt_exponent: 26.0,
                trt_shift: 0.10,
                tt_scale: 0.50,
                tt_exponent: 18.0,
                angel_ring_intensity: 0.64,
                angel_ring_shift: 0.075,
                angel_ring_exponent: 36.0,
                angel_ring_wrap: 0.62,
                flow_strength: 0.85,
                strand_width_m: 0.004,
                strand_depth_ao: 0.66,
                alpha_cutoff: 0.18,
                ldr_shoulder: 0.98,
                hdr_exposure: 1.0,
                grazing_rim_boost: 0.38,
                ambient_fill: 0.16,
            },
        }
    }

    /// Pack this preset into default GPU uniforms for headless registration or inspection.
    #[must_use]
    pub fn to_uniforms(self) -> HairMaterialUniforms {
        let cfg = self.config();
        HairMaterialUniforms::from_config(
            &cfg,
            HairMaterialUniforms::default().view_proj,
            [0.0, 1.4, 2.2],
            [0.35, 0.78, 0.52],
            1.25,
        )
    }
}
