//! Weather preset state machine and smooth exponential crossfade director.

#[cfg(feature = "bevy-plugin")]
use bevy::ecs::resource::Resource;
use serde::{Deserialize, Serialize};

/// Clean-room discrete weather presets supported by [`WeatherDirector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WeatherPreset {
    /// Crisp clear sky with low haze and warm direct sunlight.
    #[default]
    Clear,
    /// Full cloud deck with diffuse daylight and light atmospheric haze.
    Overcast,
    /// Light steady rain with mild mist and modest surface wetting.
    Drizzle,
    /// Heavy continuous rainfall with strong wetness accumulation.
    Downpour,
    /// Heavy rainstorm with gusty winds, low lux, and active lightning strikes.
    Thunderstorm,
    /// Thick low-lying mist with steep density falloff and calm air.
    DenseFog,
    /// Sub-freezing snow squall with high wind and bright scattered ambient light.
    Blizzard,
    /// Warm particulate ashfall with dim amber sky and gritty low visibility.
    AshStorm,
}

impl WeatherPreset {
    /// Canonical list of all eight built-in weather presets.
    pub const ALL: [WeatherPreset; 8] = [
        Self::Clear,
        Self::Overcast,
        Self::Drizzle,
        Self::Downpour,
        Self::Thunderstorm,
        Self::DenseFog,
        Self::Blizzard,
        Self::AshStorm,
    ];

    /// Stable ASCII identifier for logs, UI labels, and serialization snapshots.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Overcast => "Overcast",
            Self::Drizzle => "Drizzle",
            Self::Downpour => "Downpour",
            Self::Thunderstorm => "Thunderstorm",
            Self::DenseFog => "DenseFog",
            Self::Blizzard => "Blizzard",
            Self::AshStorm => "AshStorm",
        }
    }

    /// Returns `true` when this preset produces active rain, snow, or ashfall.
    #[must_use]
    pub const fn is_precipitating(self) -> bool {
        matches!(
            self,
            Self::Drizzle | Self::Downpour | Self::Thunderstorm | Self::Blizzard | Self::AshStorm
        )
    }

    /// Returns `true` when this preset schedules lightning strikes by default.
    #[must_use]
    pub const fn has_lightning(self) -> bool {
        matches!(self, Self::Thunderstorm)
    }

    /// Returns sanitized target atmospheric parameters for this preset.
    #[must_use]
    pub const fn target_parameters(self) -> WeatherParameters {
        match self {
            Self::Clear => WeatherParameters {
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [1.5, 0.0, 0.8],
                fog_density: 0.0008,
                fog_height_falloff: 0.08,
                ambient_lux: 12_000.0,
                sun_color_rgb: [1.0, 0.96, 0.88],
                cloud_coverage: 0.12,
                lightning_rate_hz: 0.0,
                wetness_target: 0.0,
                drying_rate: 1.4,
            },
            Self::Overcast => WeatherParameters {
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [3.2, 0.0, 1.5],
                fog_density: 0.0035,
                fog_height_falloff: 0.12,
                ambient_lux: 4_800.0,
                sun_color_rgb: [0.78, 0.82, 0.88],
                cloud_coverage: 0.88,
                lightning_rate_hz: 0.0,
                wetness_target: 0.05,
                drying_rate: 0.65,
            },
            Self::Drizzle => WeatherParameters {
                rain_intensity: 0.30,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [2.8, -0.4, 2.0],
                fog_density: 0.0065,
                fog_height_falloff: 0.15,
                ambient_lux: 3_200.0,
                sun_color_rgb: [0.68, 0.75, 0.84],
                cloud_coverage: 0.92,
                lightning_rate_hz: 0.0,
                wetness_target: 0.45,
                drying_rate: 0.35,
            },
            Self::Downpour => WeatherParameters {
                rain_intensity: 0.85,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [6.5, -1.2, 4.2],
                fog_density: 0.014,
                fog_height_falloff: 0.18,
                ambient_lux: 1_900.0,
                sun_color_rgb: [0.54, 0.62, 0.74],
                cloud_coverage: 0.98,
                lightning_rate_hz: 0.0,
                wetness_target: 0.92,
                drying_rate: 0.18,
            },
            Self::Thunderstorm => WeatherParameters {
                rain_intensity: 1.0,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [11.0, -2.0, 7.5],
                fog_density: 0.020,
                fog_height_falloff: 0.22,
                ambient_lux: 950.0,
                sun_color_rgb: [0.46, 0.54, 0.72],
                cloud_coverage: 1.0,
                lightning_rate_hz: 0.25,
                wetness_target: 1.0,
                drying_rate: 0.15,
            },
            Self::DenseFog => WeatherParameters {
                rain_intensity: 0.05,
                snow_intensity: 0.0,
                ash_intensity: 0.0,
                wind_vec: [0.7, 0.0, 0.4],
                fog_density: 0.048,
                fog_height_falloff: 0.42,
                ambient_lux: 2_600.0,
                sun_color_rgb: [0.80, 0.83, 0.86],
                cloud_coverage: 0.78,
                lightning_rate_hz: 0.0,
                wetness_target: 0.20,
                drying_rate: 0.22,
            },
            Self::Blizzard => WeatherParameters {
                rain_intensity: 0.0,
                snow_intensity: 0.95,
                ash_intensity: 0.0,
                wind_vec: [14.5, -1.8, 9.0],
                fog_density: 0.028,
                fog_height_falloff: 0.26,
                ambient_lux: 3_800.0,
                sun_color_rgb: [0.82, 0.89, 1.0],
                cloud_coverage: 0.96,
                lightning_rate_hz: 0.0,
                wetness_target: 0.35,
                drying_rate: 0.12,
            },
            Self::AshStorm => WeatherParameters {
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                ash_intensity: 0.90,
                wind_vec: [10.0, -0.9, 6.2],
                fog_density: 0.032,
                fog_height_falloff: 0.20,
                ambient_lux: 1_500.0,
                sun_color_rgb: [0.88, 0.56, 0.36],
                cloud_coverage: 0.94,
                lightning_rate_hz: 0.04,
                wetness_target: 0.0,
                drying_rate: 1.15,
            },
        }
    }
}

