#![forbid(unsafe_code)]
//! Fixed-capacity telemetry ring window bounds, integer percentile ordering invariants,
//! and frame-budget alert tier clamping.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::telemetry::DEFAULT_MAX_DRAW_CALL_BUDGET;

/// Minimum allowed sample capacity for a telemetry ring window.
pub const MIN_TELEMETRY_WINDOW_CAP: usize = 1;

/// Default sample capacity for a telemetry ring window.
pub const DEFAULT_TELEMETRY_WINDOW_CAP: usize = 64;

/// Maximum allowed sample capacity for a telemetry ring window.
pub const MAX_TELEMETRY_WINDOW_CAP: usize = 512;

/// Target 60 FPS frame-time budget in microseconds (`16.667 ms`).
pub const TARGET_60FPS_FRAME_BUDGET_US: u32 = 16_667;

/// Elevated frame-time threshold in microseconds (`20.0 ms`).
pub const ELEVATED_FRAME_BUDGET_US: u32 = 20_000;

/// Warning frame-time threshold in microseconds (`25.0 ms`).
pub const WARNING_FRAME_BUDGET_US: u32 = 25_000;

/// Critical frame-time threshold in microseconds (`33.333 ms` / 30 FPS).
pub const CRITICAL_FRAME_BUDGET_US: u32 = 33_333;

/// Monotonic frame-budget alert severity tier clamped to `Healthy..=Critical`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum FrameBudgetAlertTier {
    Healthy = 0,
    Elevated = 1,
    Warning = 2,
    Critical = 3,
}

impl FrameBudgetAlertTier {
    /// Zero-based severity rank (`0..=3`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Parses a severity rank, clamping any out-of-range value to `Critical`.
    #[must_use]
    pub const fn from_rank_clamped(rank: u8) -> Self {
        match rank {
            0 => Self::Healthy,
            1 => Self::Elevated,
            2 => Self::Warning,
            _ => Self::Critical,
        }
    }

    /// Canonical lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Elevated => "elevated",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

/// Single deterministic frame telemetry sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryFrameSample {
    /// Frame duration in microseconds.
    pub frame_time_us: u32,
    /// Submitted draw calls during this frame.
    pub draw_calls: u32,
}

/// Integer frame-time summary obeying `min_us <= p50_us <= p95_us <= p99_us <= max_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameTimePercentilesUs {
    pub sample_count: u32,
    pub min_us: u32,
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
    pub max_us: u32,
}

/// Fixed-capacity ring window preserving `samples.len() <= cap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryRingWindow {
    cap: usize,
    write_cursor: usize,
    total_recorded: u64,
    samples: Vec<TelemetryFrameSample>,
}

impl TelemetryRingWindow {
    /// Constructs a new empty ring window with capacity clamped into
    /// `[MIN_TELEMETRY_WINDOW_CAP, MAX_TELEMETRY_WINDOW_CAP]`.
    #[must_use]
    pub fn new_clamped(requested_cap: usize) -> Self {
        let cap = clamp_telemetry_window_cap_pure(requested_cap);
        Self {
            cap,
            write_cursor: 0,
            total_recorded: 0,
            samples: Vec::with_capacity(cap),
        }
    }

    /// Configured clamped capacity.
    #[must_use]
    pub const fn cap(&self) -> usize {
        self.cap
    }

    /// Current number of retained samples (`<= self.cap()`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Returns `true` when no samples have been pushed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Total number of samples recorded since creation (saturating at `u64::MAX`).
    #[must_use]
    pub const fn total_recorded(&self) -> u64 {
        self.total_recorded
    }

    /// Pushes one frame sample, overwriting the oldest slot once `len == cap`.
    pub fn push_sample(&mut self, sample: TelemetryFrameSample) {
        let eff_cap = clamp_telemetry_window_cap_pure(self.cap);
        self.cap = eff_cap;
        if self.samples.len() > eff_cap {
            self.samples.truncate(eff_cap);
        }
        if self.samples.len() < eff_cap {
            self.samples.push(sample);
        } else {
            let slot = self.write_cursor % eff_cap;
            self.samples[slot] = sample;
            self.write_cursor = (slot + 1) % eff_cap;
        }
        self.total_recorded = self.total_recorded.saturating_add(1);
    }

