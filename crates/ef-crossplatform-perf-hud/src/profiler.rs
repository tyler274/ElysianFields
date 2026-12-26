#![forbid(unsafe_code)]
//! Live 120-frame integer-microsecond telemetry and GPU-arena memory profiler HUD.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::negotiator::{
    ARENA_WATERMARK_HIGH_PCT, PlatformTarget, RenderQualityTier, ThermalState, TierProfile,
};

/// Rolling frame-time histogram window length.
pub const FRAME_WINDOW_LEN: usize = 120;

/// Default RTT threshold (ms) above which a network alert is raised.
pub const HIGH_RTT_THRESHOLD_MS: u32 = 120;

/// Single-frame telemetry observation recorded in integer units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameSample {
    pub frame_us: u64,
    pub draw_calls: u32,
    pub hologram_summons: u32,
    pub network_rtt_ms: u32,
}

/// Summary percentiles computed strictly in integer microseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramePercentiles {
    pub sample_count: usize,
    pub min_frame_us: u64,
    pub p50_frame_us: u64,
    pub p95_frame_us: u64,
    pub p99_frame_us: u64,
    pub max_frame_us: u64,
    pub avg_frame_us: u64,
}

/// Rolling ring buffer holding up to 120 recent frame samples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameProfiler {
    window_capacity: usize,
    samples: VecDeque<FrameSample>,
}

impl Default for FrameProfiler {
    fn default() -> Self {
        Self::new(FRAME_WINDOW_LEN)
    }
}

impl FrameProfiler {
    /// Creates a new frame profiler with the requested rolling capacity (at least 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            window_capacity: cap,
            samples: VecDeque::with_capacity(cap),
        }
    }

    /// Pushes one frame sample, evicting the oldest sample when full.
    pub fn push(&mut self, sample: FrameSample) {
        if self.samples.len() == self.window_capacity {
            let _ = self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Returns the most recently pushed frame sample, if any.
    #[must_use]
    pub fn latest(&self) -> Option<FrameSample> {
        self.samples.back().copied()
    }

    /// Returns the number of samples currently retained in the rolling window.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Returns true if no samples have been recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Computes exact nearest-rank integer P50/P95/P99 frame-time percentiles.
    #[must_use]
    pub fn percentiles(&self) -> FramePercentiles {
        if self.samples.is_empty() {
            return FramePercentiles::default();
        }

        let mut sorted: Vec<u64> = self.samples.iter().map(|s| s.frame_us).collect();
        sorted.sort_unstable();

        let len = sorted.len();
        let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
        let avg = (sum / (len as u128)) as u64;

        FramePercentiles {
            sample_count: len,
            min_frame_us: sorted[0],
            p50_frame_us: nearest_rank_percentile(&sorted, 50),
            p95_frame_us: nearest_rank_percentile(&sorted, 95),
            p99_frame_us: nearest_rank_percentile(&sorted, 99),
            max_frame_us: sorted[len - 1],
            avg_frame_us: avg,
        }
    }
}

/// Pure integer nearest-rank percentile on a non-empty ascending slice.
#[must_use]
pub fn nearest_rank_percentile(sorted_ascending: &[u64], percentile: usize) -> u64 {
    debug_assert!(!sorted_ascending.is_empty());
    let len = sorted_ascending.len();
    let clamped = percentile.clamp(1, 100);
    let rank = (len.saturating_mul(clamped)).div_ceil(100);
    let idx = rank.saturating_sub(1).min(len - 1);
    sorted_ascending[idx]
}

/// Immutable snapshot of GPU-arena memory counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuArenaSnapshot {
    pub allocated_bytes: u64,
    pub freed_bytes: u64,
    pub live_bytes: u64,
    pub peak_bytes: u64,
    pub leaked_bytes: u64,
    pub budget_bytes: u64,
    pub usage_pct: u8,
}

/// Tracks GPU-arena allocations, peak high-water marks, and zero-leak assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuArenaTelemetry {
    budget_bytes: u64,
    total_allocated_bytes: u64,
    total_freed_bytes: u64,
    live_bytes: u64,
    peak_bytes: u64,
    last_reported_leak_bytes: u64,
}

impl GpuArenaTelemetry {
    /// Creates a new GPU-arena telemetry tracker for the given byte budget.
    #[must_use]
    pub const fn new(budget_bytes: u64) -> Self {
        Self {
            budget_bytes,
            total_allocated_bytes: 0,
            total_freed_bytes: 0,
            live_bytes: 0,
            peak_bytes: 0,
            last_reported_leak_bytes: 0,
        }
    }

    /// Updates the active byte budget (for example after a tier transition).
    pub fn set_budget_bytes(&mut self, budget_bytes: u64) {
        self.budget_bytes = budget_bytes;
    }

    /// Records a GPU-arena allocation and updates the peak watermark.
    pub fn record_alloc(&mut self, bytes: u64) {
        self.total_allocated_bytes = self.total_allocated_bytes.saturating_add(bytes);
        self.live_bytes = self.live_bytes.saturating_add(bytes);
        if self.live_bytes > self.peak_bytes {
            self.peak_bytes = self.live_bytes;
        }
    }

    /// Records a GPU-arena free. Returns `false` if freeing would underflow live bytes.
    pub fn record_free(&mut self, bytes: u64) -> bool {
        if bytes > self.live_bytes {
            return false;
        }
        self.total_freed_bytes = self.total_freed_bytes.saturating_add(bytes);
        self.live_bytes -= bytes;
        if self.live_bytes == 0 {
            self.last_reported_leak_bytes = 0;
        }
        true
    }