/// Continuous atmospheric parameter set interpolated by [`WeatherDirector`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherParameters {
    /// Rainfall rate normalized to `[0.0, 1.0]`.
    pub rain_intensity: f32,
    /// Snowfall rate normalized to `[0.0, 1.0]`.
    pub snow_intensity: f32,
    /// Particulate ashfall rate normalized to `[0.0, 1.0]`.
    pub ash_intensity: f32,
    /// World-space wind velocity vector `(x, y, z)` in meters per second.
    pub wind_vec: [f32; 3],
    /// Volumetric / exponential fog density coefficient (`>= 0.0`).
    pub fog_density: f32,
    /// Exponential vertical falloff factor for height-stratified fog (`>= 0.0`).
    pub fog_height_falloff: f32,
    /// Baseline skylight / directional light illuminance in lux (`>= 0.0`).
    pub ambient_lux: f32,
    /// Linear RGB sun / sky key color in `[0.0, 1.0]`.
    pub sun_color_rgb: [f32; 3],
    /// Sky cloud coverage fraction in `[0.0, 1.0]`.
    pub cloud_coverage: f32,
    /// Expected lightning strikes per second (`>= 0.0`).
    pub lightning_rate_hz: f32,
    /// Equilibrium environmental wetness target in `[0.0, 1.0]`.
    pub wetness_target: f32,
    /// Baseline evaporation multiplier (`>= 0.0`).
    pub drying_rate: f32,
}

impl Default for WeatherParameters {
    fn default() -> Self {
        WeatherPreset::Clear.target_parameters()
    }
}

