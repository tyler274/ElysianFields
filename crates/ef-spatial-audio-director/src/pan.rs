//! Deterministic 3D VBAP/ITD-inspired stereo + surround panning, listener orientation,
//! clamped inverse-distance attenuation, and Doppler-free Stage3D stability.

use std::f32::consts::{FRAC_PI_2, PI};

use ef_stage3d_core::StageZone;
use serde::{Deserialize, Serialize};

use crate::error::SpatialAudioError;

/// Speed of sound in dry air at 20 °C (used strictly for ITD delay, never Doppler pitch shift).
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;
/// Effective spherical-head radius in meters (canonical 17.5 cm interaural diameter).
pub const DEFAULT_HEAD_RADIUS_M: f32 = 0.0875;
/// Physical ceiling for signed interaural time difference (seconds).
pub const MAX_ITD_SECONDS: f32 = 0.000_72;
/// Minimum safe distance floor in meters preventing zero-distance singularities.
pub const MIN_SAFE_DISTANCE_M: f32 = 0.25;
/// Default maximum attenuation distance cap in meters.
pub const MAX_DEFAULT_DISTANCE_M: f32 = 40.0;
/// Default inverse-distance rolloff factor.
pub const DEFAULT_ROLLOFF: f32 = 1.0;

/// Azimuth angles in degrees for the 5 horizontal 5.1 surround speakers.
/// Channel indices follow standard order `[FL, FR, C, LFE, RL, RR]`.
const VBAP_51_RING: [(f32, usize); 5] = [
    (-110.0, 4), // RL
    (-30.0, 0),  // FL
    (0.0, 2),    // C
    (30.0, 1),   // FR
    (110.0, 5),  // RR
];

/// Right-handed 3D vector used for listener and Stage3D actor coordinates.
///
/// Convention: `+X` = listener right (stage right), `+Y` = up, `-Z` = forward (upstage).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    /// Horizontal right/left coordinate in meters.
    pub x: f32,
    /// Vertical elevation coordinate in meters.
    pub y: f32,
    /// Depth coordinate in meters (`-Z` is forward into the stage).
    pub z: f32,
}

impl Vec3 {
    /// Origin vector `(0.0, 0.0, 0.0)`.
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// Constructs a new 3D vector.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Returns `true` when all components are finite (`!NaN` and `!Inf`).
    #[must_use]
    pub const fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// Scalar multiplication.
    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    /// Linear interpolation between `self` (`t = 0`) and `other` (`t = 1`).
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let clamped = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self::new(
            self.x + (other.x - self.x) * clamped,
            self.y + (other.y - self.y) * clamped,
            self.z + (other.z - self.z) * clamped,
        )
    }

    /// Euclidean dot product.
    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Right-handed cross product.
    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    /// Squared Euclidean length.
    #[must_use]
    pub fn length_sq(self) -> f32 {
        self.dot(self)
    }

    /// Euclidean length.
    #[must_use]
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }

    /// Euclidean distance between two points.
    #[must_use]
    pub fn distance_to(self, other: Self) -> f32 {
        (self - other).length()
    }

    /// Returns a unit vector, or `Vec3::ZERO` if zero-length or non-finite.
    #[must_use]
    pub fn normalize_or_zero(self) -> Self {
        if !self.is_finite() {
            return Self::ZERO;
        }
        let len = self.length();
        if !len.is_finite() || len <= 1.0e-6 {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }
}

impl Default for Vec3 {
    fn default() -> Self {
        Self::ZERO
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

/// Listener position and orientation in right-handed Stage3D world coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ListenerPose {
    /// Listener world position in meters.
    pub position: Vec3,
    /// Listener forward look direction (normalized internally).
    pub forward: Vec3,
    /// Listener up hint vector (orthogonalized internally).
    pub up: Vec3,
}

impl Default for ListenerPose {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            forward: Vec3::new(0.0, 0.0, -1.0),
            up: Vec3::new(0.0, 1.0, 0.0),
        }
    }
}

