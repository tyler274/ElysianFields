#![forbid(unsafe_code)]
//! Deterministic summon timeline phase progression bounds, concurrent 3D FX emitter
//! cap clamping, and reduced-motion flash ceiling clamping.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::types::FxMode;

/// Minimum allowed summon timeline duration in milliseconds (matches `BatchedBanner`).
pub const MIN_SUMMON_DURATION_MS: u32 = 160;

/// Maximum allowed summon timeline duration in milliseconds.
pub const MAX_SUMMON_DURATION_MS: u32 = 10_000;

/// Minimum allowed concurrent 3D FX emitter cap.
pub const MIN_FX_EMITTER_CAP: u16 = 1;

/// Default concurrent 3D FX emitter cap (matches `ClarityThrottlePolicy::default()`).
pub const DEFAULT_FX_EMITTER_CAP: u16 = 256;

/// Hard ceiling for concurrent 3D FX emitter cap configuration.
pub const MAX_FX_EMITTER_CAP: u16 = 1_024;

/// Standard maximum screen-flash intensity in permille (`1000` = 100%).
pub const STANDARD_MAX_FLASH_PERMILLE: u16 = 1_000;

/// Reduced-motion maximum screen-flash intensity in permille (`250` = 25%).
pub const REDUCED_MOTION_MAX_FLASH_PERMILLE: u16 = 250;

/// Standard maximum flash pulse rate in hertz.
pub const STANDARD_MAX_FLASH_HZ: u16 = 12;

/// Reduced-motion maximum flash pulse rate in hertz (below photosensitive threshold).
pub const REDUCED_MOTION_MAX_FLASH_HZ: u16 = 2;

/// Monotonic lifecycle phase of a summon choreography timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SummonTimelinePhase {
    Intro = 0,
    Manifest = 1,
    Peak = 2,
    Settle = 3,
    Complete = 4,
}

impl SummonTimelinePhase {
    /// Zero-based ordinal rank for monotonic comparison.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Parses an ordinal rank into [`SummonTimelinePhase`].
    #[must_use]
    pub const fn from_rank(rank: u8) -> Option<Self> {
        match rank {
            0 => Some(Self::Intro),
            1 => Some(Self::Manifest),
            2 => Some(Self::Peak),
            3 => Some(Self::Settle),
            4 => Some(Self::Complete),
            _ => None,
        }
    }

    /// Canonical lowercase identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Manifest => "manifest",
            Self::Peak => "peak",
            Self::Settle => "settle",
            Self::Complete => "complete",
        }
    }
}

/// Bounded progress state for a single summon timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummonTimelineBoundsState {
    pub elapsed_ms: u32,
    pub duration_ms: u32,
    pub phase: SummonTimelinePhase,
}

impl SummonTimelineBoundsState {
    /// Constructs a new timeline state starting at `0 ms` with clamped duration.
    #[must_use]
    pub const fn new_clamped(duration_ms: u32) -> Self {
        Self {
            elapsed_ms: 0,
            duration_ms: clamp_summon_duration_ms_pure(duration_ms),
            phase: SummonTimelinePhase::Intro,
        }
    }

    /// Returns `true` when the timeline has reached its clamped duration.
    #[must_use]
    pub const fn is_complete(self) -> bool {
        self.elapsed_ms >= self.duration_ms
    }
}

/// Clamped emitter reservation outcome guaranteeing `granted + rejected == requested`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmitterReservationOutcome {
    pub active_after: u16,
    pub cap: u16,
    pub granted: u16,
    pub rejected: u16,
}

/// Clamped screen-flash envelope used by hologram entrance and burst shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashEnvelope {
    pub intensity_permille: u16,
    pub pulse_rate_hz: u16,
}

/// Clamps a summon duration into `[MIN_SUMMON_DURATION_MS, MAX_SUMMON_DURATION_MS]`.
#[must_use]
pub const fn clamp_summon_duration_ms_pure(duration_ms: u32) -> u32 {
    if duration_ms < MIN_SUMMON_DURATION_MS {
        MIN_SUMMON_DURATION_MS
    } else if duration_ms > MAX_SUMMON_DURATION_MS {
        MAX_SUMMON_DURATION_MS
    } else {
        duration_ms
    }
}

