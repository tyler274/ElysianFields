//! Deterministic Catmull-Rom camera rail splines and arena/UI safe-zone collision envelopes.

use serde::{Deserialize, Serialize};

use crate::error::{HoloSummonError, Result};
use crate::hash::{fnv_f32, fnv_str, fnv_u8, fnv_u64, fnv_vec3};
use crate::types::{SummonPhase, SummonTier};

/// Default dense sampling count per rail validation pass to detect mid-spline clipping.
pub const DEFAULT_RAIL_AUDIT_SAMPLES: usize = 64;

/// 3D axis-aligned exclusion box keeping tabletop cards or HUD overlays clear of camera sweeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExclusionVolume {
    /// Human-readable exclusion volume label (e.g. `"hand_fan_tray"`, `"stack_rail_hud"`).
    pub label: String,
    /// Minimum corner `[x, y, z]`.
    pub min: [f32; 3],
    /// Maximum corner `[x, y, z]`.
    pub max: [f32; 3],
}

impl ExclusionVolume {
    /// Returns `true` when `point` lies strictly inside or on the surface of this volume.
    #[must_use]
    pub fn contains(&self, point: [f32; 3]) -> bool {
        point[0] >= self.min[0]
            && point[0] <= self.max[0]
            && point[1] >= self.min[1]
            && point[1] <= self.max[1]
            && point[2] >= self.min[2]
            && point[2] <= self.max[2]
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.label.trim().is_empty() {
            return Err(HoloSummonError::InvalidSafeZone(
                "exclusion volume label must not be empty".to_owned(),
            ));
        }
        for axis in 0..3 {
            if !self.min[axis].is_finite() || !self.max[axis].is_finite() {
                return Err(HoloSummonError::InvalidSafeZone(format!(
                    "exclusion volume '{}' has non-finite bounds",
                    self.label
                )));
            }
            if self.min[axis] > self.max[axis] {
                return Err(HoloSummonError::InvalidSafeZone(format!(
                    "exclusion volume '{}' has min > max on axis {axis}",
                    self.label
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn hash_into(&self, state: &mut u64) {
        fnv_str(state, &self.label);
        fnv_vec3(state, self.min);
        fnv_vec3(state, self.max);
    }
}

/// Arena collision envelope keeping tabletop cards, hand trays, and UI chrome clear.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraSafeZone {
    /// Outer X bounds `[min_x, max_x]`.
    pub x_bounds: [f32; 2],
    /// Outer Y bounds `[min_y, max_y]`.
    pub y_bounds: [f32; 2],
    /// Outer Z bounds `[min_z, max_z]`.
    pub z_bounds: [f32; 2],
    /// Safe vertical field-of-view range in degrees `[min_fov, max_fov]`.
    pub fov_bounds_deg: [f32; 2],
    /// Minimum camera height above tabletop cards to guarantee card-art readability.
    pub card_clearance_y: f32,
    /// Interior exclusion boxes keeping cards and UI HUD clear of the camera lens.
    pub exclusion_volumes: Vec<ExclusionVolume>,
}

impl CameraSafeZone {
    /// Canonical tabletop arena safe-zone envelope calibrated for 4-player Commander boards.
    #[must_use]
    pub fn tabletop_default() -> Self {
        Self {
            x_bounds: [-7.5, 7.5],
            y_bounds: [1.2, 12.5],
            z_bounds: [-6.5, 14.5],
            fov_bounds_deg: [32.0, 62.0],
            card_clearance_y: 1.25,
            exclusion_volumes: vec![
                ExclusionVolume {
                    label: "lower_hand_tray_hud".to_owned(),
                    min: [-4.5, 0.0, 7.8],
                    max: [4.5, 2.2, 10.6],
                },
                ExclusionVolume {
                    label: "right_stack_rail_hud".to_owned(),
                    min: [5.4, 0.0, -2.5],
                    max: [7.5, 4.5, 3.5],
                },
                ExclusionVolume {
                    label: "center_card_slab".to_owned(),
                    min: [-1.4, 0.0, -1.0],
                    max: [1.4, 1.15, 1.0],
                },
            ],
        }
    }

    /// Validates that envelope bounds and exclusion volumes are finite and non-inverted.
    pub fn validate(&self) -> Result<()> {
        let checks = [
            ("x_bounds", self.x_bounds),
            ("y_bounds", self.y_bounds),
            ("z_bounds", self.z_bounds),
            ("fov_bounds_deg", self.fov_bounds_deg),
        ];
        for (name, [lo, hi]) in checks {
            if !lo.is_finite() || !hi.is_finite() || lo > hi {
                return Err(HoloSummonError::InvalidSafeZone(format!(
                    "{name} invalid: [{lo}, {hi}]"
                )));
            }
        }
        if !self.card_clearance_y.is_finite() || self.card_clearance_y < 0.0 {
            return Err(HoloSummonError::InvalidSafeZone(format!(
                "card_clearance_y invalid: {}",
                self.card_clearance_y
            )));
        }
        for vol in &self.exclusion_volumes {
            vol.validate()?;
        }
        Ok(())
    }

    /// Checks a single camera position and FOV against outer bounds, card clearance, and UI volumes.
    pub fn check_pose(&self, label: &str, position: [f32; 3], fov_deg: f32) -> Result<()> {
        for (axis, val) in position.into_iter().enumerate() {
            if !val.is_finite() {
                return Err(HoloSummonError::SafeZoneClipping {
                    label: label.to_owned(),
                    reason: format!("non-finite position axis {axis}"),
                });
            }
        }
        if !fov_deg.is_finite() {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: "non-finite fov_deg".to_owned(),
            });
        }
        if position[0] < self.x_bounds[0] || position[0] > self.x_bounds[1] {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: format!(
                    "x={} outside [{}, {}]",
                    position[0], self.x_bounds[0], self.x_bounds[1]
                ),
            });
        }
        if position[1] < self.y_bounds[0] || position[1] > self.y_bounds[1] {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: format!(
                    "y={} outside [{}, {}]",
                    position[1], self.y_bounds[0], self.y_bounds[1]
                ),
            });
        }
        if position[2] < self.z_bounds[0] || position[2] > self.z_bounds[1] {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: format!(
                    "z={} outside [{}, {}]",
                    position[2], self.z_bounds[0], self.z_bounds[1]
                ),
            });
        }
        if position[1] < self.card_clearance_y {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: format!(
                    "y={} below card_clearance_y={}",
                    position[1], self.card_clearance_y
                ),
            });
        }
        if fov_deg < self.fov_bounds_deg[0] || fov_deg > self.fov_bounds_deg[1] {
            return Err(HoloSummonError::SafeZoneClipping {
                label: label.to_owned(),
                reason: format!(
                    "fov_deg={fov_deg} outside [{}, {}]",
                    self.fov_bounds_deg[0], self.fov_bounds_deg[1]
                ),
            });
        }
        for vol in &self.exclusion_volumes {
            if vol.contains(position) {
                return Err(HoloSummonError::SafeZoneClipping {
                    label: label.to_owned(),
                    reason: format!("clips inside exclusion volume '{}'", vol.label),
                });
            }
        }
        Ok(())
    }

    pub(crate) fn hash_into(&self, state: &mut u64) {
        fnv_f32(state, self.x_bounds[0]);
        fnv_f32(state, self.x_bounds[1]);
        fnv_f32(state, self.y_bounds[0]);
        fnv_f32(state, self.y_bounds[1]);
        fnv_f32(state, self.z_bounds[0]);
        fnv_f32(state, self.z_bounds[1]);
        fnv_f32(state, self.fov_bounds_deg[0]);
        fnv_f32(state, self.fov_bounds_deg[1]);
        fnv_f32(state, self.card_clearance_y);
        fnv_u64(state, self.exclusion_volumes.len() as u64);
        for vol in &self.exclusion_volumes {
            vol.hash_into(state);
        }
    }
}