impl ListenerPose {
    /// Validates and builds an orthonormal [`ListenerBasis`] (`right`, `up`, `forward`).
    pub fn validate(&self) -> Result<ListenerBasis, SpatialAudioError> {
        if !self.position.is_finite() || !self.forward.is_finite() || !self.up.is_finite() {
            return Err(SpatialAudioError::InvalidListener {
                reason: "position, forward, and up vectors must all be finite".to_owned(),
            });
        }
        let forward = self.forward.normalize_or_zero();
        if forward.length_sq() <= 0.5 {
            return Err(SpatialAudioError::InvalidListener {
                reason: "forward vector must be non-zero".to_owned(),
            });
        }
        let raw_up = self.up.normalize_or_zero();
        if raw_up.length_sq() <= 0.5 {
            return Err(SpatialAudioError::InvalidListener {
                reason: "up vector must be non-zero".to_owned(),
            });
        }
        let right = forward.cross(raw_up).normalize_or_zero();
        if right.length_sq() <= 0.5 {
            return Err(SpatialAudioError::InvalidListener {
                reason: "forward and up vectors must not be collinear".to_owned(),
            });
        }
        let up = right.cross(forward).normalize_or_zero();
        Ok(ListenerBasis {
            position: self.position,
            forward,
            right,
            up,
        })
    }
}

/// Validated orthonormal right-handed listener basis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ListenerBasis {
    /// Listener origin in world coordinates.
    pub position: Vec3,
    /// Unit forward vector.
    pub forward: Vec3,
    /// Unit right vector (`forward × up`).
    pub right: Vec3,
    /// Unit orthogonalized up vector (`right × forward`).
    pub up: Vec3,
}

/// Output speaker topology supported by the spatial audio director.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakerLayout {
    /// 2-channel equal-power stereo (`[L, R]`).
    Stereo,
    /// 4-channel horizontal quad (`[FL, FR, RL, RR]`).
    Quad,
    /// 6-channel ITU-R BS.775 5.1 surround (`[FL, FR, C, LFE, RL, RR]`).
    Surround51,
}

impl SpeakerLayout {
    /// Number of discrete output channels for this topology.
    #[must_use]
    pub const fn channel_count(self) -> usize {
        match self {
            Self::Stereo => 2,
            Self::Quad => 4,
            Self::Surround51 => 6,
        }
    }

    /// Canonical channel labels in interleaved frame order.
    #[must_use]
    pub const fn channel_labels(self) -> &'static [&'static str] {
        match self {
            Self::Stereo => &["L", "R"],
            Self::Quad => &["FL", "FR", "RL", "RR"],
            Self::Surround51 => &["FL", "FR", "C", "LFE", "RL", "RR"],
        }
    }
}

/// Clamped inverse-distance attenuation model guaranteeing finite, monotonic gains.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AttenuationModel {
    /// Reference distance in meters inside which attenuation remains `max_gain`.
    pub min_distance_m: f32,
    /// Maximum effective distance cap in meters.
    pub max_distance_m: f32,
    /// Inverse-distance rolloff factor (`>= 0.0`, `1.0` = physical inverse distance).
    pub rolloff: f32,
    /// Safe minimum gain floor (`0.0..=max_gain`).
    pub min_gain: f32,
    /// Safe maximum gain ceiling (`min_gain..=1.0`).
    pub max_gain: f32,
}

impl Default for AttenuationModel {
    fn default() -> Self {
        Self {
            min_distance_m: 1.5,
            max_distance_m: MAX_DEFAULT_DISTANCE_M,
            rolloff: DEFAULT_ROLLOFF,
            min_gain: 0.05,
            max_gain: 1.0,
        }
    }
}

