//! Hierarchical 2D CDF importance-sampling NEE tables built directly over
//! upstream `bevy::light` atmosphere, environment-map, and analytic light components.

use core::f32::consts::PI;

use bevy::light::{
    Atmosphere, DirectionalLight, EnvironmentMapLight, PointLight, RectLight, SpotLight,
    light_consts,
};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::SolariError;

/// Canonical planetary arenas driving atmosphere and environment-map CDF presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlanetaryArena {
    /// Orbital research station under stark cold starlight and glass-bay rect fills.
    HertaSpaceStation,
    /// Snowbound bastion planet with crisp ice albedo and low amber sun angle.
    JariloVI,
    /// Floating verdant ark bathed in jade atmospheric haze and lantern clusters.
    XianzhouLuofu,
    /// Neon-lit dreamscape metropolitan sky with high-contrast magenta/gold area lights.
    Penacony,
}

impl PlanetaryArena {
    /// Ordered list of every supported planetary arena.
    pub const ALL: [Self; 4] = [
        Self::HertaSpaceStation,
        Self::JariloVI,
        Self::XianzhouLuofu,
        Self::Penacony,
    ];

    /// Stable lowercase identifier for deterministic digests and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta_space_station",
            Self::JariloVI => "jarilo_vi",
            Self::XianzhouLuofu => "xianzhou_luofu",
            Self::Penacony => "penacony",
        }
    }
}

/// Real upstream `bevy::light` descriptor bundle calibrated for a planetary arena.
#[derive(Clone)]
pub struct PlanetaryLightingPreset {
    /// Arena represented by this preset.
    pub arena: PlanetaryArena,
    /// Upstream Bevy 0.20.1 planetary atmosphere component.
    pub atmosphere: Atmosphere,
    /// Upstream Bevy 0.20.1 environment-map light component.
    pub environment_map: EnvironmentMapLight,
    /// Upstream Bevy 0.20.1 directional key light component.
    pub key_light: DirectionalLight,
    /// Upstream Bevy 0.20.1 point accent light components.
    pub accent_points: Vec<PointLight>,
    /// Upstream Bevy 0.20.1 rectangular area light components.
    pub area_rects: Vec<RectLight>,
    /// Upstream Bevy 0.20.1 spot accent light components.
    pub spot_accents: Vec<SpotLight>,
    /// Normalized world-space key light direction used when synthesizing sky radiance.
    pub key_sun_direction: [f32; 3],
    /// Linear RGB tint applied to the synthesized solar lobe.
    pub key_sun_rgb: [f32; 3],
    /// Linear RGB zenith sky radiance tint.
    pub zenith_rgb: [f32; 3],
    /// Linear RGB horizon sky radiance tint.
    pub horizon_rgb: [f32; 3],
    /// Linear RGB ground bounce tint.
    pub ground_rgb: [f32; 3],
}