    /// Computes integer frame-time percentiles across currently retained samples.
    #[must_use]
    pub fn frame_time_percentiles(&self) -> Option<FrameTimePercentilesUs> {
        if self.samples.is_empty() {
            return None;
        }
        let mut sorted: Vec<u32> = self.samples.iter().map(|s| s.frame_time_us).collect();
        sorted.sort_unstable();
        compute_percentiles_from_sorted_pure(&sorted)
    }

    /// Returns the worst alert tier observed across retained samples against `draw_call_budget`.
    #[must_use]
    pub fn worst_alert_tier(&self, draw_call_budget: u32) -> FrameBudgetAlertTier {
        let mut worst = FrameBudgetAlertTier::Healthy;
        for sample in &self.samples {
            let tier = classify_frame_budget_alert_pure(
                sample.frame_time_us,
                sample.draw_calls,
                draw_call_budget,
            );
            if tier.rank() > worst.rank() {
                worst = tier;
            }
        }
        worst
    }
}

/// Clamps a requested ring window capacity into `[MIN_TELEMETRY_WINDOW_CAP, MAX_TELEMETRY_WINDOW_CAP]`.
#[must_use]
pub const fn clamp_telemetry_window_cap_pure(requested_cap: usize) -> usize {
    if requested_cap < MIN_TELEMETRY_WINDOW_CAP {
        MIN_TELEMETRY_WINDOW_CAP
    } else if requested_cap > MAX_TELEMETRY_WINDOW_CAP {
        MAX_TELEMETRY_WINDOW_CAP
    } else {
        requested_cap
    }
}

/// Pure transition function returning the bounded window length after pushing one sample.
#[must_use]
pub const fn window_push_len_pure(current_len: usize, requested_cap: usize) -> usize {
    let eff_cap = clamp_telemetry_window_cap_pure(requested_cap);
    if current_len >= eff_cap {
        eff_cap
    } else {
        current_len + 1
    }
}

/// Computes an overflow-safe nearest-rank percentile index for a slice of length `len`.
#[must_use]
pub const fn percentile_index_pure(len: usize, pct: u8) -> usize {
    if len <= 1 {
        return 0;
    }
    let clamped_pct = if pct > 100 { 100 } else { pct } as u64;
    let max_idx = (len - 1) as u64;
    let num = max_idx.saturating_mul(clamped_pct);
    (num / 100) as usize
}

/// Enforces non-decreasing integer percentile order: `min <= p50 <= p95 <= p99 <= max`.
#[must_use]
pub const fn enforce_percentile_ordering_pure(
    sample_count: u32,
    min_us: u32,
    p50_us: u32,
    p95_us: u32,
    p99_us: u32,
    max_us: u32,
) -> FrameTimePercentilesUs {
    let p50 = if p50_us < min_us { min_us } else { p50_us };
    let p95 = if p95_us < p50 { p50 } else { p95_us };
    let p99 = if p99_us < p95 { p95 } else { p99_us };
    let max = if max_us < p99 { p99 } else { max_us };
    FrameTimePercentilesUs {
        sample_count,
        min_us,
        p50_us: p50,
        p95_us: p95,
        p99_us: p99,
        max_us: max,
    }
}

/// Computes integer percentiles from a non-empty sorted slice of frame durations in microseconds.
#[must_use]
pub fn compute_percentiles_from_sorted_pure(sorted_us: &[u32]) -> Option<FrameTimePercentilesUs> {
    if sorted_us.is_empty() {
        return None;
    }
    let len = sorted_us.len();
    let sample_count = u32::try_from(len).unwrap_or(u32::MAX);
    let min_us = sorted_us[0];
    let p50_us = sorted_us[percentile_index_pure(len, 50)];
    let p95_us = sorted_us[percentile_index_pure(len, 95)];
    let p99_us = sorted_us[percentile_index_pure(len, 99)];
    let max_us = sorted_us[len - 1];
    Some(enforce_percentile_ordering_pure(
        sample_count,
        min_us,
        p50_us,
        p95_us,
        p99_us,
        max_us,
    ))
}