/// Control keyframe along a deterministic [`CameraRailSpline`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraKeyframe {
    /// Normalized sequence position in `0.0..=1.0`.
    pub time_norm: f32,
    /// Camera world-space position `[x, y, z]`.
    pub position: [f32; 3],
    /// Camera world-space look target `[x, y, z]`.
    pub look_at: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_deg: f32,
    /// Normalized shake impulse intensity in `0.0..=1.0`.
    pub shake_intensity: f32,
    /// Active summon lifecycle phase at this keyframe.
    pub phase: SummonPhase,
    /// Normalized hologram rise progress in `0.0..=1.0`.
    pub hologram_progress: f32,
    /// Human-readable camera beat label.
    pub label: String,
}

/// Sampled camera transform matching `ef-vfx-summon::CameraRailPose` plus shake intensity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraRailPose {
    /// Interpolated world-space position `[x, y, z]`.
    pub position: [f32; 3],
    /// Interpolated world-space look target `[x, y, z]`.
    pub look_at: [f32; 3],
    /// Interpolated vertical field of view in degrees.
    pub fov_deg: f32,
    /// Active summon phase at the sampled timestamp.
    pub phase: SummonPhase,
    /// Normalized hologram rise progress in `0.0..=1.0`.
    pub hologram_progress: f32,
    /// Interpolated damped shake impulse in `0.0..=1.0`.
    pub shake_intensity: f32,
}

