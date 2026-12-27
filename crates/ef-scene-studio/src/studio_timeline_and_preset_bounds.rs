#![forbid(unsafe_code)]
//! Scene timeline duration clamping (`0..=MAX_TIMELINE_MS`), preset-slot index bounds
//! (`idx < preset_count <= MAX_PRESETS`), and camera FOV decidegree clamping (`200..=950`).
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::scene_doc::SCENE_DOC_SCHEMA_VERSION;

/// Minimum allowed scene timeline duration in milliseconds.
pub const MIN_TIMELINE_MS: u32 = 0;

/// Default scene timeline duration in milliseconds.
pub const DEFAULT_TIMELINE_MS: u32 = 5_000;

/// Hard upper bound for scene timeline duration in milliseconds (5 minutes).
pub const MAX_TIMELINE_MS: u32 = 300_000;

/// Minimum allowed preset-slot count.
pub const MIN_PRESETS: u16 = 1;

/// Default preset-slot count.
pub const DEFAULT_PRESETS: u16 = 16;

/// Hard upper bound for preset-slot count.
pub const MAX_PRESETS: u16 = 256;

/// Minimum allowed vertical camera FOV in decidegrees (`20.0 deg`).
pub const MIN_CAMERA_FOV_DDEG: u16 = 200;

/// Default vertical camera FOV in decidegrees (`45.0 deg`).
pub const DEFAULT_CAMERA_FOV_DDEG: u16 = 450;

/// Maximum allowed vertical camera FOV in decidegrees (`95.0 deg`).
pub const MAX_CAMERA_FOV_DDEG: u16 = 950;

/// Re-exported scene document schema version.
pub const STUDIO_SCENE_SCHEMA_VERSION: u32 = SCENE_DOC_SCHEMA_VERSION;

/// Deterministic error returned when timeline, preset, or camera FOV bounds fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioBoundError {
    /// Timeline duration exceeded [`MAX_TIMELINE_MS`].
    TimelineDurationExceeded { duration_ms: u32 },
    /// Preset count was zero or exceeded [`MAX_PRESETS`].
    InvalidPresetCount { preset_count: u16 },
    /// Preset index fell outside `0..preset_count`.
    PresetIndexOutOfRange {
        preset_index: u16,
        preset_count: u16,
    },
    /// Camera FOV fell outside `MIN_CAMERA_FOV_DDEG..=MAX_CAMERA_FOV_DDEG`.
    CameraFovOutOfRange { fov_ddeg: u16 },
}

/// Clamps a scene timeline duration strictly into `0..=MAX_TIMELINE_MS`.
#[must_use]
pub const fn clamp_timeline_ms_pure(duration_ms: u32) -> u32 {
    if duration_ms > MAX_TIMELINE_MS {
        MAX_TIMELINE_MS
    } else {
        duration_ms
    }
}

/// Validates that `duration_ms` lies inside `0..=MAX_TIMELINE_MS`.
pub const fn validate_timeline_ms_pure(duration_ms: u32) -> Result<u32, StudioBoundError> {
    if duration_ms > MAX_TIMELINE_MS {
        return Err(StudioBoundError::TimelineDurationExceeded { duration_ms });
    }
    Ok(duration_ms)
}

/// Validates that `1 <= preset_count <= MAX_PRESETS` and `preset_index < preset_count`.
pub const fn validate_preset_slot_pure(
    preset_index: u16,
    preset_count: u16,
) -> Result<u16, StudioBoundError> {
    if preset_count < MIN_PRESETS || preset_count > MAX_PRESETS {
        return Err(StudioBoundError::InvalidPresetCount { preset_count });
    }
    if preset_index >= preset_count {
        return Err(StudioBoundError::PresetIndexOutOfRange {
            preset_index,
            preset_count,
        });
    }
    Ok(preset_index)
}

/// Clamps `preset_count` into `1..=MAX_PRESETS` and `preset_index` strictly into `0..eff_count`.
#[must_use]
pub const fn clamp_preset_slot_pure(preset_index: u16, preset_count: u16) -> u16 {
    let eff_count = if preset_count < MIN_PRESETS {
        MIN_PRESETS
    } else if preset_count > MAX_PRESETS {
        MAX_PRESETS
    } else {
        preset_count
    };
    if preset_index >= eff_count {
        eff_count - 1
    } else {
        preset_index
    }
}

