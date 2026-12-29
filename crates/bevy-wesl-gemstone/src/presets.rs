//! Physically grounded gemstone optical presets (RI, Cauchy dispersion, specific
//! gravity, Beer-Lambert spectral absorption, and c-axis pleochroism).

use serde::{Deserialize, Serialize};

use crate::uniforms::{
    DEFAULT_AMBIENT_IOR, DEFAULT_DESKTOP_BOUNCES, DEFAULT_WEBGL2_BOUNCES, GemstonePlaneUniforms,
    GemstoneUniformConfig,
};

/// Canonical optical mineral presets bundled with `bevy-wesl-gemstone`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GemstoneOpticalPreset {
    /// Diamond (`n_d = 2.4175`, `n_F - n_C = 0.044`, SG `3.52`).
    Diamond,
    /// Corundum Ruby (`n_d = 1.766`, `n_F - n_C = 0.018`, SG `4.00`).
    Ruby,
    /// Corundum Sapphire (`n_d = 1.766`, `n_F - n_C = 0.018`, SG `4.00`).
    Sapphire,
    /// Beryl Emerald (`n_d = 1.577`, `n_F - n_C = 0.014`, SG `2.72`).
    Emerald,
    /// Rock Crystal Quartz (`n_d = 1.544`, `n_F - n_C = 0.013`, SG `2.65`).
    Quartz,
    /// High Zircon (`n_d = 1.925`, `n_F - n_C = 0.039`, SG `4.68`).
    Zircon,
    /// Zoisite Tanzanite (`n_d = 1.692`, `n_F - n_C = 0.030`, SG `3.35`, strong pleochroism).
    Tanzanite,
    /// Silicon Carbide Moissanite (`n_d = 2.654`, `n_F - n_C = 0.104`, SG `3.22`).
    Moissanite,
}

/// Complete optical constants for a mineral preset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GemstoneOpticalSpec {
    /// Stable lowercase preset key.
    pub key: &'static str,
    /// Nominal refractive index at sodium D-line (`589.3 nm`).
    pub ior_d: f32,
    /// Abbe-range dispersion (`n_F - n_C` between `486.1 nm` and `656.3 nm`).
    pub dispersion_fc: f32,
    /// Cauchy base term `B0`.
    pub cauchy_b0: f32,
    /// Cauchy dispersion term `B1` (`um^2`).
    pub cauchy_b1: f32,
    /// Specific gravity (`g/cm^3`).
    pub specific_gravity: f32,
    /// Ordinary-ray Beer-Lambert RGB absorption coefficients.
    pub absorption_rgb: [f32; 3],
    /// Extraordinary-ray Beer-Lambert RGB absorption coefficients for c-axis pleochroism.
    pub pleochroic_rgb: [f32; 3],
    /// Pleochroic blend strength (`[0.0, 1.0]`).
    pub pleochroic_strength: f32,
    /// Default optical c-axis direction vector.
    pub c_axis: [f32; 3],
    /// Suggested HDR exposure multiplier for studio lighting.
    pub recommended_exposure: f32,
}

impl GemstoneOpticalPreset {
    /// All eight built-in mineral presets in deterministic order.
    pub const ALL: [Self; 8] = [
        Self::Diamond,
        Self::Ruby,
        Self::Sapphire,
        Self::Emerald,
        Self::Quartz,
        Self::Zircon,
        Self::Tanzanite,
        Self::Moissanite,
    ];