    /// Returns the integer percentage of budget currently live (capped at 255).
    #[must_use]
    pub fn usage_pct(&self) -> u8 {
        if self.budget_bytes == 0 {
            return if self.live_bytes > 0 { 100 } else { 0 };
        }
        let pct = (u128::from(self.live_bytes).saturating_mul(100)) / u128::from(self.budget_bytes);
        pct.min(255) as u8
    }

    /// Verifies that zero GPU-arena bytes remain live at a quiescent boundary.
    ///
    /// On leak, latches `leaked_bytes` so subsequent HUD snapshots emit a leak alert.
    pub fn zero_leak_assert(&mut self) -> Result<(), u64> {
        if self.live_bytes == 0 {
            self.last_reported_leak_bytes = 0;
            Ok(())
        } else {
            self.last_reported_leak_bytes = self.live_bytes;
            Err(self.live_bytes)
        }
    }

    /// Returns the current immutable memory snapshot.
    #[must_use]
    pub fn snapshot(&self) -> GpuArenaSnapshot {
        GpuArenaSnapshot {
            allocated_bytes: self.total_allocated_bytes,
            freed_bytes: self.total_freed_bytes,
            live_bytes: self.live_bytes,
            peak_bytes: self.peak_bytes,
            leaked_bytes: self.last_reported_leak_bytes,
            budget_bytes: self.budget_bytes,
            usage_pct: self.usage_pct(),
        }
    }
}

/// Actionable budget breach alerts surfaced on the live HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetBreachAlert {
    FrameTimeP95Breach { actual_us: u64, budget_us: u64 },
    FrameTimeP99Spike { actual_us: u64, budget_us: u64 },
    DrawCallBudgetBreach { actual: u32, budget: u32 },
    HologramSummonBudgetBreach { actual: u32, budget: u32 },
    GpuArenaWatermarkHigh { usage_pct: u8, threshold_pct: u8 },
    GpuArenaLeakDetected { leaked_bytes: u64 },
    WasmHeapBudgetBreach { used_mb: u32, budget_mb: u32 },
    HighNetworkRtt { rtt_ms: u32, threshold_ms: u32 },
    ThermalThrottleActive { state: ThermalState },
}

/// Complete serializable HUD telemetry snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerfHudSnapshot {
    pub platform_target: PlatformTarget,
    pub tier: RenderQualityTier,
    pub priority_rank: u8,
    pub frame_budget_us: u64,
    pub percentiles: FramePercentiles,
    pub draw_calls: u32,
    pub hologram_summons: u32,
    pub arena: GpuArenaSnapshot,
    pub wasm_heap_used_mb: u32,
    pub network_rtt_ms: u32,
    pub thermal_state: ThermalState,
    pub reduced_motion_active: bool,
    pub alerts: Vec<BudgetBreachAlert>,
}

/// Evaluates all budget-breach alerts for a given profile and telemetry state.
#[must_use]
pub fn evaluate_alerts(
    profile: &TierProfile,
    percentiles: FramePercentiles,
    latest: Option<FrameSample>,
    arena: GpuArenaSnapshot,
    wasm_heap_used_mb: u32,
    network_rtt_ms: u32,
    thermal_state: ThermalState,
) -> Vec<BudgetBreachAlert> {
    let mut alerts = Vec::new();

    if percentiles.sample_count > 0 {
        if percentiles.p95_frame_us > profile.frame_budget_us {
            alerts.push(BudgetBreachAlert::FrameTimeP95Breach {
                actual_us: percentiles.p95_frame_us,
                budget_us: profile.frame_budget_us,
            });
        }
        // Alert when P99 spikes beyond 150% of frame budget (integer math).
        let p99_limit = profile.frame_budget_us.saturating_mul(150) / 100;
        if percentiles.p99_frame_us > p99_limit {
            alerts.push(BudgetBreachAlert::FrameTimeP99Spike {
                actual_us: percentiles.p99_frame_us,
                budget_us: p99_limit,
            });
        }
    }

    if let Some(sample) = latest {
        if sample.draw_calls > profile.max_draw_calls {
            alerts.push(BudgetBreachAlert::DrawCallBudgetBreach {
                actual: sample.draw_calls,
                budget: profile.max_draw_calls,
            });
        }
        if sample.hologram_summons > profile.max_hologram_summons {
            alerts.push(BudgetBreachAlert::HologramSummonBudgetBreach {
                actual: sample.hologram_summons,
                budget: profile.max_hologram_summons,
            });
        }
    }

    if arena.usage_pct >= ARENA_WATERMARK_HIGH_PCT {
        alerts.push(BudgetBreachAlert::GpuArenaWatermarkHigh {
            usage_pct: arena.usage_pct,
            threshold_pct: ARENA_WATERMARK_HIGH_PCT,
        });
    }

    if arena.leaked_bytes > 0 {
        alerts.push(BudgetBreachAlert::GpuArenaLeakDetected {
            leaked_bytes: arena.leaked_bytes,
        });
    }

    if let Some(budget_mb) = profile.wasm_heap_budget_mb
        && wasm_heap_used_mb > budget_mb
    {
        alerts.push(BudgetBreachAlert::WasmHeapBudgetBreach {
            used_mb: wasm_heap_used_mb,
            budget_mb,
        });
    }

    if network_rtt_ms > HIGH_RTT_THRESHOLD_MS {
        alerts.push(BudgetBreachAlert::HighNetworkRtt {
            rtt_ms: network_rtt_ms,
            threshold_ms: HIGH_RTT_THRESHOLD_MS,
        });
    }

    if thermal_state >= ThermalState::Serious {
        alerts.push(BudgetBreachAlert::ThermalThrottleActive {
            state: thermal_state,
        });
    }

    alerts
}