/// Summary of a dense safe-zone clearance audit across a [`CameraRailSpline`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClearanceAudit {
    /// Total discrete spline samples checked.
    pub samples_checked: usize,
    /// Minimum vertical camera clearance observed above the tabletop (`y`).
    pub min_y_observed: f32,
    /// Margin above `safe_zone.card_clearance_y` (negative indicates clipping).
    pub min_card_clearance_margin: f32,
    /// True iff zero samples violated outer bounds, clearance, or exclusion volumes.
    pub all_clear: bool,
}

/// Deterministic Catmull-Rom cubic camera rail spline anchored by ordered keyframes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraRailSpline {
    /// Ordered control keyframes spanning `time_norm = 0.0..=1.0`.
    pub keyframes: Vec<CameraKeyframe>,
}

impl CameraRailSpline {
    /// Constructs a canonical safe-zone-compliant camera rail for `tier` offset toward `anchor`.
    #[must_use]
    pub fn for_tier(tier: SummonTier, anchor: [f32; 3]) -> Self {
        let ox = anchor[0] * 0.22;
        let oz = anchor[2] * 0.22;
        let overview = [0.0, 9.5, 12.2];
        let overview_look = [0.0, 0.0, 0.0];

        let keyframes = match tier {
            SummonTier::Standard => vec![
                kf(
                    0.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::CardZoom,
                    0.0,
                    "standard_overview_start",
                ),
                kf(
                    0.28,
                    [ox, 4.4, 6.2 + oz],
                    [anchor[0] * 0.5, 0.4, anchor[2] * 0.5],
                    47.0,
                    0.1,
                    SummonPhase::CircleIgnite,
                    0.25,
                    "standard_circle_dip",
                ),
                kf(
                    0.62,
                    [ox + 1.4, 4.9, 6.6 + oz],
                    [anchor[0] * 0.5, 1.4, anchor[2] * 0.5],
                    46.0,
                    0.2,
                    SummonPhase::HologramRise,
                    0.85,
                    "standard_rise_frame",
                ),
                kf(
                    1.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::Completed,
                    1.0,
                    "standard_overview_settle",
                ),
            ],
            SummonTier::Signature => vec![
                kf(
                    0.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::CardZoom,
                    0.0,
                    "signature_overview_start",
                ),
                kf(
                    0.20,
                    [ox, 3.8, 5.4 + oz],
                    [anchor[0] * 0.6, 0.2, anchor[2] * 0.6],
                    44.0,
                    0.15,
                    SummonPhase::CircleIgnite,
                    0.15,
                    "signature_card_push",
                ),
                kf(
                    0.46,
                    [ox + 2.8, 3.2, 5.8 + oz],
                    [anchor[0] * 0.6, 1.2, anchor[2] * 0.6],
                    46.0,
                    0.25,
                    SummonPhase::HologramRise,
                    0.70,
                    "signature_circle_sweep",
                ),
                kf(
                    0.74,
                    [ox - 1.2, 3.5, 5.1 + oz],
                    [anchor[0] * 0.6, 2.2, anchor[2] * 0.6],
                    41.0,
                    0.45,
                    SummonPhase::BossRoar,
                    1.0,
                    "signature_hero_lock",
                ),
                kf(
                    1.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::Completed,
                    1.0,
                    "signature_overview_settle",
                ),
            ],
            SummonTier::Ultimate => vec![
                kf(
                    0.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::CardZoom,
                    0.0,
                    "ultimate_overview_start",
                ),
                kf(
                    0.18,
                    [ox - 2.4, 3.6, 5.6 + oz],
                    [anchor[0] * 0.6, 0.4, anchor[2] * 0.6],
                    44.0,
                    0.15,
                    SummonPhase::CircleIgnite,
                    0.20,
                    "ultimate_anticipation_arc",
                ),
                kf(
                    0.42,
                    [ox + 2.8, 4.4, 6.2 + oz],
                    [anchor[0] * 0.6, 1.8, anchor[2] * 0.6],
                    48.0,
                    0.35,
                    SummonPhase::HologramRise,
                    0.75,
                    "ultimate_crane_sweep",
                ),
                kf(
                    0.66,
                    [ox, 3.0, 4.9 + oz],
                    [anchor[0] * 0.6, 2.9, anchor[2] * 0.6],
                    38.0,
                    0.70,
                    SummonPhase::BossRoar,
                    1.0,
                    "ultimate_burst_closeup",
                ),
                kf(
                    0.84,
                    [ox - 1.5, 6.2, 8.8 + oz],
                    [0.0, 1.6, 0.0],
                    47.0,
                    0.20,
                    SummonPhase::TabletopReturn,
                    1.0,
                    "ultimate_pullback",
                ),
                kf(
                    1.0,
                    overview,
                    overview_look,
                    52.0,
                    0.0,
                    SummonPhase::Completed,
                    1.0,
                    "ultimate_overview_settle",
                ),
            ],
            SummonTier::BossPhase2 => vec![
                kf(
                    0.0,
                    [0.0, 7.6, 10.6],
                    [0.0, 1.0, -1.0],
                    50.0,
                    0.20,
                    SummonPhase::CardZoom,
                    0.10,
                    "boss_p2_hold_lane",
                ),
                kf(
                    0.20,
                    [ox - 3.2, 3.4, 5.2 + oz],
                    [0.0, 1.1, -0.8],
                    42.0,
                    0.55,
                    SummonPhase::CircleIgnite,
                    0.35,
                    "boss_p2_shatter_push",
                ),
                kf(
                    0.46,
                    [ox + 3.2, 4.6, 5.4 + oz],
                    [0.0, 2.2, -0.8],
                    46.0,
                    0.65,
                    SummonPhase::HologramRise,
                    0.82,
                    "boss_p2_rematerialize_orbit",
                ),
                kf(
                    0.66,
                    [0.0, 2.9, 4.7],
                    [0.0, 3.1, -1.0],
                    36.0,
                    0.88,
                    SummonPhase::BossRoar,
                    1.0,
                    "boss_p2_roar_lock",
                ),
                kf(
                    0.85,
                    [0.0, 6.4, 9.2],
                    [0.0, 1.2, -0.8],
                    48.0,
                    0.18,
                    SummonPhase::TabletopReturn,
                    1.0,
                    "boss_p2_lane_recover",
                ),
                kf(
                    1.0,
                    [0.0, 7.8, 10.8],
                    [0.0, 0.8, -1.0],
                    50.0,
                    0.0,
                    SummonPhase::Completed,
                    1.0,
                    "boss_p2_combat_lane_settle",
                ),
            ],
            SummonTier::AeonEpiphany => vec![
                kf(
                    0.0,
                    overview,
                    overview_look,
                    54.0,
                    0.0,
                    SummonPhase::CardZoom,
                    0.0,
                    "aeon_overview_start",
                ),
                kf(
                    0.18,
                    [-4.2, 5.2, 6.6],
                    [0.0, 1.2, -0.5],
                    50.0,
                    0.25,
                    SummonPhase::CircleIgnite,
                    0.25,
                    "aeon_west_ascension",
                ),
                kf(
                    0.38,
                    [4.0, 6.8, 5.8],
                    [0.0, 2.4, -0.4],
                    52.0,
                    0.45,
                    SummonPhase::HologramRise,
                    0.68,
                    "aeon_east_skyline",
                ),
                kf(
                    0.58,
                    [0.0, 8.8, 4.4],
                    [0.0, 2.8, 0.0],
                    56.0,
                    0.75,
                    SummonPhase::BossRoar,
                    0.96,
                    "aeon_zenith_reveal",
                ),
                kf(
                    0.76,
                    [0.0, 3.2, 5.2],
                    [0.0, 3.3, 0.0],
                    38.0,
                    0.90,
                    SummonPhase::BossRoar,
                    1.0,
                    "aeon_epiphany_gaze",
                ),
                kf(
                    0.90,
                    [0.0, 6.8, 9.6],
                    [0.0, 1.2, -0.8],
                    49.0,
                    0.15,
                    SummonPhase::TabletopReturn,
                    1.0,
                    "aeon_descent_return",
                ),
                kf(
                    1.0,
                    [0.0, 7.8, 10.8],
                    [0.0, 0.8, -1.0],
                    50.0,
                    0.0,
                    SummonPhase::Completed,
                    1.0,
                    "aeon_combat_lane_settle",
                ),
            ],
        };

        Self { keyframes }
    }

