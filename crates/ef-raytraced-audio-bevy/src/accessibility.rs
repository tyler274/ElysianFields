//! Vercidium-style Deaf and Hard-of-Hearing visual acoustic feedback:
//! - [`AcousticPulseBuffer`] collects decaying world-space wall-hit pulses for world shaders/VFX.
//! - [`HudCompassArc`] exposes normalized bearing/elevation/occlusion directional arcs for HUDs.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::ecs::resource::Resource;
use bevy_raytraced_audio::AcousticSurfaceHit;
use serde::{Deserialize, Serialize};

/// Single decaying wall-hit pulse derived from [`AcousticSurfaceHit`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticPulse {
    /// Original ray-traced surface contact point, normal, color hint, and emitter ID.
    pub hit: AcousticSurfaceHit,
    /// Seconds elapsed since this pulse was recorded.
    pub age_s: f32,
    /// Configured total lifetime in seconds before pruning.
    pub lifetime_s: f32,
    /// Remaining normalized intensity in `[0.0, 1.0]`.
    pub remaining_intensity: f32,
    /// `true` when the originating emitter was occluded by geometry.
    pub occluded: bool,
}

/// ECS resource collecting decaying [`AcousticSurfaceHit`] wall-hit pulses for VFX/shader rendering.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcousticPulseBuffer {
    /// Active decaying pulses sorted by descending `remaining_intensity`.
    pub pulses: Vec<AcousticPulse>,
    /// Maximum number of pulses retained simultaneously.
    pub max_pulses: usize,
    /// Default lifetime applied to newly pushed pulses (seconds).
    pub default_lifetime_s: f32,
    /// Intensity floor below which decayed pulses are evicted.
    pub min_intensity: f32,
}

impl Default for AcousticPulseBuffer {
    fn default() -> Self {
        Self {
            pulses: Vec::new(),
            max_pulses: 64,
            default_lifetime_s: 1.5,
            min_intensity: 0.02,
        }
    }
}

impl AcousticPulseBuffer {
    /// Creates an empty pulse buffer with explicit capacity and lifetime limits.
    #[must_use]
    pub fn new(max_pulses: usize, default_lifetime_s: f32, min_intensity: f32) -> Self {
        Self {
            pulses: Vec::new(),
            max_pulses,
            default_lifetime_s: if default_lifetime_s.is_finite() && default_lifetime_s > 0.05 {
                default_lifetime_s
            } else {
                1.5
            },
            min_intensity: clamp_unit(min_intensity),
        }
    }

    /// Returns the number of currently active pulses.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pulses.len()
    }

    /// Returns `true` when no active pulses remain.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pulses.is_empty()
    }

    /// Decays existing pulses by `dt_s` seconds and removes expired entries.
    pub fn decay(&mut self, dt_s: f32) {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        let min_i = self.min_intensity;
        self.pulses.retain_mut(|pulse| {
            pulse.age_s += dt;
            if !pulse.age_s.is_finite()
                || !pulse.lifetime_s.is_finite()
                || pulse.age_s >= pulse.lifetime_s
                || pulse.lifetime_s <= 0.0
            {
                return false;
            }
            let frac = (1.0 - pulse.age_s / pulse.lifetime_s).clamp(0.0, 1.0);
            pulse.remaining_intensity = clamp_unit(pulse.hit.intensity * frac * frac);
            pulse.remaining_intensity >= min_i
        });
    }

    /// Pushes a single wall-hit pulse and maintains capacity sorted by strongest intensity.
    pub fn push_hit(&mut self, hit: AcousticSurfaceHit, occluded: bool) {
        let clamped_hit = AcousticSurfaceHit {
            intensity: clamp_unit(hit.intensity),
            band_color_hint: [
                clamp_unit(hit.band_color_hint[0]),
                clamp_unit(hit.band_color_hint[1]),
                clamp_unit(hit.band_color_hint[2]),
            ],
            ..hit
        };
        if clamped_hit.intensity < self.min_intensity {
            return;
        }
        self.pulses.push(AcousticPulse {
            hit: clamped_hit,
            age_s: 0.0,
            lifetime_s: self.default_lifetime_s,
            remaining_intensity: clamped_hit.intensity,
            occluded,
        });
        self.pulses
            .sort_by(|a, b| b.remaining_intensity.total_cmp(&a.remaining_intensity));
        self.pulses.truncate(self.max_pulses);
    }

    /// Clears all stored pulses immediately.
    pub fn clear(&mut self) {
        self.pulses.clear();
    }
}

/// Normalized directional sound indicator ready for accessible HUD compass/arc rendering.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CompassIndicator {
    /// Originating emitter or thunder strike ID.
    pub source_id: u64,
    /// Horizontal bearing in radians (`[-PI, PI]`, `0.0` ahead, `+` right, `-` left).
    pub bearing_rad: f32,
    /// Vertical elevation angle in radians (`[-PI/2, PI/2]`, `+` above, `-` below).
    pub elevation_rad: f32,
    /// Normalized compass arc coordinate in `[-1.0, 1.0]` (`bearing_rad / PI`).
    pub arc_x: f32,
    /// Normalized perceptual intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// `true` when direct line-of-sight is blocked by walls or closed doors.
    pub occluded: bool,
    /// Normalized occlusion scalar in `[0.0, 1.0]`.
    pub occlusion_factor: f32,
    /// RGB spectral color hint `(low, mid, high)` in `[0.0, 1.0]`.
    pub band_color_hint: [f32; 3],
    /// `true` when representing a thunder crack arrival event.
    pub is_thunder: bool,
    /// `true` when representing an outdoor weather emitter.
    pub is_outdoor_weather: bool,
    /// Age of this marker in seconds (used to fade transient thunder markers).
    pub age_s: f32,
}

