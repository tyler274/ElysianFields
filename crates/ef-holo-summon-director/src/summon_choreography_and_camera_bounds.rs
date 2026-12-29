//! Pure-integer camera clamping, deterministic beat-cue ordering, and summon
//! cut-in duration bounds for holographic summon choreography.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::hash::{FNV_OFFSET_BASIS, fnv_u32};
use crate::types::{SummonPhase, SummonTier};

/// Minimum allowed camera vertical FOV in millidegrees (25.000 deg).
pub const MIN_CAMERA_FOV_MDEG: u32 = 25_000;
/// Maximum allowed camera vertical FOV in millidegrees (90.000 deg).
pub const MAX_CAMERA_FOV_MDEG: u32 = 90_000;
/// Minimum allowed camera distance in millimeters (0.5 m).
pub const MIN_CAMERA_DISTANCE_MM: u32 = 500;
/// Maximum allowed camera distance in millimeters (25.0 m).
pub const MAX_CAMERA_DISTANCE_MM: u32 = 25_000;
/// Minimum allowed camera pitch in millidegrees (-85.000 deg).
pub const MIN_CAMERA_PITCH_MDEG: i32 = -85_000;
/// Maximum allowed camera pitch in millidegrees (+85.000 deg).
pub const MAX_CAMERA_PITCH_MDEG: i32 = 85_000;
/// Minimum allowed summon cut-in duration (`0 ms` instant tactical skip).
pub const MIN_CUTIN_MS: u32 = 0;
/// Hard ceiling on summon cut-in duration in milliseconds.
pub const MAX_CUTIN_MS: u32 = 4_500;
/// Maximum number of beat cues allowed in a single validated sequence.
pub const MAX_BEAT_CUES: usize = 64;
/// Number of unconditional Kani proof harnesses in this module.
pub const HOLO_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer clamped camera parameters (millidegrees / millimeters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClampedCameraPoseInt {
    /// Vertical field of view in millidegrees.
    pub fov_mdeg: u32,
    /// Camera distance from focal anchor in millimeters.
    pub distance_mm: u32,
    /// Camera pitch angle in millidegrees.
    pub pitch_mdeg: i32,
}

/// Single timed choreography beat cue referencing a [`SummonPhase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeatCueSpec {
    /// Stable integer cue identifier.
    pub cue_id: u32,
    /// Trigger timestamp in milliseconds from summon start.
    pub timestamp_ms: u32,
    /// Summon choreography phase associated with this cue.
    pub phase: SummonPhase,
}

/// Errors emitted by fail-closed choreography and camera bound checks.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ChoreographyBoundsError {
    /// Requested cut-in duration exceeded `MAX_CUTIN_MS`.
    #[error("cut-in budget {requested_ms}ms exceeds maximum {max_ms}ms")]
    CutinBudgetExceeded {
        /// Requested duration in milliseconds.
        requested_ms: u32,
        /// Hard ceiling in milliseconds.
        max_ms: u32,
    },
    /// Beat cue sequence exceeded `MAX_BEAT_CUES`.
    #[error("beat cue count {count} exceeds maximum {max}")]
    TooManyBeatCues {
        /// Provided cue count.
        count: usize,
        /// Maximum supported cue count.
        max: usize,
    },
    /// Beat cues were not monotonically ordered by timestamp.
    #[error("beat cue {index} timestamp {curr_ms}ms precedes previous {prev_ms}ms")]
    BeatCueOutOfOrder {
        /// Index of offending cue.
        index: usize,
        /// Previous cue timestamp.
        prev_ms: u32,
        /// Offending cue timestamp.
        curr_ms: u32,
    },
    /// Beat cue timestamp fell outside the configured cut-in budget.
    #[error("beat cue {cue_id} timestamp {timestamp_ms}ms exceeds cut-in budget {cutin_ms}ms")]
    BeatCueExceedsCutinBudget {
        /// Identifier of offending cue.
        cue_id: u32,
        /// Offending timestamp.
        timestamp_ms: u32,
        /// Cut-in budget ceiling.
        cutin_ms: u32,
    },
}

/// Clamps vertical FOV in millidegrees into `MIN_CAMERA_FOV_MDEG..=MAX_CAMERA_FOV_MDEG`.
#[must_use]
pub const fn clamp_camera_fov_mdeg_pure(fov_mdeg: u32) -> u32 {
    if fov_mdeg < MIN_CAMERA_FOV_MDEG {
        MIN_CAMERA_FOV_MDEG
    } else if fov_mdeg > MAX_CAMERA_FOV_MDEG {
        MAX_CAMERA_FOV_MDEG
    } else {
        fov_mdeg
    }
}

/// Clamps camera distance in millimeters into `MIN_CAMERA_DISTANCE_MM..=MAX_CAMERA_DISTANCE_MM`.
#[must_use]
pub const fn clamp_camera_distance_mm_pure(distance_mm: u32) -> u32 {
    if distance_mm < MIN_CAMERA_DISTANCE_MM {
        MIN_CAMERA_DISTANCE_MM
    } else if distance_mm > MAX_CAMERA_DISTANCE_MM {
        MAX_CAMERA_DISTANCE_MM
    } else {
        distance_mm
    }
}

/// Clamps camera pitch in millidegrees into `MIN_CAMERA_PITCH_MDEG..=MAX_CAMERA_PITCH_MDEG`.
#[must_use]
pub const fn clamp_camera_pitch_mdeg_pure(pitch_mdeg: i32) -> i32 {
    if pitch_mdeg < MIN_CAMERA_PITCH_MDEG {
        MIN_CAMERA_PITCH_MDEG
    } else if pitch_mdeg > MAX_CAMERA_PITCH_MDEG {
        MAX_CAMERA_PITCH_MDEG
    } else {
        pitch_mdeg
    }
}