impl WeatherParameters {
    /// Clamps every field into its valid finite domain.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            rain_intensity: clamp_finite(self.rain_intensity, 0.0, 1.0),
            snow_intensity: clamp_finite(self.snow_intensity, 0.0, 1.0),
            ash_intensity: clamp_finite(self.ash_intensity, 0.0, 1.0),
            wind_vec: [
                clamp_finite(self.wind_vec[0], -100.0, 100.0),
                clamp_finite(self.wind_vec[1], -100.0, 100.0),
                clamp_finite(self.wind_vec[2], -100.0, 100.0),
            ],
            fog_density: clamp_finite(self.fog_density, 0.0, 1.0),
            fog_height_falloff: clamp_finite(self.fog_height_falloff, 0.0, 10.0),
            ambient_lux: clamp_finite(self.ambient_lux, 0.0, 200_000.0),
            sun_color_rgb: [
                clamp_finite(self.sun_color_rgb[0], 0.0, 1.0),
                clamp_finite(self.sun_color_rgb[1], 0.0, 1.0),
                clamp_finite(self.sun_color_rgb[2], 0.0, 1.0),
            ],
            cloud_coverage: clamp_finite(self.cloud_coverage, 0.0, 1.0),
            lightning_rate_hz: clamp_finite(self.lightning_rate_hz, 0.0, 5.0),
            wetness_target: clamp_finite(self.wetness_target, 0.0, 1.0),
            drying_rate: clamp_finite(self.drying_rate, 0.0, 10.0),
        }
    }

    /// Interpolates smoothly from `self` toward `target` using blend factor `alpha` in `[0.0, 1.0]`.
    #[must_use]
    pub fn lerp(self, target: Self, alpha: f32) -> Self {
        let a = clamp_finite(alpha, 0.0, 1.0);
        let s = self.sanitized();
        let t = target.sanitized();
        Self {
            rain_intensity: lerp_f32(s.rain_intensity, t.rain_intensity, a),
            snow_intensity: lerp_f32(s.snow_intensity, t.snow_intensity, a),
            ash_intensity: lerp_f32(s.ash_intensity, t.ash_intensity, a),
            wind_vec: [
                lerp_f32(s.wind_vec[0], t.wind_vec[0], a),
                lerp_f32(s.wind_vec[1], t.wind_vec[1], a),
                lerp_f32(s.wind_vec[2], t.wind_vec[2], a),
            ],
            fog_density: lerp_f32(s.fog_density, t.fog_density, a),
            fog_height_falloff: lerp_f32(s.fog_height_falloff, t.fog_height_falloff, a),
            ambient_lux: lerp_f32(s.ambient_lux, t.ambient_lux, a),
            sun_color_rgb: [
                lerp_f32(s.sun_color_rgb[0], t.sun_color_rgb[0], a),
                lerp_f32(s.sun_color_rgb[1], t.sun_color_rgb[1], a),
                lerp_f32(s.sun_color_rgb[2], t.sun_color_rgb[2], a),
            ],
            cloud_coverage: lerp_f32(s.cloud_coverage, t.cloud_coverage, a),
            lightning_rate_hz: lerp_f32(s.lightning_rate_hz, t.lightning_rate_hz, a),
            wetness_target: lerp_f32(s.wetness_target, t.wetness_target, a),
            drying_rate: lerp_f32(s.drying_rate, t.drying_rate, a),
        }
        .sanitized()
    }

    /// Returns the maximum normalized delta against `other` across bounded core channels.
    #[must_use]
    pub fn max_normalized_delta(self, other: Self) -> f32 {
        let a = self.sanitized();
        let b = other.sanitized();
        let mut d = (a.rain_intensity - b.rain_intensity).abs();
        d = d.max((a.snow_intensity - b.snow_intensity).abs());
        d = d.max((a.ash_intensity - b.ash_intensity).abs());
        d = d.max((a.wind_vec[0] - b.wind_vec[0]).abs() / 20.0);
        d = d.max((a.wind_vec[1] - b.wind_vec[1]).abs() / 20.0);
        d = d.max((a.wind_vec[2] - b.wind_vec[2]).abs() / 20.0);
        d = d.max((a.fog_density - b.fog_density).abs() / 0.05);
        d = d.max((a.fog_height_falloff - b.fog_height_falloff).abs());
        d = d.max((a.ambient_lux - b.ambient_lux).abs() / 12_000.0);
        d = d.max((a.sun_color_rgb[0] - b.sun_color_rgb[0]).abs());
        d = d.max((a.sun_color_rgb[1] - b.sun_color_rgb[1]).abs());
        d = d.max((a.sun_color_rgb[2] - b.sun_color_rgb[2]).abs());
        d = d.max((a.cloud_coverage - b.cloud_coverage).abs());
        d = d.max((a.lightning_rate_hz - b.lightning_rate_hz).abs());
        d = d.max((a.wetness_target - b.wetness_target).abs());
        d = d.max((a.drying_rate - b.drying_rate).abs());
        d
    }

    /// Returns `true` when every field is finite and within valid bounds.
    #[must_use]
    pub fn is_finite_and_valid(&self) -> bool {
        self.rain_intensity.is_finite()
            && (0.0..=1.0).contains(&self.rain_intensity)
            && self.snow_intensity.is_finite()
            && (0.0..=1.0).contains(&self.snow_intensity)
            && self.ash_intensity.is_finite()
            && (0.0..=1.0).contains(&self.ash_intensity)
            && self.wind_vec.iter().all(|v| v.is_finite())
            && self.fog_density.is_finite()
            && self.fog_density >= 0.0
            && self.fog_height_falloff.is_finite()
            && self.fog_height_falloff >= 0.0
            && self.ambient_lux.is_finite()
            && self.ambient_lux >= 0.0
            && self
                .sun_color_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
            && self.cloud_coverage.is_finite()
            && (0.0..=1.0).contains(&self.cloud_coverage)
            && self.lightning_rate_hz.is_finite()
            && self.lightning_rate_hz >= 0.0
            && self.wetness_target.is_finite()
            && (0.0..=1.0).contains(&self.wetness_target)
            && self.drying_rate.is_finite()
            && self.drying_rate >= 0.0
    }
}