impl AttenuationModel {
    /// Validates attenuation bounds and finiteness.
    pub fn validate(&self) -> Result<(), SpatialAudioError> {
        if !self.min_distance_m.is_finite() || self.min_distance_m < MIN_SAFE_DISTANCE_M {
            return Err(SpatialAudioError::InvalidAttenuationConfig {
                reason: format!(
                    "min_distance_m ({}) must be finite and >= {MIN_SAFE_DISTANCE_M}",
                    self.min_distance_m
                ),
            });
        }
        if !self.max_distance_m.is_finite() || self.max_distance_m < self.min_distance_m {
            return Err(SpatialAudioError::InvalidAttenuationConfig {
                reason: format!(
                    "max_distance_m ({}) must be finite and >= min_distance_m ({})",
                    self.max_distance_m, self.min_distance_m
                ),
            });
        }
        if !self.rolloff.is_finite() || self.rolloff < 0.0 {
            return Err(SpatialAudioError::InvalidAttenuationConfig {
                reason: format!("rolloff ({}) must be finite and >= 0.0", self.rolloff),
            });
        }
        if !self.min_gain.is_finite()
            || !self.max_gain.is_finite()
            || self.min_gain < 0.0
            || self.max_gain > 1.0
            || self.min_gain > self.max_gain
        {
            return Err(SpatialAudioError::InvalidAttenuationConfig {
                reason: format!(
                    "gain clamp [{}, {}] must satisfy 0.0 <= min_gain <= max_gain <= 1.0",
                    self.min_gain, self.max_gain
                ),
            });
        }
        Ok(())
    }

    /// Evaluates clamped inverse-distance attenuation gain for `distance_m`.
    ///
    /// Monotonically non-increasing with distance, never returns `NaN`/`Inf`, and
    /// safely clamps near-field singularities to `max_gain`.
    #[must_use]
    pub fn gain_for_distance(&self, distance_m: f32) -> f32 {
        let safe_min = self.min_distance_m.max(MIN_SAFE_DISTANCE_M);
        let safe_max = self.max_distance_m.max(safe_min);
        let safe_rolloff = if self.rolloff.is_finite() {
            self.rolloff.max(0.0)
        } else {
            DEFAULT_ROLLOFF
        };
        let safe_d = if distance_m.is_finite() && distance_m >= 0.0 {
            distance_m
        } else {
            safe_max
        };
        let clamped_d = safe_d.clamp(safe_min, safe_max);
        let denom = safe_min + safe_rolloff * (clamped_d - safe_min);
        let raw = if denom.is_finite() && denom > 0.0 {
            safe_min / denom
        } else {
            self.min_gain
        };
        let scaled = raw * self.max_gain;
        if scaled.is_finite() {
            scaled.clamp(self.min_gain, self.max_gain)
        } else {
            self.min_gain
        }
    }
}

/// Complete deterministic spatialization snapshot for a single source relative to a listener.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialPanResult {
    /// Euclidean distance in meters (`0.0` for non-diegetic sources).
    pub distance_m: f32,
    /// Signed horizontal azimuth in radians (`[-PI, PI]`; `0` = front, `-PI/2` = left, `+PI/2` = right).
    pub azimuth_rad: f32,
    /// Vertical elevation angle in radians (`[-PI/2, PI/2]`).
    pub elevation_rad: f32,
    /// Inverse-distance attenuation gain after safe clamping.
    pub attenuation_gain: f32,
    /// Subtle monotonic distance air-presence multiplier in `[0.55, 1.0]`.
    pub air_absorption_gain: f32,
    /// Equal-power pre-attenuation stereo gains `[L, R]` (`L^2 + R^2 ≈ 1.0`).
    pub stereo_gains: [f32; 2],
    /// Stereo gains scaled by `attenuation_gain`.
    pub stereo_attenuated: [f32; 2],
    /// 2D pairwise VBAP pre-attenuation 5.1 surround gains `[FL, FR, C, LFE, RL, RR]`.
    pub surround_gains: [f32; 6],
    /// 5.1 surround gains scaled by `attenuation_gain`.
    pub surround_attenuated: [f32; 6],
    /// Signed Woodworth spherical-head ITD delay in seconds (`< 0` = left ear leads, `> 0` = right ear leads).
    pub itd_seconds: f32,
    /// Rounded ITD delay in discrete samples at the requested sample rate.
    pub itd_samples: i32,
    /// Always `1.0`: Stage3D guarantees Doppler-free playback stability.
    pub doppler_shift_ratio: f32,
    /// `true` when the source lies behind the listener (`|azimuth| > PI/2`).
    pub is_behind_listener: bool,
}

