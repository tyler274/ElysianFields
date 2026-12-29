//! Pure-integer VFX keyframe timestamp monotonicity (`next.t_ms >= prev.t_ms`,
//! `t_ms <= duration_ms`), active effect cap clamping (`<= MAX_ACTIVE_VFX`), and
//! opacity/intensity basis-point clamping (`0..=10_000`).
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::timeline::CompiledChoreography;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const VFX_BPS_SCALE: u16 = 10_000;

/// Hard ceiling for concurrent active VFX effect instances.
pub const MAX_ACTIVE_VFX: u32 = 128;

/// Default cap for concurrent active VFX effect instances.
pub const DEFAULT_MAX_ACTIVE_VFX: u32 = 32;

/// Hard ceiling for a single VFX timeline duration in milliseconds (30 seconds).
pub const MAX_VFX_DURATION_MS: u64 = 30_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const VFX_TIMELINE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by VFX timeline keyframe, duration, and active-cap guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VfxTimelineBoundsError {
    #[error("VFX timeline duration {duration_ms} ms exceeds maximum {max_ms} ms")]
    DurationTooLong { duration_ms: u64, max_ms: u64 },
    #[error("VFX keyframe timestamp {next_ms} ms regresses before previous {prev_ms} ms")]
    OutOfOrderKeyframe { prev_ms: u64, next_ms: u64 },
    #[error("VFX keyframe timestamp {t_ms} ms exceeds timeline duration {duration_ms} ms")]
    KeyframePastDuration { t_ms: u64, duration_ms: u64 },
}

/// Clamps any opacity or intensity value strictly inside `0..=10_000` bps.
#[must_use]
pub const fn clamp_intensity_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > VFX_BPS_SCALE {
        VFX_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Clamps an active VFX cap strictly inside `1..=MAX_ACTIVE_VFX`.
#[must_use]
pub const fn clamp_active_vfx_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap == 0 {
        1
    } else if raw_cap > MAX_ACTIVE_VFX {
        MAX_ACTIVE_VFX
    } else {
        raw_cap
    }
}

/// Acquires up to `requested` active VFX slots while strictly enforcing `next_active <= cap`.
///
/// Returns `(next_active, granted, rejected)`.
#[must_use]
pub const fn acquire_vfx_slots_bounded_pure(
    active: u32,
    requested: u32,
    cap: u32,
) -> (u32, u32, u32) {
    let headroom = cap.saturating_sub(active);
    let granted = if requested <= headroom {
        requested
    } else {
        headroom
    };
    let rejected = requested - granted;
    let next_active = active.saturating_add(granted);
    (next_active, granted, rejected)
}

/// Releases up to `release` active VFX slots without underflow.
///
/// Returns `(next_active, actual_released)`.
#[must_use]
pub const fn release_vfx_slots_bounded_pure(active: u32, release: u32) -> (u32, u32) {
    let actual_released = if release <= active { release } else { active };
    (active - actual_released, actual_released)
}

/// Validates a single keyframe transition against monotonic ordering and duration cap.
pub const fn validate_keyframe_step_pure(
    prev_t_ms: u64,
    next_t_ms: u64,
    duration_ms: u64,
) -> Result<(), VfxTimelineBoundsError> {
    if duration_ms > MAX_VFX_DURATION_MS {
        return Err(VfxTimelineBoundsError::DurationTooLong {
            duration_ms,
            max_ms: MAX_VFX_DURATION_MS,
        });
    }
    if next_t_ms < prev_t_ms {
        return Err(VfxTimelineBoundsError::OutOfOrderKeyframe {
            prev_ms: prev_t_ms,
            next_ms: next_t_ms,
        });
    }
    if next_t_ms > duration_ms {
        return Err(VfxTimelineBoundsError::KeyframePastDuration {
            t_ms: next_t_ms,
            duration_ms,
        });
    }
    Ok(())
}

/// Validates monotonic ordering and duration containment across a timestamp slice.
pub fn validate_keyframe_timestamps_slice(
    timestamps_ms: &[u64],
    duration_ms: u64,
) -> Result<(), VfxTimelineBoundsError> {
    if duration_ms > MAX_VFX_DURATION_MS {
        return Err(VfxTimelineBoundsError::DurationTooLong {
            duration_ms,
            max_ms: MAX_VFX_DURATION_MS,
        });
    }
    let mut prev = 0_u64;
    for &t_ms in timestamps_ms {
        validate_keyframe_step_pure(prev, t_ms, duration_ms)?;
        prev = t_ms;
    }
    Ok(())
}

/// Validates monotonic ordering and duration containment for a [`CompiledChoreography`].
pub fn validate_compiled_choreography_timestamps(
    choreo: &CompiledChoreography,
) -> Result<(), VfxTimelineBoundsError> {
    let duration_ms = choreo.total_duration_ms;
    if duration_ms > MAX_VFX_DURATION_MS {
        return Err(VfxTimelineBoundsError::DurationTooLong {
            duration_ms,
            max_ms: MAX_VFX_DURATION_MS,
        });
    }
    let mut prev = 0_u64;
    for kf in &choreo.keyframes {
        validate_keyframe_step_pure(prev, kf.time_ms, duration_ms)?;
        prev = kf.time_ms;
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `validate_keyframe_step_pure` rejects durations
    /// over `MAX_VFX_DURATION_MS`, out-of-order timestamps, and past-duration keyframes.
    #[kani::proof]
    fn proof_vfx_keyframe_monotonic_and_duration_bounds() {
        let prev_t: u64 = kani::any();
        let next_t: u64 = kani::any();
        let duration: u64 = kani::any();

        let res = validate_keyframe_step_pure(prev_t, next_t, duration);
        let expected_ok = duration <= MAX_VFX_DURATION_MS && next_t >= prev_t && next_t <= duration;
        assert!(res.is_ok() == expected_ok);
    }

    /// Proves unconditionally that active VFX cap clamping, slot allocation/release
    /// conservation, and opacity/intensity basis-point clamping stay strictly bounded.
    #[kani::proof]
    fn proof_vfx_active_cap_and_opacity_bps_bounds() {
        let raw_bps: u16 = kani::any();
        assert!(clamp_intensity_bps_pure(raw_bps) <= VFX_BPS_SCALE);

        let raw_cap: u32 = kani::any();
        let clamped_cap = clamp_active_vfx_cap_pure(raw_cap);
        assert!(clamped_cap >= 1 && clamped_cap <= MAX_ACTIVE_VFX);

        let active: u32 = kani::any();
        let requested: u32 = kani::any();
        let cap: u32 = kani::any();
        let (next_active, granted, rejected) =
            acquire_vfx_slots_bounded_pure(active, requested, cap);
        assert!(granted.checked_add(rejected) == Some(requested));
        assert!(active.checked_add(granted) == Some(next_active));
        if active <= cap {
            assert!(next_active <= cap);
        }

        let release: u32 = kani::any();
        let (after_release, released) = release_vfx_slots_bounded_pure(next_active, release);
        assert!(after_release.checked_add(released) == Some(next_active));
    }
}