    /// Constructs a degenerate zero-duration settled rail representing `0 ms` instant skip.
    #[must_use]
    pub fn instant_skip_settled(tier: SummonTier, anchor: [f32; 3]) -> Self {
        let full = Self::for_tier(tier, anchor);
        let settled = full.keyframes.last().cloned().unwrap_or_else(|| {
            kf(
                1.0,
                [0.0, 9.5, 12.2],
                [0.0, 0.0, 0.0],
                52.0,
                0.0,
                SummonPhase::Completed,
                1.0,
                "skip_settled_fallback",
            )
        });
        Self {
            keyframes: vec![
                CameraKeyframe {
                    time_norm: 0.0,
                    label: "skip_settled_start".to_owned(),
                    ..settled.clone()
                },
                CameraKeyframe {
                    time_norm: 1.0,
                    label: "skip_settled_end".to_owned(),
                    ..settled
                },
            ],
        }
    }

    /// Deterministically samples the spline at normalized progress `u` clamped to `0.0..=1.0`.
    #[must_use]
    pub fn sample(&self, u: f32) -> CameraRailPose {
        if self.keyframes.is_empty() {
            return CameraRailPose {
                position: [0.0, 9.5, 12.2],
                look_at: [0.0, 0.0, 0.0],
                fov_deg: 52.0,
                phase: SummonPhase::Completed,
                hologram_progress: 1.0,
                shake_intensity: 0.0,
            };
        }
        let n = self.keyframes.len();
        if n == 1 || !u.is_finite() || u <= self.keyframes[0].time_norm {
            return pose_from_kf(&self.keyframes[0]);
        }
        if u >= self.keyframes[n - 1].time_norm {
            return pose_from_kf(&self.keyframes[n - 1]);
        }

        let mut seg = 0_usize;
        for i in 0..(n - 1) {
            if u <= self.keyframes[i + 1].time_norm {
                seg = i;
                break;
            }
        }

        let p1 = &self.keyframes[seg];
        let p2 = &self.keyframes[seg + 1];
        let p0 = if seg == 0 {
            p1
        } else {
            &self.keyframes[seg - 1]
        };
        let p3 = if seg + 2 >= n {
            p2
        } else {
            &self.keyframes[seg + 2]
        };

        let span = (p2.time_norm - p1.time_norm).max(f32::EPSILON);
        let t = ((u - p1.time_norm) / span).clamp(0.0, 1.0);

        CameraRailPose {
            position: catmull_rom_vec3(p0.position, p1.position, p2.position, p3.position, t),
            look_at: catmull_rom_vec3(p0.look_at, p1.look_at, p2.look_at, p3.look_at, t),
            fov_deg: catmull_rom(p0.fov_deg, p1.fov_deg, p2.fov_deg, p3.fov_deg, t),
            phase: if t < 1.0 { p1.phase } else { p2.phase },
            hologram_progress: lerp(p1.hologram_progress, p2.hologram_progress, t).clamp(0.0, 1.0),
            shake_intensity: lerp(p1.shake_intensity, p2.shake_intensity, t).clamp(0.0, 1.0),
        }
    }