    /// Stable lowercase preset identifier.
    #[must_use]
    pub const fn key(self) -> &'static str {
        self.spec().key
    }

    /// Physical optical constants for this preset.
    #[must_use]
    pub const fn spec(self) -> GemstoneOpticalSpec {
        match self {
            // Cauchy fit: B1 = dispersion_fc / (1/0.4861^2 - 1/0.6563^2), B0 = ior_d - B1 / 0.5893^2.
            Self::Diamond => GemstoneOpticalSpec {
                key: "diamond",
                ior_d: 2.4175,
                dispersion_fc: 0.044,
                cauchy_b0: 2.3512,
                cauchy_b1: 0.02303,
                specific_gravity: 3.52,
                absorption_rgb: [0.015, 0.015, 0.018],
                pleochroic_rgb: [0.015, 0.015, 0.018],
                pleochroic_strength: 0.0,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.05,
            },
            Self::Ruby => GemstoneOpticalSpec {
                key: "ruby",
                ior_d: 1.766,
                dispersion_fc: 0.018,
                cauchy_b0: 1.7389,
                cauchy_b1: 0.00942,
                specific_gravity: 4.00,
                absorption_rgb: [0.08, 1.85, 1.65],
                pleochroic_rgb: [0.12, 2.35, 1.15],
                pleochroic_strength: 0.45,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.25,
            },
            Self::Sapphire => GemstoneOpticalSpec {
                key: "sapphire",
                ior_d: 1.766,
                dispersion_fc: 0.018,
                cauchy_b0: 1.7389,
                cauchy_b1: 0.00942,
                specific_gravity: 4.00,
                absorption_rgb: [2.10, 0.92, 0.10],
                pleochroic_rgb: [1.95, 0.52, 0.14],
                pleochroic_strength: 0.55,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.28,
            },
            Self::Emerald => GemstoneOpticalSpec {
                key: "emerald",
                ior_d: 1.577,
                dispersion_fc: 0.014,
                cauchy_b0: 1.5559,
                cauchy_b1: 0.00733,
                specific_gravity: 2.72,
                absorption_rgb: [1.65, 0.14, 1.10],
                pleochroic_rgb: [1.85, 0.18, 0.62],
                pleochroic_strength: 0.48,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.20,
            },
            Self::Quartz => GemstoneOpticalSpec {
                key: "quartz",
                ior_d: 1.544,
                dispersion_fc: 0.013,
                cauchy_b0: 1.5244,
                cauchy_b1: 0.00680,
                specific_gravity: 2.65,
                absorption_rgb: [0.02, 0.02, 0.025],
                pleochroic_rgb: [0.02, 0.02, 0.025],
                pleochroic_strength: 0.0,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.0,
            },
            Self::Zircon => GemstoneOpticalSpec {
                key: "zircon",
                ior_d: 1.925,
                dispersion_fc: 0.039,
                cauchy_b0: 1.8662,
                cauchy_b1: 0.02041,
                specific_gravity: 4.68,
                absorption_rgb: [0.22, 0.09, 0.05],
                pleochroic_rgb: [0.28, 0.12, 0.05],
                pleochroic_strength: 0.18,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.10,
            },
            Self::Tanzanite => GemstoneOpticalSpec {
                key: "tanzanite",
                ior_d: 1.692,
                dispersion_fc: 0.030,
                cauchy_b0: 1.6468,
                cauchy_b1: 0.01570,
                specific_gravity: 3.35,
                absorption_rgb: [1.45, 1.05, 0.12],
                pleochroic_rgb: [0.35, 1.75, 0.25],
                pleochroic_strength: 0.85,
                c_axis: [0.85, 0.5268, 0.0],
                recommended_exposure: 1.32,
            },
            Self::Moissanite => GemstoneOpticalSpec {
                key: "moissanite",
                ior_d: 2.654,
                dispersion_fc: 0.104,
                cauchy_b0: 2.4972,
                cauchy_b1: 0.05444,
                specific_gravity: 3.22,
                absorption_rgb: [0.025, 0.020, 0.035],
                pleochroic_rgb: [0.035, 0.022, 0.040],
                pleochroic_strength: 0.08,
                c_axis: [0.0, 1.0, 0.0],
                recommended_exposure: 1.02,
            },
        }
    }

    /// Build a [`GemstoneUniformConfig`] initialized from this mineral preset.
    #[must_use]
    pub const fn to_uniform_config(self, webgl2_ldr: bool) -> GemstoneUniformConfig {
        let s = self.spec();
        GemstoneUniformConfig {
            plane_count: 0,
            mandrel_count: 0,
            b0: s.cauchy_b0,
            b1: s.cauchy_b1,
            absorption_rgb: s.absorption_rgb,
            pleochroic_rgb: s.pleochroic_rgb,
            pleochroic_strength: s.pleochroic_strength,
            c_axis: s.c_axis,
            max_bounces: if webgl2_ldr {
                DEFAULT_WEBGL2_BOUNCES
            } else {
                DEFAULT_DESKTOP_BOUNCES
            },
            ldr_clamp: if webgl2_ldr { 0.96 } else { 1.0 },
            ambient_ior: DEFAULT_AMBIENT_IOR,
            path_scale: 1.0,
            env_roughness: 0.12,
            exposure: s.recommended_exposure,
            use_schlick: webgl2_ldr,
            sun_dir: [0.35, 0.85, 0.39],
            sun_intensity: 3.6,
        }
    }

    /// Build a [`GemstonePlaneUniforms`] initialized from this mineral preset.
    #[must_use]
    pub const fn to_uniforms(self, webgl2_ldr: bool) -> GemstonePlaneUniforms {
        GemstonePlaneUniforms::from_config(&self.to_uniform_config(webgl2_ldr))
    }

    /// Compute the Cauchy refractive index at `lambda_nm`.
    #[must_use]
    pub fn ior_at(self, lambda_nm: f32) -> f32 {
        let s = self.spec();
        let lambda_um = (lambda_nm * 0.001).max(0.2);
        (s.cauchy_b0 + s.cauchy_b1 / (lambda_um * lambda_um)).max(1.0)
    }

    /// Compute the critical angle in radians for internal rays exiting into `ambient_ior`.
    #[must_use]
    pub fn critical_angle_rad(self, lambda_nm: f32, ambient_ior: f32) -> f32 {
        let n = self.ior_at(lambda_nm).max(1.0);
        let ratio = (ambient_ior.max(1.0) / n).clamp(0.0, 1.0);
        ratio.asin()
    }
}