/// Computes normalized timeline progress in permille (`0..=1_000`) without overflow.
#[must_use]
pub const fn timeline_progress_permille_pure(elapsed_ms: u32, duration_ms: u32) -> u16 {
    let eff_duration = clamp_summon_duration_ms_pure(duration_ms);
    let clamped_elapsed = if elapsed_ms > eff_duration {
        eff_duration
    } else {
        elapsed_ms
    };
    ((clamped_elapsed as u64 * 1_000) / eff_duration as u64) as u16
}

/// Maps clamped timeline progress to a monotonic [`SummonTimelinePhase`].
#[must_use]
pub const fn phase_for_progress_pure(elapsed_ms: u32, duration_ms: u32) -> SummonTimelinePhase {
    let eff_duration = clamp_summon_duration_ms_pure(duration_ms);
    if elapsed_ms == 0 {
        return SummonTimelinePhase::Intro;
    }
    if elapsed_ms >= eff_duration {
        return SummonTimelinePhase::Complete;
    }
    let permille = timeline_progress_permille_pure(elapsed_ms, eff_duration);
    if permille <= 333 {
        SummonTimelinePhase::Manifest
    } else if permille <= 666 {
        SummonTimelinePhase::Peak
    } else {
        SummonTimelinePhase::Settle
    }
}

/// Advances a summon timeline strictly forward while clamping `elapsed_ms <= duration_ms`.
#[must_use]
pub const fn advance_summon_timeline_pure(
    state: SummonTimelineBoundsState,
    delta_ms: u32,
) -> SummonTimelineBoundsState {
    let eff_duration = clamp_summon_duration_ms_pure(state.duration_ms);
    let base_elapsed = if state.elapsed_ms > eff_duration {
        eff_duration
    } else {
        state.elapsed_ms
    };
    let next_sum = base_elapsed.saturating_add(delta_ms);
    let next_elapsed = if next_sum > eff_duration {
        eff_duration
    } else {
        next_sum
    };
    let computed_phase = phase_for_progress_pure(next_elapsed, eff_duration);
    let next_phase = if computed_phase.rank() < state.phase.rank() {
        state.phase
    } else {
        computed_phase
    };
    SummonTimelineBoundsState {
        elapsed_ms: next_elapsed,
        duration_ms: eff_duration,
        phase: next_phase,
    }
}

/// Clamps an emitter cap into `[MIN_FX_EMITTER_CAP, MAX_FX_EMITTER_CAP]`.
#[must_use]
pub const fn clamp_emitter_cap_pure(requested_cap: u16) -> u16 {
    if requested_cap < MIN_FX_EMITTER_CAP {
        MIN_FX_EMITTER_CAP
    } else if requested_cap > MAX_FX_EMITTER_CAP {
        MAX_FX_EMITTER_CAP
    } else {
        requested_cap
    }
}

/// Reserves emitters against a clamped concurrent cap, preserving
/// `active_after <= cap` and `granted + rejected == requested`.
#[must_use]
pub const fn reserve_emitters_bounded_pure(
    active: u16,
    cap: u16,
    requested: u16,
) -> EmitterReservationOutcome {
    let eff_cap = clamp_emitter_cap_pure(cap);
    let eff_active = if active > eff_cap { eff_cap } else { active };
    let headroom = eff_cap - eff_active;
    let granted = if requested <= headroom {
        requested
    } else {
        headroom
    };
    let rejected = requested - granted;
    EmitterReservationOutcome {
        active_after: eff_active + granted,
        cap: eff_cap,
        granted,
        rejected,
    }
}

/// Releases emitters safely without underflow.
#[must_use]
pub const fn release_emitters_bounded_pure(active: u16, release: u16) -> u16 {
    active.saturating_sub(release)
}