    /// Validates spline timing, finiteness, control-point bounds, and dense mid-spline clearance.
    pub fn validate(&self, safe_zone: &CameraSafeZone) -> Result<ClearanceAudit> {
        safe_zone.validate()?;
        if self.keyframes.len() < 2 {
            return Err(HoloSummonError::InsufficientRailKeyframes {
                count: self.keyframes.len(),
            });
        }

        for (i, frame) in self.keyframes.iter().enumerate() {
            if !frame.time_norm.is_finite() || frame.time_norm < 0.0 || frame.time_norm > 1.0 {
                return Err(HoloSummonError::NonFiniteParameter {
                    index: i,
                    field: "time_norm",
                });
            }
            if i > 0 && frame.time_norm <= self.keyframes[i - 1].time_norm {
                return Err(HoloSummonError::InvalidRailTiming { index: i });
            }
            for (axis, v) in frame.look_at.into_iter().enumerate() {
                if !v.is_finite() {
                    return Err(HoloSummonError::NonFiniteParameter {
                        index: i,
                        field: match axis {
                            0 => "look_at.x",
                            1 => "look_at.y",
                            _ => "look_at.z",
                        },
                    });
                }
            }
            if !frame.shake_intensity.is_finite() {
                return Err(HoloSummonError::NonFiniteParameter {
                    index: i,
                    field: "shake_intensity",
                });
            }
            if !frame.hologram_progress.is_finite() {
                return Err(HoloSummonError::NonFiniteParameter {
                    index: i,
                    field: "hologram_progress",
                });
            }
            safe_zone.check_pose(&frame.label, frame.position, frame.fov_deg)?;
        }

        let mut min_y = f32::INFINITY;
        for step in 0..=DEFAULT_RAIL_AUDIT_SAMPLES {
            #[allow(clippy::cast_precision_loss)]
            let u = (step as f32) / (DEFAULT_RAIL_AUDIT_SAMPLES as f32);
            let pose = self.sample(u);
            for (axis, v) in pose.look_at.into_iter().enumerate() {
                if !v.is_finite() {
                    return Err(HoloSummonError::NonFiniteParameter {
                        index: step,
                        field: match axis {
                            0 => "sampled_look_at.x",
                            1 => "sampled_look_at.y",
                            _ => "sampled_look_at.z",
                        },
                    });
                }
            }
            if pose.position[1] < min_y {
                min_y = pose.position[1];
            }
            safe_zone.check_pose(
                &format!("spline_sample_{step}"),
                pose.position,
                pose.fov_deg,
            )?;
        }

        Ok(ClearanceAudit {
            samples_checked: DEFAULT_RAIL_AUDIT_SAMPLES + 1,
            min_y_observed: min_y,
            min_card_clearance_margin: min_y - safe_zone.card_clearance_y,
            all_clear: true,
        })
    }

