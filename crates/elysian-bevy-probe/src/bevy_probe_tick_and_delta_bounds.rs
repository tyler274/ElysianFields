//! Pure-integer probe tick-count ceiling clamping (`1..=MAX_PROBE_TICKS`),
//! frame-delta microsecond clamping (`1..=100_000` us), and overflow-safe
//! cumulative runtime accounting for `elysian-bevy-probe`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Hard maximum tick count allowed in a bounded headless Bevy probe run.
pub const MAX_PROBE_TICKS: u32 = 10_000;

/// Default tick cap for a bounded headless Bevy probe run.
pub const DEFAULT_PROBE_TICK_CAP: u32 = 240;

/// Minimum allowed frame delta in microseconds (`1 us`).
pub const MIN_FRAME_DELTA_US: u32 = 1;

/// Default 60 FPS frame delta in microseconds (`16_667 us`).
pub const DEFAULT_FRAME_DELTA_US: u32 = 16_667;

/// Maximum allowed frame delta in microseconds (`100_000 us` = `100 ms`).
pub const MAX_FRAME_DELTA_US: u32 = 100_000;

/// Hard maximum cumulative runtime budget in microseconds (`1 hour`).
pub const MAX_CUMULATIVE_RUNTIME_US: u64 = 3_600_000_000;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by Bevy probe tick and delta bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BevyProbeBoundsError {
    /// Declared tick count was zero.
    ZeroProbeTicks,
    /// Executed or requested ticks exceeded the clamped tick cap.
    ProbeTickCapExceeded { ticks: u32, cap: u32 },
    /// Frame delta fell outside `MIN_FRAME_DELTA_US..=MAX_FRAME_DELTA_US`.
    FrameDeltaOutOfBounds { delta_us: u32 },
    /// Accumulating `elapsed_us + delta_us` overflowed `u64`.
    RuntimeOverflow,
    /// Cumulative runtime exceeded the configured runtime budget.
    RuntimeBudgetExceeded { elapsed_us: u64, budget_us: u64 },
}

/// Pure-integer tick and cumulative-runtime state for a bounded probe run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeTickClockState {
    /// Total ticks executed so far (`<= tick_cap`).
    pub ticks_executed: u32,
    /// Clamped tick ceiling (`1..=MAX_PROBE_TICKS`).
    pub tick_cap: u32,
    /// Cumulative elapsed runtime in microseconds (`<= runtime_budget_us`).
    pub elapsed_us: u64,
    /// Clamped runtime budget in microseconds (`<= MAX_CUMULATIVE_RUNTIME_US`).
    pub runtime_budget_us: u64,
}

impl ProbeTickClockState {
    /// Creates a new bounded probe clock with limits clamped safely.
    #[must_use]
    pub const fn new(requested_tick_cap: u32, requested_runtime_budget_us: u64) -> Self {
        let runtime_budget_us = if requested_runtime_budget_us > MAX_CUMULATIVE_RUNTIME_US {
            MAX_CUMULATIVE_RUNTIME_US
        } else {
            requested_runtime_budget_us
        };
        Self {
            ticks_executed: 0,
            tick_cap: clamp_probe_tick_cap_pure(requested_tick_cap),
            elapsed_us: 0,
            runtime_budget_us,
        }
    }

    /// Advances the probe clock by one clamped frame delta, failing closed on
    /// tick-cap exhaustion, `u64` overflow, or runtime-budget exceedance.
    pub const fn step_tick_pure(self, raw_delta_us: u32) -> Result<Self, BevyProbeBoundsError> {
        if self.ticks_executed >= self.tick_cap {
            return Err(BevyProbeBoundsError::ProbeTickCapExceeded {
                ticks: self.ticks_executed,
                cap: self.tick_cap,
            });
        }
        let delta_us = clamp_frame_delta_us_pure(raw_delta_us);
        let next_elapsed = match checked_accumulate_runtime_us_pure(
            self.elapsed_us,
            delta_us,
            self.runtime_budget_us,
        ) {
            Ok(val) => val,
            Err(err) => return Err(err),
        };
        Ok(Self {
            ticks_executed: self.ticks_executed + 1,
            tick_cap: self.tick_cap,
            elapsed_us: next_elapsed,
            runtime_budget_us: self.runtime_budget_us,
        })
    }
}

/// Idempotently clamps a requested probe tick cap into `1..=MAX_PROBE_TICKS`.
#[must_use]
pub const fn clamp_probe_tick_cap_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_PROBE_TICKS {
        MAX_PROBE_TICKS
    } else {
        requested
    }
}