/// ECS resource managing smooth exponential transitions between [`WeatherPreset`] states.
#[cfg_attr(feature = "bevy-plugin", derive(Resource))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherDirector {
    /// Current blended atmospheric parameters.
    pub current: WeatherParameters,
    /// Target atmospheric parameters being approached.
    pub target: WeatherParameters,
    /// Preset considered active (snaps to `target_preset` once settled).
    pub active_preset: WeatherPreset,
    /// Desired target preset.
    pub target_preset: WeatherPreset,
    /// Exponential crossfade rate constant in inverse seconds (`> 0.0`).
    pub crossfade_rate_hz: f32,
    /// Total elapsed weather simulation time in seconds.
    pub elapsed_s: f64,
}

impl Default for WeatherDirector {
    fn default() -> Self {
        Self::new(WeatherPreset::Clear)
    }
}

impl WeatherDirector {
    /// Default exponential crossfade rate (~95% settled in ~2.5s).
    pub const DEFAULT_CROSSFADE_RATE_HZ: f32 = 1.2;

    /// Constructs a settled director starting at `preset`.
    #[must_use]
    pub fn new(preset: WeatherPreset) -> Self {
        let params = preset.target_parameters();
        Self {
            current: params,
            target: params,
            active_preset: preset,
            target_preset: preset,
            crossfade_rate_hz: Self::DEFAULT_CROSSFADE_RATE_HZ,
            elapsed_s: 0.0,
        }
    }

    /// Requests a smooth exponential transition to `preset` using the current crossfade rate.
    pub fn set_preset(&mut self, preset: WeatherPreset) {
        self.target_preset = preset;
        self.target = preset.target_parameters();
    }

    /// Requests a smooth exponential transition reaching ~95% in `duration_s` seconds.
    ///
    /// `NaN` falls back to the safe default crossfade duration instead of snapping.
    pub fn set_preset_with_duration(&mut self, preset: WeatherPreset, duration_s: f32) {
        let safe_duration = if duration_s.is_nan() {
            3.0 / Self::DEFAULT_CROSSFADE_RATE_HZ
        } else {
            clamp_finite(duration_s, 0.05, 600.0)
        };
        // exp(-3.0) ~= 0.0498 (95% convergence).
        self.crossfade_rate_hz = (3.0 / safe_duration).clamp(0.005, 60.0);
        self.set_preset(preset);
    }

    /// Immediately jumps both `current` and `target` to `preset`.
    pub fn snap_to_preset(&mut self, preset: WeatherPreset) {
        let params = preset.target_parameters();
        self.current = params;
        self.target = params;
        self.active_preset = preset;
        self.target_preset = preset;
    }

    /// Overrides the target parameters directly for custom scripted weather states.
    pub fn set_target_parameters(&mut self, params: WeatherParameters) {
        self.target = params.sanitized();
    }

    /// Advances exponential crossfading by `dt_s` seconds (NaN/negative safe).
    pub fn step(&mut self, dt_s: f32) {
        let dt = clamp_finite(dt_s, 0.0, 10.0);
        if !self.elapsed_s.is_finite() || self.elapsed_s < 0.0 {
            self.elapsed_s = 0.0;
        }
        self.elapsed_s += f64::from(dt);
        if dt <= 0.0 {
            self.current = self.current.sanitized();
            self.target = self.target.sanitized();
            return;
        }
        let rate = clamp_finite(self.crossfade_rate_hz, 0.001, 100.0);
        let alpha = (1.0 - (-rate * dt).exp()).clamp(0.0, 1.0);
        self.current = self.current.lerp(self.target, alpha);
        if self.is_settled(1.0e-3) {
            self.active_preset = self.target_preset;
        }
    }

    /// Returns `true` when `current` is within `epsilon` normalized distance of `target`.
    #[must_use]
    pub fn is_settled(&self, epsilon: f32) -> bool {
        let eps = clamp_finite(epsilon, 0.0, 1.0);
        self.current.max_normalized_delta(self.target) <= eps
    }

    /// Returns the active normalized precipitation sum clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn total_precipitation(&self) -> f32 {
        (self.current.rain_intensity + self.current.snow_intensity + self.current.ash_intensity)
            .clamp(0.0, 1.0)
    }
}

#[inline]
pub(crate) fn clamp_finite(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_nan() {
        lo
    } else if value >= hi {
        hi
    } else if value <= lo {
        lo
    } else {
        value
    }
}

#[inline]
pub(crate) fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