/// Demotes `desired` [`FxMode`] until its `emitter_cap()` fits inside remaining headroom,
/// falling back to [`FxMode::BatchedBanner`] when headroom is exhausted.
#[must_use]
pub const fn select_clamped_mode_for_emitter_budget_pure(
    desired: FxMode,
    active: u16,
    cap: u16,
) -> FxMode {
    let eff_cap = clamp_emitter_cap_pure(cap);
    let eff_active = if active > eff_cap { eff_cap } else { active };
    let mut mode = desired;
    loop {
        if eff_active.saturating_add(mode.emitter_cap()) <= eff_cap {
            return mode;
        }
        if matches!(mode, FxMode::BatchedBanner) {
            return FxMode::BatchedBanner;
        }
        mode = mode.demote();
    }
}

/// Clamps flash intensity and pulse rate, enforcing lower ceilings when `reduced_motion` is true.
#[must_use]
pub const fn clamp_flash_envelope_pure(
    intensity_permille: u16,
    pulse_rate_hz: u16,
    reduced_motion: bool,
) -> FlashEnvelope {
    let (max_intensity, max_hz) = if reduced_motion {
        (
            REDUCED_MOTION_MAX_FLASH_PERMILLE,
            REDUCED_MOTION_MAX_FLASH_HZ,
        )
    } else {
        (STANDARD_MAX_FLASH_PERMILLE, STANDARD_MAX_FLASH_HZ)
    };
    let clamped_intensity = if intensity_permille > max_intensity {
        max_intensity
    } else {
        intensity_permille
    };
    let clamped_hz = if pulse_rate_hz > max_hz {
        max_hz
    } else {
        pulse_rate_hz
    };
    FlashEnvelope {
        intensity_permille: clamped_intensity,
        pulse_rate_hz: clamped_hz,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_summon_timeline_monotonic_and_bounded() {
        let duration_raw: u32 = kani::any();
        let initial_elapsed: u32 = kani::any();
        let delta_ms: u32 = kani::any();

        let duration_ms = clamp_summon_duration_ms_pure(duration_raw);
        assert!(duration_ms >= MIN_SUMMON_DURATION_MS);
        assert!(duration_ms <= MAX_SUMMON_DURATION_MS);

        let clamped_init = if initial_elapsed > duration_ms {
            duration_ms
        } else {
            initial_elapsed
        };
        let state = SummonTimelineBoundsState {
            elapsed_ms: clamped_init,
            duration_ms,
            phase: phase_for_progress_pure(clamped_init, duration_ms),
        };
        let next = advance_summon_timeline_pure(state, delta_ms);

        assert!(next.duration_ms == duration_ms);
        assert!(next.elapsed_ms >= state.elapsed_ms);
        assert!(next.elapsed_ms <= next.duration_ms);
        assert!(next.phase.rank() >= state.phase.rank());
        assert!(timeline_progress_permille_pure(next.elapsed_ms, next.duration_ms) <= 1_000);
        if next.elapsed_ms == next.duration_ms {
            assert!(next.phase == SummonTimelinePhase::Complete);
        }
    }

    #[kani::proof]
    fn kani_emitter_cap_and_reduced_motion_flash_bounded() {
        let active: u16 = kani::any();
        let cap: u16 = kani::any();
        let requested: u16 = kani::any();

        let out = reserve_emitters_bounded_pure(active, cap, requested);
        assert!(out.cap >= MIN_FX_EMITTER_CAP);
        assert!(out.cap <= MAX_FX_EMITTER_CAP);
        assert!(out.active_after <= out.cap);
        assert!(out.granted + out.rejected == requested);

        let release: u16 = kani::any();
        let released = release_emitters_bounded_pure(out.active_after, release);
        assert!(released <= out.active_after);

        let intensity: u16 = kani::any();
        let hz: u16 = kani::any();
        let standard = clamp_flash_envelope_pure(intensity, hz, false);
        let reduced = clamp_flash_envelope_pure(intensity, hz, true);

        assert!(standard.intensity_permille <= STANDARD_MAX_FLASH_PERMILLE);
        assert!(standard.pulse_rate_hz <= STANDARD_MAX_FLASH_HZ);
        assert!(reduced.intensity_permille <= REDUCED_MOTION_MAX_FLASH_PERMILLE);
        assert!(reduced.pulse_rate_hz <= REDUCED_MOTION_MAX_FLASH_HZ);
        assert!(reduced.intensity_permille <= standard.intensity_permille);
        assert!(reduced.pulse_rate_hz <= standard.pulse_rate_hz);
    }
}