/// ECS resource exposing sorted directional indicators for Deaf/HoH HUD compass arcs.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HudCompassArc {
    /// Active directional indicators sorted by descending intensity.
    pub indicators: Vec<CompassIndicator>,
    /// Maximum simultaneous indicators emitted.
    pub max_indicators: usize,
    /// Fade duration for transient thunder markers (seconds).
    pub transient_lifetime_s: f32,
    /// Persistent-emitter records refreshed each trace tick.
    pub transient_markers: Vec<CompassIndicator>,
}

impl Default for HudCompassArc {
    fn default() -> Self {
        Self {
            indicators: Vec::new(),
            max_indicators: 12,
            transient_lifetime_s: 1.5,
            transient_markers: Vec::new(),
        }
    }
}

impl HudCompassArc {
    /// Creates an empty compass arc with explicit maximum indicator count.
    #[must_use]
    pub fn new(max_indicators: usize, transient_lifetime_s: f32) -> Self {
        Self {
            indicators: Vec::new(),
            max_indicators,
            transient_lifetime_s: if transient_lifetime_s.is_finite() && transient_lifetime_s > 0.05
            {
                transient_lifetime_s
            } else {
                1.5
            },
            transient_markers: Vec::new(),
        }
    }

    /// Returns active directional indicators.
    #[must_use]
    pub fn indicators(&self) -> &[CompassIndicator] {
        &self.indicators
    }

    /// Inserts a transient directional marker (such as an arriving thunder crack).
    pub fn push_transient(
        &mut self,
        source_id: u64,
        direction_local_dsp: [f32; 3],
        intensity: f32,
        occluded: bool,
        band_color_hint: [f32; 3],
        is_thunder: bool,
    ) {
        let (bearing_rad, elevation_rad) = direction_to_bearing_elevation(direction_local_dsp);
        self.transient_markers.push(CompassIndicator {
            source_id,
            bearing_rad,
            elevation_rad,
            arc_x: normalize_arc_position(bearing_rad),
            intensity: clamp_unit(intensity),
            occluded,
            occlusion_factor: if occluded { 1.0 } else { 0.0 },
            band_color_hint: [
                clamp_unit(band_color_hint[0]),
                clamp_unit(band_color_hint[1]),
                clamp_unit(band_color_hint[2]),
            ],
            is_thunder,
            is_outdoor_weather: is_thunder,
            age_s: 0.0,
        });
        self.transient_markers
            .sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
        self.transient_markers.truncate(self.max_indicators);
    }

    /// Rebuilds `self.indicators` from current frame emitter indicators plus decaying transients.
    pub fn refresh(&mut self, dt_s: f32, mut live_indicators: Vec<CompassIndicator>) {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        let life = self.transient_lifetime_s;
        self.transient_markers.retain_mut(|marker| {
            marker.age_s += dt;
            if !marker.age_s.is_finite() || !life.is_finite() || marker.age_s >= life {
                return false;
            }
            let frac = (1.0 - marker.age_s / life).clamp(0.0, 1.0);
            marker.intensity = clamp_unit(marker.intensity * frac);
            marker.intensity >= 0.01
        });
        live_indicators.extend(self.transient_markers.iter().copied());
        live_indicators.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
        live_indicators.truncate(self.max_indicators);
        self.indicators = live_indicators;
    }
}

/// Converts a listener-local direction in `bevy-binaural-dsp` convention
/// (`+X` right, `+Y` up, `-Z` forward) into `(bearing_rad, elevation_rad)`.
///
/// - `bearing_rad`: `0.0` straight ahead, `+PI/2` right, `-PI/2` left, `+/-PI` behind.
/// - `elevation_rad`: `0.0` horizon, `+PI/2` zenith, `-PI/2` nadir.
#[must_use]
pub fn direction_to_bearing_elevation(dir_local_dsp: [f32; 3]) -> (f32, f32) {
    let x = sanitize(dir_local_dsp[0]);
    let y = sanitize(dir_local_dsp[1]);
    let z = sanitize(dir_local_dsp[2]);
    let len = (x * x + y * y + z * z).sqrt();
    if len <= 1.0e-6 {
        return (0.0, 0.0);
    }
    let nx = x / len;
    let ny = (y / len).clamp(-1.0, 1.0);
    let nz = z / len;
    // In -Z-forward space, forward component is -nz.
    let bearing = nx.atan2(-nz).clamp(-PI, PI);
    let elevation = ny.asin().clamp(-FRAC_PI_2, FRAC_PI_2);
    (bearing, elevation)
}

/// Normalizes a horizontal bearing in `[-PI, PI]` into HUD compass arc coordinates `[-1.0, 1.0]`.
#[must_use]
pub fn normalize_arc_position(bearing_rad: f32) -> f32 {
    if bearing_rad.is_finite() {
        (bearing_rad / PI).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