/// Clamps FOV, distance, and pitch simultaneously into safe integer bounds.
#[must_use]
pub const fn clamp_camera_pose_int_pure(
    fov_mdeg: u32,
    distance_mm: u32,
    pitch_mdeg: i32,
) -> ClampedCameraPoseInt {
    ClampedCameraPoseInt {
        fov_mdeg: clamp_camera_fov_mdeg_pure(fov_mdeg),
        distance_mm: clamp_camera_distance_mm_pure(distance_mm),
        pitch_mdeg: clamp_camera_pitch_mdeg_pure(pitch_mdeg),
    }
}

/// Clamps any raw cut-in duration into `MIN_CUTIN_MS..=MAX_CUTIN_MS`.
#[must_use]
pub const fn clamp_cutin_duration_ms_pure(raw_ms: u32) -> u32 {
    if raw_ms > MAX_CUTIN_MS {
        MAX_CUTIN_MS
    } else {
        raw_ms
    }
}

/// Returns the default bounded cut-in duration in milliseconds for a [`SummonTier`].
#[must_use]
pub const fn default_tier_cutin_ms(tier: SummonTier) -> u32 {
    match tier {
        SummonTier::Standard => 1_200,
        SummonTier::Signature => 2_200,
        SummonTier::Ultimate => 3_200,
        SummonTier::BossPhase2 => 3_800,
        SummonTier::AeonEpiphany => MAX_CUTIN_MS,
    }
}

/// Pure check that consecutive beat cue timestamps are monotonic and inside `cutin_ms <= MAX_CUTIN_MS`.
#[must_use]
pub const fn is_cutin_budget_pair_valid_pure(prev_ms: u32, curr_ms: u32, cutin_ms: u32) -> bool {
    prev_ms <= curr_ms && curr_ms <= cutin_ms && cutin_ms <= MAX_CUTIN_MS
}

/// Validates a slice of beat cues against ordering and cut-in budget ceilings,
/// returning a deterministic 64-bit digest reusing `crate::hash`.
///
/// # Errors
/// Fails closed if `cutin_ms > MAX_CUTIN_MS`, `cues.len() > MAX_BEAT_CUES`,
/// timestamps regress, or any cue exceeds `cutin_ms`.
pub fn validate_beat_cue_sequence(
    cues: &[BeatCueSpec],
    cutin_ms: u32,
) -> Result<u64, ChoreographyBoundsError> {
    if cutin_ms > MAX_CUTIN_MS {
        return Err(ChoreographyBoundsError::CutinBudgetExceeded {
            requested_ms: cutin_ms,
            max_ms: MAX_CUTIN_MS,
        });
    }
    if cues.len() > MAX_BEAT_CUES {
        return Err(ChoreographyBoundsError::TooManyBeatCues {
            count: cues.len(),
            max: MAX_BEAT_CUES,
        });
    }
    let mut digest = FNV_OFFSET_BASIS;
    fnv_u32(&mut digest, cutin_ms);
    let mut prev_ms = 0u32;
    for (idx, cue) in cues.iter().enumerate() {
        if idx > 0 && cue.timestamp_ms < prev_ms {
            return Err(ChoreographyBoundsError::BeatCueOutOfOrder {
                index: idx,
                prev_ms,
                curr_ms: cue.timestamp_ms,
            });
        }
        if cue.timestamp_ms > cutin_ms {
            return Err(ChoreographyBoundsError::BeatCueExceedsCutinBudget {
                cue_id: cue.cue_id,
                timestamp_ms: cue.timestamp_ms,
                cutin_ms,
            });
        }
        prev_ms = cue.timestamp_ms;
        fnv_u32(&mut digest, cue.cue_id);
        fnv_u32(&mut digest, cue.timestamp_ms);
        fnv_u32(&mut digest, cue.phase as u32);
    }
    Ok(digest)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_camera_pose_clamps_within_safe_bounds() {
        let fov_mdeg: u32 = kani::any();
        let distance_mm: u32 = kani::any();
        let pitch_mdeg: i32 = kani::any();

        let pose = clamp_camera_pose_int_pure(fov_mdeg, distance_mm, pitch_mdeg);
        assert!((MIN_CAMERA_FOV_MDEG..=MAX_CAMERA_FOV_MDEG).contains(&pose.fov_mdeg));
        assert!((MIN_CAMERA_DISTANCE_MM..=MAX_CAMERA_DISTANCE_MM).contains(&pose.distance_mm));
        assert!((MIN_CAMERA_PITCH_MDEG..=MAX_CAMERA_PITCH_MDEG).contains(&pose.pitch_mdeg));

        let reclamped =
            clamp_camera_pose_int_pure(pose.fov_mdeg, pose.distance_mm, pose.pitch_mdeg);
        assert!(reclamped == pose);
    }

    #[kani::proof]
    fn kani_cutin_budget_and_beat_cue_order_bounds() {
        let raw_ms: u32 = kani::any();
        let clamped_ms = clamp_cutin_duration_ms_pure(raw_ms);
        assert!(clamped_ms <= MAX_CUTIN_MS);

        let prev_ms: u32 = kani::any();
        let curr_ms: u32 = kani::any();
        let cutin_ms: u32 = kani::any();
        let valid = is_cutin_budget_pair_valid_pure(prev_ms, curr_ms, cutin_ms);
        assert!(valid == (prev_ms <= curr_ms && curr_ms <= cutin_ms && cutin_ms <= MAX_CUTIN_MS));
    }
}