fn normalize_dir(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1.0e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// Construct a calibrated upstream `bevy::light` lighting bundle for `arena`.
#[must_use]
pub fn planetary_lighting_preset(arena: PlanetaryArena) -> PlanetaryLightingPreset {
    match arena {
        PlanetaryArena::HertaSpaceStation => PlanetaryLightingPreset {
            arena,
            atmosphere: Atmosphere {
                inner_radius: 1_200_000.0,
                outer_radius: 1_215_000.0,
                ground_albedo: Vec3::new(0.18, 0.22, 0.30),
                medium: Default::default(),
            },
            environment_map: EnvironmentMapLight {
                intensity: 380.0,
                ..Default::default()
            },
            key_light: DirectionalLight {
                illuminance: light_consts::lux::RAW_SUNLIGHT * 0.22,
                shadow_maps_enabled: true,
                contact_shadows_enabled: true,
                ..Default::default()
            },
            accent_points: vec![
                PointLight {
                    intensity: 48_000.0,
                    range: 28.0,
                    radius: 0.45,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
                PointLight {
                    intensity: 32_000.0,
                    range: 22.0,
                    radius: 0.35,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
            ],
            area_rects: vec![RectLight {
                intensity: 140_000.0,
                width: 8.0,
                height: 3.5,
                range: 36.0,
                ..Default::default()
            }],
            spot_accents: vec![SpotLight {
                intensity: 65_000.0,
                range: 30.0,
                radius: 0.25,
                shadow_maps_enabled: false,
                ..Default::default()
            }],
            key_sun_direction: normalize_dir([0.55, 0.42, 0.72]),
            key_sun_rgb: [0.88, 0.94, 1.0],
            zenith_rgb: [0.02, 0.04, 0.11],
            horizon_rgb: [0.16, 0.26, 0.46],
            ground_rgb: [0.05, 0.07, 0.12],
        },
        PlanetaryArena::JariloVI => PlanetaryLightingPreset {
            arena,
            atmosphere: Atmosphere {
                inner_radius: 6_180_000.0,
                outer_radius: 6_285_000.0,
                ground_albedo: Vec3::new(0.72, 0.78, 0.86),
                medium: Default::default(),
            },
            environment_map: EnvironmentMapLight {
                intensity: 640.0,
                ..Default::default()
            },
            key_light: DirectionalLight {
                illuminance: light_consts::lux::FULL_DAYLIGHT,
                shadow_maps_enabled: true,
                contact_shadows_enabled: true,
                ..Default::default()
            },
            accent_points: vec![PointLight {
                intensity: 85_000.0,
                range: 24.0,
                radius: 0.5,
                shadow_maps_enabled: false,
                ..Default::default()
            }],
            area_rects: vec![RectLight {
                intensity: 90_000.0,
                width: 4.5,
                height: 2.5,
                range: 28.0,
                ..Default::default()
            }],
            spot_accents: vec![SpotLight {
                intensity: 120_000.0,
                range: 42.0,
                radius: 0.3,
                shadow_maps_enabled: false,
                ..Default::default()
            }],
            key_sun_direction: normalize_dir([-0.64, 0.31, 0.70]),
            key_sun_rgb: [1.0, 0.90, 0.76],
            zenith_rgb: [0.18, 0.28, 0.48],
            horizon_rgb: [0.58, 0.68, 0.82],
            ground_rgb: [0.42, 0.48, 0.56],
        },
        PlanetaryArena::XianzhouLuofu => PlanetaryLightingPreset {
            arena,
            atmosphere: Atmosphere {
                inner_radius: 4_850_000.0,
                outer_radius: 4_965_000.0,
                ground_albedo: Vec3::new(0.24, 0.34, 0.28),
                medium: Default::default(),
            },
            environment_map: EnvironmentMapLight {
                intensity: 520.0,
                ..Default::default()
            },
            key_light: DirectionalLight {
                illuminance: light_consts::lux::OVERCAST_DAY * 12.0,
                shadow_maps_enabled: true,
                contact_shadows_enabled: true,
                ..Default::default()
            },
            accent_points: vec![
                PointLight {
                    intensity: 42_000.0,
                    range: 18.0,
                    radius: 0.4,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
                PointLight {
                    intensity: 38_000.0,
                    range: 18.0,
                    radius: 0.4,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
                PointLight {
                    intensity: 54_000.0,
                    range: 20.0,
                    radius: 0.5,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
            ],
            area_rects: vec![RectLight {
                intensity: 110_000.0,
                width: 6.0,
                height: 2.2,
                range: 30.0,
                ..Default::default()
            }],
            spot_accents: Vec::new(),
            key_sun_direction: normalize_dir([0.38, 0.62, -0.69]),
            key_sun_rgb: [1.0, 0.93, 0.78],
            zenith_rgb: [0.14, 0.30, 0.28],
            horizon_rgb: [0.46, 0.62, 0.54],
            ground_rgb: [0.10, 0.16, 0.13],
        },
        PlanetaryArena::Penacony => PlanetaryLightingPreset {
            arena,
            atmosphere: Atmosphere {
                inner_radius: 5_400_000.0,
                outer_radius: 5_510_000.0,
                ground_albedo: Vec3::new(0.28, 0.18, 0.34),
                medium: Default::default(),
            },
            environment_map: EnvironmentMapLight {
                intensity: 490.0,
                ..Default::default()
            },
            key_light: DirectionalLight {
                illuminance: light_consts::lux::CIVIL_TWILIGHT * 900.0,
                shadow_maps_enabled: true,
                contact_shadows_enabled: true,
                ..Default::default()
            },
            accent_points: vec![
                PointLight {
                    intensity: 95_000.0,
                    range: 26.0,
                    radius: 0.6,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
                PointLight {
                    intensity: 115_000.0,
                    range: 30.0,
                    radius: 0.75,
                    shadow_maps_enabled: false,
                    ..Default::default()
                },
            ],
            area_rects: vec![
                RectLight {
                    intensity: 260_000.0,
                    width: 10.0,
                    height: 4.0,
                    range: 48.0,
                    ..Default::default()
                },
                RectLight {
                    intensity: 210_000.0,
                    width: 7.5,
                    height: 3.0,
                    range: 42.0,
                    ..Default::default()
                },
            ],
            spot_accents: vec![SpotLight {
                intensity: light_consts::lumens::VERY_LARGE_CINEMA_LIGHT * 0.18,
                range: 40.0,
                radius: 0.35,
                shadow_maps_enabled: false,
                ..Default::default()
            }],
            key_sun_direction: normalize_dir([-0.42, 0.24, -0.87]),
            key_sun_rgb: [1.0, 0.76, 0.42],
            zenith_rgb: [0.09, 0.05, 0.22],
            horizon_rgb: [0.62, 0.24, 0.56],
            ground_rgb: [0.14, 0.08, 0.18],
        },
    }
}

/// Direction and normalized probability returned from sampling [`EnvMapCdf2D`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnvMapSample {
    /// Sampled equirectangular column index.
    pub texel_x: usize,
    /// Sampled equirectangular row index.
    pub texel_y: usize,
    /// Unit world-space direction vector pointing toward the sampled texel center.
    pub direction: [f32; 3],
    /// Normalized discrete probability mass of the selected texel.
    pub pdf: f32,
}

/// Normalized hierarchical 2D CDF table for environment-map NEE importance sampling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvMapCdf2D {
    /// Source planetary arena.
    pub arena: PlanetaryArena,
    /// Equirectangular grid width.
    pub width: usize,
    /// Equirectangular grid height.
    pub height: usize,
    /// Marginal CDF across rows (`len == height`, monotonic, ends at `1.0`).
    pub marginal_cdf: Vec<f32>,
    /// Row-major conditional CDFs (`len == height * width`, each row monotonic, ends at `1.0`).
    pub conditional_cdfs: Vec<f32>,
    /// Normalized discrete probability mass per texel (`sum == 1.0`).
    pub pdf_table: Vec<f32>,
    /// Total solid-angle-weighted luminance before normalization.
    pub total_luminance: f32,
    /// Upstream `Atmosphere::inner_radius` captured from the source preset.
    pub atmosphere_inner_radius_m: f32,
    /// Upstream `Atmosphere::outer_radius` captured from the source preset.
    pub atmosphere_outer_radius_m: f32,
    /// Upstream `EnvironmentMapLight::intensity` captured from the source preset.
    pub envmap_intensity: f32,
    /// Upstream `DirectionalLight::illuminance` captured from the source preset.
    pub key_illuminance_lux: f32,
    /// Count of upstream `PointLight` accents attached to the preset.
    pub point_light_count: usize,
    /// Count of upstream `RectLight` area lights attached to the preset.
    pub rect_light_count: usize,
    /// Count of upstream `SpotLight` accents attached to the preset.
    pub spot_light_count: usize,
}

fn texel_direction(x: usize, y: usize, width: usize, height: usize) -> ([f32; 3], f32) {
    let u = (x as f32 + 0.5) / (width as f32);
    let v = (y as f32 + 0.5) / (height as f32);
    let phi = u * 2.0 * PI;
    let theta = v * PI;
    let sin_theta = theta.sin().max(1.0e-6);
    let cos_theta = theta.cos();
    let dir = [sin_theta * phi.cos(), cos_theta, sin_theta * phi.sin()];
    (dir, sin_theta)
}

fn rgb_luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn binary_search_cdf(cdf: &[f32], target: f32) -> usize {
    let idx = cdf.partition_point(|&c| c < target);
    idx.min(cdf.len().saturating_sub(1))
}

impl EnvMapCdf2D {
    /// Build a normalized 2D CDF table from explicit row-major luminance values.
    pub fn build_from_radiance(
        arena: PlanetaryArena,
        width: usize,
        height: usize,
        luminance: &[f32],
        preset: &PlanetaryLightingPreset,
    ) -> Result<Self, SolariError> {
        if width == 0 || height == 0 {
            return Err(SolariError::InvalidCdfInput(
                "CDF dimensions must be non-zero",
            ));
        }
        let expected_len = width
            .checked_mul(height)
            .ok_or(SolariError::ArithmeticOverflow("envmap texel count"))?;
        if luminance.len() != expected_len {
            return Err(SolariError::InvalidCdfInput(
                "luminance slice length must equal width * height",
            ));
        }

        let mut weighted = vec![0.0_f64; expected_len];
        let mut row_totals = vec![0.0_f64; height];
        let mut grand_total = 0.0_f64;

        for (y, row_total) in row_totals.iter_mut().enumerate() {
            let v = (y as f64 + 0.5) / (height as f64);
            let sin_theta = (v * core::f64::consts::PI).sin().max(1.0e-6);
            let mut row_sum = 0.0_f64;
            for x in 0..width {
                let idx = y * width + x;
                let lum = luminance[idx];
                if !lum.is_finite() || lum < 0.0 {
                    return Err(SolariError::InvalidCdfInput(
                        "luminance values must be finite and non-negative",
                    ));
                }
                let w = (lum as f64) * sin_theta;
                weighted[idx] = w;
                row_sum += w;
            }
            *row_total = row_sum;
            grand_total += row_sum;
        }

        if !grand_total.is_finite() || grand_total <= 0.0 {
            return Err(SolariError::InvalidCdfInput(
                "total weighted luminance must be strictly positive",
            ));
        }
        let total_luminance = grand_total as f32;
        if !total_luminance.is_finite() || total_luminance <= 0.0 {
            return Err(SolariError::InvalidCdfInput(
                "total weighted luminance must fit in finite positive f32",
            ));
        }

        let mut marginal_cdf = Vec::with_capacity(height);
        let mut conditional_cdfs = Vec::with_capacity(expected_len);
        let mut pdf_table = Vec::with_capacity(expected_len);

        let mut marginal_acc = 0.0_f64;
        for (y, &row_sum) in row_totals.iter().enumerate() {
            marginal_acc += row_sum / grand_total;
            marginal_cdf.push(if y + 1 == height {
                1.0
            } else {
                marginal_acc.clamp(0.0, 1.0) as f32
            });

            let mut cond_acc = 0.0_f64;
            for x in 0..width {
                let idx = y * width + x;
                let w = weighted[idx];
                pdf_table.push((w / grand_total) as f32);
                let step = if row_sum > 0.0 {
                    w / row_sum
                } else {
                    1.0 / (width as f64)
                };
                cond_acc += step;
                conditional_cdfs.push(if x + 1 == width {
                    1.0
                } else {
                    cond_acc.clamp(0.0, 1.0) as f32
                });
            }
        }

        let cdf = Self {
            arena,
            width,
            height,
            marginal_cdf,
            conditional_cdfs,
            pdf_table,
            total_luminance,
            atmosphere_inner_radius_m: preset.atmosphere.inner_radius,
            atmosphere_outer_radius_m: preset.atmosphere.outer_radius,
            envmap_intensity: preset.environment_map.intensity,
            key_illuminance_lux: preset.key_light.illuminance,
            point_light_count: preset.accent_points.len(),
            rect_light_count: preset.area_rects.len(),
            spot_light_count: preset.spot_accents.len(),
        };
        cdf.verify_normalization(1.0e-4)?;
        Ok(cdf)
    }

    /// Synthesize a deterministic 2D CDF table directly from an arena's `bevy::light` preset.
    pub fn build_for_arena(
        arena: PlanetaryArena,
        width: usize,
        height: usize,
    ) -> Result<Self, SolariError> {
        let preset = planetary_lighting_preset(arena);
        let len = width
            .checked_mul(height)
            .ok_or(SolariError::ArithmeticOverflow("envmap texel count"))?;
        let mut luminance = Vec::with_capacity(len);

        let zenith_l = rgb_luma(preset.zenith_rgb);
        let horizon_l = rgb_luma(preset.horizon_rgb);
        let ground_l = rgb_luma(preset.ground_rgb);
        let sun_l =
            rgb_luma(preset.key_sun_rgb) * (preset.key_light.illuminance / 10_000.0).max(0.2);
        let sun_dir = preset.key_sun_direction;
        let ibl_scale = (preset.environment_map.intensity / 400.0).max(0.1);
        let albedo_boost = (preset.atmosphere.ground_albedo.x
            + preset.atmosphere.ground_albedo.y
            + preset.atmosphere.ground_albedo.z)
            / 3.0;

        for y in 0..height {
            for x in 0..width {
                let (dir, _) = texel_direction(x, y, width, height);
                let up = dir[1];
                let sky_base = if up >= 0.0 {
                    horizon_l * (1.0 - up) + zenith_l * up
                } else {
                    horizon_l * (1.0 + up) + ground_l * (-up) * (0.5 + albedo_boost)
                };
                let dot_sun =
                    (dir[0] * sun_dir[0] + dir[1] * sun_dir[1] + dir[2] * sun_dir[2]).max(0.0);
                let sun_lobe = sun_l * dot_sun.powf(32.0);
                let rad = (sky_base * ibl_scale + sun_lobe).max(1.0e-4);
                luminance.push(rad);
            }
        }

        Self::build_from_radiance(arena, width, height, &luminance, &preset)
    }

    /// Deterministically invert the marginal and conditional CDFs for `u, v in [0.0, 1.0]`.
    pub fn sample(&self, u: f32, v: f32) -> Result<EnvMapSample, SolariError> {
        if !u.is_finite() || !(0.0..=1.0).contains(&u) {
            return Err(SolariError::NonFiniteOrOutOfRange("sample u"));
        }
        if !v.is_finite() || !(0.0..=1.0).contains(&v) {
            return Err(SolariError::NonFiniteOrOutOfRange("sample v"));
        }
        if self.width == 0 || self.height == 0 {
            return Err(SolariError::CdfNormalizationFailed(
                "CDF dimensions must be non-zero",
            ));
        }
        let expected = self
            .width
            .checked_mul(self.height)
            .ok_or(SolariError::ArithmeticOverflow("envmap texel count"))?;
        if self.marginal_cdf.len() != self.height
            || self.conditional_cdfs.len() != expected
            || self.pdf_table.len() != expected
        {
            return Err(SolariError::CdfNormalizationFailed(
                "CDF table length mismatch",
            ));
        }

        let texel_y = binary_search_cdf(&self.marginal_cdf, v);
        let row_start = texel_y * self.width;
        let row = &self.conditional_cdfs[row_start..row_start + self.width];
        let texel_x = binary_search_cdf(row, u);
        let (direction, _) = texel_direction(texel_x, texel_y, self.width, self.height);
        let pdf = self.pdf_table[row_start + texel_x];

        Ok(EnvMapSample {
            texel_x,
            texel_y,
            direction,
            pdf,
        })
    }

    /// Verify finite non-negative PDFs, monotonic CDFs ending in `1.0`, and unit sum.
    pub fn verify_normalization(&self, tolerance: f32) -> Result<f32, SolariError> {
        if !tolerance.is_finite() || tolerance <= 0.0 {
            return Err(SolariError::InvalidCdfInput("tolerance must be positive"));
        }
        if self.width == 0 || self.height == 0 {
            return Err(SolariError::CdfNormalizationFailed(
                "CDF dimensions must be non-zero",
            ));
        }
        if self.marginal_cdf.len() != self.height {
            return Err(SolariError::CdfNormalizationFailed(
                "marginal_cdf length mismatch",
            ));
        }
        let expected = self
            .width
            .checked_mul(self.height)
            .ok_or(SolariError::ArithmeticOverflow("envmap texel count"))?;
        if self.conditional_cdfs.len() != expected || self.pdf_table.len() != expected {
            return Err(SolariError::CdfNormalizationFailed(
                "conditional or pdf table length mismatch",
            ));
        }

        let mut prev = 0.0_f32;
        for &c in &self.marginal_cdf {
            if !c.is_finite() || c + 1.0e-6 < prev || c > 1.0 + 1.0e-6 {
                return Err(SolariError::CdfNormalizationFailed(
                    "marginal_cdf is non-monotonic or non-finite",
                ));
            }
            prev = c;
        }
        if (self.marginal_cdf[self.height - 1] - 1.0).abs() > tolerance {
            return Err(SolariError::CdfNormalizationFailed(
                "marginal_cdf does not terminate at 1.0",
            ));
        }

        let mut pdf_sum = 0.0_f64;
        for y in 0..self.height {
            let row_start = y * self.width;
            let mut rprev = 0.0_f32;
            for x in 0..self.width {
                let c = self.conditional_cdfs[row_start + x];
                if !c.is_finite() || c + 1.0e-6 < rprev || c > 1.0 + 1.0e-6 {
                    return Err(SolariError::CdfNormalizationFailed(
                        "conditional_cdf is non-monotonic or non-finite",
                    ));
                }
                rprev = c;

                let p = self.pdf_table[row_start + x];
                if !p.is_finite() || p < 0.0 {
                    return Err(SolariError::CdfNormalizationFailed(
                        "pdf_table contains negative or non-finite value",
                    ));
                }
                pdf_sum += p as f64;
            }
            if (self.conditional_cdfs[row_start + self.width - 1] - 1.0).abs() > tolerance {
                return Err(SolariError::CdfNormalizationFailed(
                    "conditional_cdf row does not terminate at 1.0",
                ));
            }
        }

        let sum = pdf_sum as f32;
        if !sum.is_finite() || (sum - 1.0).abs() > tolerance {
            return Err(SolariError::CdfNormalizationFailed(
                "pdf_table sum deviated from 1.0",
            ));
        }
        Ok(sum)
    }
}