/// Maps a Stage3D [`StageZone`] onto canonical right-handed stage coordinates (meters).
#[must_use]
pub const fn stage_zone_position(zone: StageZone) -> Vec3 {
    match zone {
        StageZone::OffstageNarrator => Vec3::ZERO,
        StageZone::Center => Vec3::new(0.0, 1.6, -3.0),
        StageZone::StageLeft => Vec3::new(-3.5, 1.6, -3.2),
        StageZone::StageRight => Vec3::new(3.5, 1.6, -3.2),
        StageZone::Upstage => Vec3::new(0.0, 1.8, -7.5),
    }
}

/// Maps a Stage3D [`StageZone`] refined by a beat's normalized `stereo_pan` (`[-1.0, 1.0]`).
#[must_use]
pub fn stage_zone_position_with_pan(zone: StageZone, stereo_pan: f32) -> Vec3 {
    if zone == StageZone::OffstageNarrator {
        return Vec3::ZERO;
    }
    let base = stage_zone_position(zone);
    let safe_pan = if stereo_pan.is_finite() {
        stereo_pan.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    Vec3::new(safe_pan.mul_add(1.25, base.x * 0.65), base.y, base.z)
}

/// Computes symmetric equal-power stereo panning gains `[L, R]` for `azimuth_rad`.
///
/// Guarantees `L^2 + R^2 ≈ 1.0`, exact mirror symmetry under `azimuth -> -azimuth`,
/// and zero `NaN` values.
#[must_use]
pub fn compute_stereo_gains(azimuth_rad: f32) -> [f32; 2] {
    let safe_az = if azimuth_rad.is_finite() {
        azimuth_rad
    } else {
        0.0
    };
    let pan = safe_az.sin().clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * 0.5 * FRAC_PI_2;
    [angle.cos(), angle.sin()]
}

/// Computes energy-normalized 2D pairwise VBAP gains for ITU-R BS.775 5.1 surround
/// `[FL, FR, C, LFE, RL, RR]`.
///
/// Guarantees `sum(g_i^2) ≈ 1.0` across the full `360°` horizontal ring, `LFE == 0.0`
/// for point sources, exact mirror symmetry under `azimuth -> -azimuth`, and zero `NaN`.
#[must_use]
pub fn compute_vbap_51_gains(azimuth_rad: f32) -> [f32; 6] {
    let mut gains = [0.0_f32; 6];
    let safe_az = if azimuth_rad.is_finite() {
        wrap_angle_pi(azimuth_rad)
    } else {
        0.0
    };
    let az_deg = safe_az.to_degrees();

    let px = safe_az.sin();
    let py = safe_az.cos();

    // Find enclosing adjacent pair on the 5-speaker horizontal ring.
    let (a_deg, a_idx, b_deg, b_idx) = if az_deg < VBAP_51_RING[0].0 {
        // Rear-left wrap arc: RR (+110° -> -250°) to RL (-110°)
        (110.0 - 360.0, 5, VBAP_51_RING[0].0, VBAP_51_RING[0].1)
    } else if az_deg >= VBAP_51_RING[4].0 {
        // Rear-right wrap arc: RR (+110°) to RL (-110° -> +250°)
        (VBAP_51_RING[4].0, VBAP_51_RING[4].1, -110.0 + 360.0, 4)
    } else {
        let mut pair = (
            VBAP_51_RING[1].0,
            VBAP_51_RING[1].1,
            VBAP_51_RING[2].0,
            VBAP_51_RING[2].1,
        );
        for window in VBAP_51_RING.windows(2) {
            if az_deg >= window[0].0 && az_deg <= window[1].0 {
                pair = (window[0].0, window[0].1, window[1].0, window[1].1);
                break;
            }
        }
        pair
    };

    let a_rad = a_deg.to_radians();
    let b_rad = b_deg.to_radians();
    let (ax, ay) = (a_rad.sin(), a_rad.cos());
    let (bx, by) = (b_rad.sin(), b_rad.cos());

    let det = ax * by - ay * bx;
    if !det.is_finite() || det.abs() <= 1.0e-6 {
        gains[2] = 1.0;
        return gains;
    }

    let ga = ((px * by - py * bx) / det).max(0.0);
    let gb = ((ax * py - ay * px) / det).max(0.0);
    let norm = (ga * ga + gb * gb).sqrt();
    if !norm.is_finite() || norm <= 1.0e-6 {
        gains[2] = 1.0;
        return gains;
    }

    gains[a_idx] = ga / norm;
    gains[b_idx] = gb / norm;
    gains
}

/// Computes signed Woodworth spherical-head interaural time difference (seconds).
///
/// Negative values indicate left ear leads (source left); positive values indicate
/// right ear leads (source right). Strictly odd-symmetric and bounded.
#[must_use]
pub fn compute_itd_seconds(azimuth_rad: f32) -> f32 {
    let safe_az = if azimuth_rad.is_finite() {
        wrap_angle_pi(azimuth_rad)
    } else {
        0.0
    };
    let abs_az = safe_az.abs().clamp(0.0, PI);
    let folded = if abs_az > FRAC_PI_2 {
        PI - abs_az
    } else {
        abs_az
    };
    let magnitude = (DEFAULT_HEAD_RADIUS_M / SPEED_OF_SOUND_MPS) * (folded.sin() + folded);
    let signed = if safe_az < 0.0 { -magnitude } else { magnitude };
    if signed.is_finite() {
        signed.clamp(-MAX_ITD_SECONDS, MAX_ITD_SECONDS)
    } else {
        0.0
    }
}

/// Computes subtle monotonic distance air-absorption gain in `[0.55, 1.0]`.
#[must_use]
pub fn compute_air_absorption_gain(distance_m: f32, max_distance_m: f32) -> f32 {
    let cap = if max_distance_m.is_finite() && max_distance_m > 0.0 {
        max_distance_m
    } else {
        MAX_DEFAULT_DISTANCE_M
    };
    let d = if distance_m.is_finite() && distance_m >= 0.0 {
        distance_m.min(cap)
    } else {
        cap
    };
    let frac = d / cap;
    (1.0 - 0.45 * frac).clamp(0.55, 1.0)
}

/// Wraps any finite angle in radians into `[-PI, PI]`.
#[must_use]
pub fn wrap_angle_pi(angle_rad: f32) -> f32 {
    if !angle_rad.is_finite() {
        return 0.0;
    }
    let mut a = angle_rad;
    while a > PI {
        a -= 2.0 * PI;
    }
    while a < -PI {
        a += 2.0 * PI;
    }
    a
}

/// Returns the centered, unattenuated, zero-ITD pan result used for non-diegetic narration
/// (`StageZone::OffstageNarrator`).
#[must_use]
pub fn compute_spatial_pan_non_diegetic() -> SpatialPanResult {
    let stereo_gains = compute_stereo_gains(0.0);
    let surround_gains = compute_vbap_51_gains(0.0);
    SpatialPanResult {
        distance_m: 0.0,
        azimuth_rad: 0.0,
        elevation_rad: 0.0,
        attenuation_gain: 1.0,
        air_absorption_gain: 1.0,
        stereo_gains,
        stereo_attenuated: stereo_gains,
        surround_gains,
        surround_attenuated: surround_gains,
        itd_seconds: 0.0,
        itd_samples: 0,
        doppler_shift_ratio: 1.0,
        is_behind_listener: false,
    }
}

/// Computes deterministic 3D panning, attenuation, VBAP 5.1 gains, and ITD from a validated basis.
pub fn compute_spatial_pan_from_basis(
    basis: &ListenerBasis,
    source_pos: Vec3,
    attenuation: &AttenuationModel,
    sample_rate_hz: u32,
    source_id: &str,
) -> Result<SpatialPanResult, SpatialAudioError> {
    if !source_pos.is_finite() {
        return Err(SpatialAudioError::InvalidSourcePosition {
            source_id: source_id.to_owned(),
            reason: "coordinates must be finite".to_owned(),
        });
    }
    if sample_rate_hz == 0 {
        return Err(SpatialAudioError::InvalidSpeakerLayout {
            reason: "sample_rate_hz must be > 0".to_owned(),
        });
    }

    let delta = source_pos - basis.position;
    let distance_m = delta.length();
    let attenuation_gain = attenuation.gain_for_distance(distance_m);
    let air_absorption_gain = compute_air_absorption_gain(distance_m, attenuation.max_distance_m);

    let (azimuth_rad, elevation_rad) = if distance_m <= 1.0e-5 {
        (0.0_f32, 0.0_f32)
    } else {
        let local_right = delta.dot(basis.right);
        let local_up = delta.dot(basis.up);
        let local_forward = delta.dot(basis.forward);
        let horiz = (local_right * local_right + local_forward * local_forward).sqrt();
        let az = if horiz <= 1.0e-5 {
            0.0
        } else {
            local_right.atan2(local_forward)
        };
        let el = local_up.atan2(horiz);
        (az, el)
    };

    let stereo_gains = compute_stereo_gains(azimuth_rad);
    let surround_gains = compute_vbap_51_gains(azimuth_rad);
    let stereo_attenuated = [
        stereo_gains[0] * attenuation_gain,
        stereo_gains[1] * attenuation_gain,
    ];
    let surround_attenuated = [
        surround_gains[0] * attenuation_gain,
        surround_gains[1] * attenuation_gain,
        surround_gains[2] * attenuation_gain,
        surround_gains[3] * attenuation_gain,
        surround_gains[4] * attenuation_gain,
        surround_gains[5] * attenuation_gain,
    ];

    let itd_seconds = compute_itd_seconds(azimuth_rad);
    let itd_samples = (itd_seconds * sample_rate_hz as f32).round() as i32;

    Ok(SpatialPanResult {
        distance_m,
        azimuth_rad,
        elevation_rad,
        attenuation_gain,
        air_absorption_gain,
        stereo_gains,
        stereo_attenuated,
        surround_gains,
        surround_attenuated,
        itd_seconds,
        itd_samples,
        doppler_shift_ratio: 1.0,
        is_behind_listener: azimuth_rad.abs() > FRAC_PI_2,
    })
}

/// Validates listener & attenuation configuration and computes deterministic 3D spatial pan.
pub fn compute_spatial_pan(
    listener: &ListenerPose,
    source_pos: Vec3,
    attenuation: &AttenuationModel,
    sample_rate_hz: u32,
) -> Result<SpatialPanResult, SpatialAudioError> {
    let basis = listener.validate()?;
    attenuation.validate()?;
    compute_spatial_pan_from_basis(&basis, source_pos, attenuation, sample_rate_hz, "source")
}

/// Computes deterministic 3D spatial pan while explicitly guaranteeing Doppler-free stability
/// regardless of source velocity (`doppler_shift_ratio` is always `1.0`).
pub fn compute_spatial_pan_doppler_free(
    listener: &ListenerPose,
    source_pos: Vec3,
    _source_velocity_mps: Vec3,
    attenuation: &AttenuationModel,
    sample_rate_hz: u32,
) -> Result<SpatialPanResult, SpatialAudioError> {
    compute_spatial_pan(listener, source_pos, attenuation, sample_rate_hz)
}