    pub(crate) fn hash_into(&self, state: &mut u64) {
        fnv_u64(state, self.keyframes.len() as u64);
        for frame in &self.keyframes {
            fnv_f32(state, frame.time_norm);
            fnv_vec3(state, frame.position);
            fnv_vec3(state, frame.look_at);
            fnv_f32(state, frame.fov_deg);
            fnv_f32(state, frame.shake_intensity);
            fnv_u8(state, frame.phase.discriminant());
            fnv_f32(state, frame.hologram_progress);
            fnv_str(state, &frame.label);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn kf(
    time_norm: f32,
    position: [f32; 3],
    look_at: [f32; 3],
    fov_deg: f32,
    shake_intensity: f32,
    phase: SummonPhase,
    hologram_progress: f32,
    label: &str,
) -> CameraKeyframe {
    CameraKeyframe {
        time_norm,
        position,
        look_at,
        fov_deg,
        shake_intensity,
        phase,
        hologram_progress,
        label: label.to_owned(),
    }
}

fn pose_from_kf(frame: &CameraKeyframe) -> CameraRailPose {
    CameraRailPose {
        position: frame.position,
        look_at: frame.look_at,
        fov_deg: frame.fov_deg,
        phase: frame.phase,
        hologram_progress: frame.hologram_progress,
        shake_intensity: frame.shake_intensity,
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Uniform Catmull-Rom cubic interpolation between `p1` and `p2`.
#[inline]
fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[inline]
fn catmull_rom_vec3(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], t: f32) -> [f32; 3] {
    [
        catmull_rom(p0[0], p1[0], p2[0], p3[0], t),
        catmull_rom(p0[1], p1[1], p2[1], p3[1], t),
        catmull_rom(p0[2], p1[2], p2[2], p3[2], t),
    ]
}