/// Classifies a single frame into a monotonic [`FrameBudgetAlertTier`] using integer thresholds.
///
/// A `draw_call_budget` of `0` falls back to [`DEFAULT_MAX_DRAW_CALL_BUDGET`].
#[must_use]
pub const fn classify_frame_budget_alert_pure(
    frame_time_us: u32,
    draw_calls: u32,
    draw_call_budget: u32,
) -> FrameBudgetAlertTier {
    let eff_budget = if draw_call_budget == 0 {
        DEFAULT_MAX_DRAW_CALL_BUDGET
    } else {
        draw_call_budget
    };

    let time_tier = if frame_time_us >= CRITICAL_FRAME_BUDGET_US {
        FrameBudgetAlertTier::Critical
    } else if frame_time_us >= WARNING_FRAME_BUDGET_US {
        FrameBudgetAlertTier::Warning
    } else if frame_time_us >= ELEVATED_FRAME_BUDGET_US {
        FrameBudgetAlertTier::Elevated
    } else {
        FrameBudgetAlertTier::Healthy
    };

    let warning_draws = eff_budget.saturating_add(eff_budget / 4);
    let critical_draws = eff_budget.saturating_add(eff_budget / 2);
    let draw_tier = if draw_calls > critical_draws {
        FrameBudgetAlertTier::Critical
    } else if draw_calls > warning_draws {
        FrameBudgetAlertTier::Warning
    } else if draw_calls > eff_budget {
        FrameBudgetAlertTier::Elevated
    } else {
        FrameBudgetAlertTier::Healthy
    };

    if time_tier.rank() >= draw_tier.rank() {
        time_tier
    } else {
        draw_tier
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_telemetry_window_and_percentile_ordering() {
        let requested_cap: usize = kani::any();
        let current_len: usize = kani::any();
        let eff_cap = clamp_telemetry_window_cap_pure(requested_cap);
        assert!(eff_cap >= MIN_TELEMETRY_WINDOW_CAP);
        assert!(eff_cap <= MAX_TELEMETRY_WINDOW_CAP);

        let next_len = window_push_len_pure(current_len, requested_cap);
        assert!(next_len >= MIN_TELEMETRY_WINDOW_CAP);
        assert!(next_len <= eff_cap);

        let idx50 = percentile_index_pure(eff_cap, 50);
        let idx95 = percentile_index_pure(eff_cap, 95);
        let idx99 = percentile_index_pure(eff_cap, 99);
        assert!(idx50 <= idx95);
        assert!(idx95 <= idx99);
        assert!(idx99 < eff_cap);

        let min_us: u32 = kani::any();
        let p50_us: u32 = kani::any();
        let p95_us: u32 = kani::any();
        let p99_us: u32 = kani::any();
        let max_us: u32 = kani::any();
        let ordered = enforce_percentile_ordering_pure(
            eff_cap as u32,
            min_us,
            p50_us,
            p95_us,
            p99_us,
            max_us,
        );
        assert!(ordered.min_us <= ordered.p50_us);
        assert!(ordered.p50_us <= ordered.p95_us);
        assert!(ordered.p95_us <= ordered.p99_us);
        assert!(ordered.p99_us <= ordered.max_us);
    }

    #[kani::proof]
    fn kani_frame_budget_alert_tier_monotonic_and_clamped() {
        let raw_rank: u8 = kani::any();
        let clamped_tier = FrameBudgetAlertTier::from_rank_clamped(raw_rank);
        assert!(clamped_tier.rank() <= FrameBudgetAlertTier::Critical.rank());

        let t1: u32 = kani::any();
        let t2: u32 = kani::any();
        let draws: u32 = kani::any();
        let budget: u32 = kani::any();
        let (lo_t, hi_t) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
        let tier_lo = classify_frame_budget_alert_pure(lo_t, draws, budget);
        let tier_hi = classify_frame_budget_alert_pure(hi_t, draws, budget);
        assert!(tier_lo.rank() <= tier_hi.rank());
        assert!(tier_hi.rank() <= FrameBudgetAlertTier::Critical.rank());

        let d1: u32 = kani::any();
        let d2: u32 = kani::any();
        let (lo_d, hi_d) = if d1 <= d2 { (d1, d2) } else { (d2, d1) };
        let dt_lo = classify_frame_budget_alert_pure(lo_t, lo_d, budget);
        let dt_hi = classify_frame_budget_alert_pure(lo_t, hi_d, budget);
        assert!(dt_lo.rank() <= dt_hi.rank());
    }
}