/// Validates that `ticks` lies in `1..=clamp_probe_tick_cap_pure(requested_cap)`.
pub const fn validate_probe_tick_count_pure(
    ticks: u32,
    requested_cap: u32,
) -> Result<u32, BevyProbeBoundsError> {
    if ticks == 0 {
        return Err(BevyProbeBoundsError::ZeroProbeTicks);
    }
    let cap = clamp_probe_tick_cap_pure(requested_cap);
    if ticks > cap {
        return Err(BevyProbeBoundsError::ProbeTickCapExceeded { ticks, cap });
    }
    Ok(ticks)
}

/// Idempotently clamps a frame delta in microseconds into
/// `MIN_FRAME_DELTA_US..=MAX_FRAME_DELTA_US` (`1..=100_000`).
#[must_use]
pub const fn clamp_frame_delta_us_pure(requested_us: u32) -> u32 {
    if requested_us < MIN_FRAME_DELTA_US {
        MIN_FRAME_DELTA_US
    } else if requested_us > MAX_FRAME_DELTA_US {
        MAX_FRAME_DELTA_US
    } else {
        requested_us
    }
}

/// Strictly validates that `delta_us` lies in `MIN_FRAME_DELTA_US..=MAX_FRAME_DELTA_US`.
pub const fn validate_frame_delta_us_pure(delta_us: u32) -> Result<u32, BevyProbeBoundsError> {
    if delta_us < MIN_FRAME_DELTA_US || delta_us > MAX_FRAME_DELTA_US {
        return Err(BevyProbeBoundsError::FrameDeltaOutOfBounds { delta_us });
    }
    Ok(delta_us)
}

/// Safely accumulates `elapsed_us + delta_us`, failing closed on `u64`
/// overflow or when the result exceeds `budget_us`.
pub const fn checked_accumulate_runtime_us_pure(
    elapsed_us: u64,
    delta_us: u32,
    budget_us: u64,
) -> Result<u64, BevyProbeBoundsError> {
    let Some(next) = elapsed_us.checked_add(delta_us as u64) else {
        return Err(BevyProbeBoundsError::RuntimeOverflow);
    };
    if next > budget_us {
        return Err(BevyProbeBoundsError::RuntimeBudgetExceeded {
            elapsed_us: next,
            budget_us,
        });
    }
    Ok(next)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_CUMULATIVE_RUNTIME_US, MAX_FRAME_DELTA_US, MAX_PROBE_TICKS, MIN_FRAME_DELTA_US,
        ProbeTickClockState, checked_accumulate_runtime_us_pure, clamp_frame_delta_us_pure,
        clamp_probe_tick_cap_pure, validate_frame_delta_us_pure, validate_probe_tick_count_pure,
    };

    #[kani::proof]
    fn kani_probe_tick_cap_and_frame_delta_bounds() {
        let requested_cap: u32 = kani::any();
        let ticks: u32 = kani::any();
        let delta_us: u32 = kani::any();

        let eff_cap = clamp_probe_tick_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_PROBE_TICKS);
        assert_eq!(clamp_probe_tick_cap_pure(eff_cap), eff_cap);
        assert_eq!(
            validate_probe_tick_count_pure(ticks, requested_cap).is_ok(),
            ticks >= 1 && ticks <= eff_cap
        );

        let clamped_delta = clamp_frame_delta_us_pure(delta_us);
        assert!(clamped_delta >= MIN_FRAME_DELTA_US && clamped_delta <= MAX_FRAME_DELTA_US);
        assert_eq!(clamp_frame_delta_us_pure(clamped_delta), clamped_delta);
        assert_eq!(
            validate_frame_delta_us_pure(delta_us).is_ok(),
            delta_us >= MIN_FRAME_DELTA_US && delta_us <= MAX_FRAME_DELTA_US
        );
    }

    #[kani::proof]
    fn kani_probe_cumulative_runtime_overflow_safe() {
        let elapsed_us: u64 = kani::any();
        let delta_us: u32 = kani::any();
        let budget_us: u64 = kani::any();
        let requested_cap: u32 = kani::any();

        let acc = checked_accumulate_runtime_us_pure(elapsed_us, delta_us, budget_us);
        let expected_ok = elapsed_us
            .checked_add(delta_us as u64)
            .is_some_and(|sum| sum <= budget_us);
        assert_eq!(acc.is_ok(), expected_ok);
        if let Ok(next) = acc {
            assert!(next >= elapsed_us);
            assert!(next <= budget_us);
        }

        let clock = ProbeTickClockState::new(requested_cap, budget_us);
        assert!(clock.tick_cap >= 1 && clock.tick_cap <= MAX_PROBE_TICKS);
        assert!(clock.runtime_budget_us <= MAX_CUMULATIVE_RUNTIME_US);
        if let Ok(after) = clock.step_tick_pure(delta_us) {
            assert_eq!(after.ticks_executed, 1);
            assert!(after.elapsed_us <= after.runtime_budget_us);
        }
    }
}