/// Clamps vertical camera FOV in decidegrees strictly into
/// `MIN_CAMERA_FOV_DDEG..=MAX_CAMERA_FOV_DDEG`.
#[must_use]
pub const fn clamp_camera_fov_ddeg_pure(raw_ddeg: u16) -> u16 {
    if raw_ddeg < MIN_CAMERA_FOV_DDEG {
        MIN_CAMERA_FOV_DDEG
    } else if raw_ddeg > MAX_CAMERA_FOV_DDEG {
        MAX_CAMERA_FOV_DDEG
    } else {
        raw_ddeg
    }
}

/// Validates vertical camera FOV in decidegrees inside
/// `MIN_CAMERA_FOV_DDEG..=MAX_CAMERA_FOV_DDEG`.
pub const fn validate_camera_fov_ddeg_pure(raw_ddeg: u16) -> Result<u16, StudioBoundError> {
    if raw_ddeg < MIN_CAMERA_FOV_DDEG || raw_ddeg > MAX_CAMERA_FOV_DDEG {
        return Err(StudioBoundError::CameraFovOutOfRange { fov_ddeg: raw_ddeg });
    }
    Ok(raw_ddeg)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_timeline_duration_and_camera_fov_bounds() {
        let duration_ms: u32 = kani::any();
        let clamped_ms = clamp_timeline_ms_pure(duration_ms);
        assert!(clamped_ms <= MAX_TIMELINE_MS);
        match validate_timeline_ms_pure(duration_ms) {
            Ok(d) => assert!(d == duration_ms && d <= MAX_TIMELINE_MS),
            Err(StudioBoundError::TimelineDurationExceeded { duration_ms: bad }) => {
                assert!(bad == duration_ms && duration_ms > MAX_TIMELINE_MS);
            }
            Err(_) => assert!(false),
        }

        let fov: u16 = kani::any();
        let clamped_fov = clamp_camera_fov_ddeg_pure(fov);
        assert!(clamped_fov >= MIN_CAMERA_FOV_DDEG && clamped_fov <= MAX_CAMERA_FOV_DDEG);
        match validate_camera_fov_ddeg_pure(fov) {
            Ok(f) => assert!(f == fov && f >= MIN_CAMERA_FOV_DDEG && f <= MAX_CAMERA_FOV_DDEG),
            Err(StudioBoundError::CameraFovOutOfRange { fov_ddeg }) => {
                assert!(
                    fov_ddeg == fov && (fov < MIN_CAMERA_FOV_DDEG || fov > MAX_CAMERA_FOV_DDEG)
                );
            }
            Err(_) => assert!(false),
        }
    }

    #[kani::proof]
    fn kani_preset_slot_index_bounds_exact() {
        let preset_index: u16 = kani::any();
        let preset_count: u16 = kani::any();

        let eff_count = if preset_count < MIN_PRESETS {
            MIN_PRESETS
        } else if preset_count > MAX_PRESETS {
            MAX_PRESETS
        } else {
            preset_count
        };
        let clamped_idx = clamp_preset_slot_pure(preset_index, preset_count);
        assert!(clamped_idx < eff_count);

        match validate_preset_slot_pure(preset_index, preset_count) {
            Ok(idx) => {
                assert!(preset_count >= MIN_PRESETS && preset_count <= MAX_PRESETS);
                assert!(idx == preset_index && idx < preset_count);
            }
            Err(StudioBoundError::InvalidPresetCount { preset_count: bad }) => {
                assert!(
                    bad == preset_count
                        && (preset_count < MIN_PRESETS || preset_count > MAX_PRESETS)
                );
            }
            Err(StudioBoundError::PresetIndexOutOfRange {
                preset_index: idx,
                preset_count: cnt,
            }) => {
                assert!(idx == preset_index && cnt == preset_count);
                assert!(preset_count >= MIN_PRESETS && preset_count <= MAX_PRESETS);
                assert!(preset_index >= preset_count);
            }
            Err(_) => assert!(false),
        }
    }
}
