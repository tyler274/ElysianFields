#![forbid(unsafe_code)]
//! Live 120-frame zero-allocation integer-microsecond telemetry and GPU-arena profiler HUD.
//!
//! [`FrameProfiler`] stores samples in a fixed-size inline ring buffer alongside an
//! incrementally sorted `u64` array so hot-path `push` and `percentiles` execute with
//! zero heap allocations and stay L1-cache resident (~3.9 KiB total footprint).

use std::fmt;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::negotiator::{
    ARENA_WATERMARK_HIGH_PCT, PlatformTarget, RenderQualityTier, ThermalState, TierProfile,
};

/// Rolling frame-time histogram window length (fixed inline capacity).
pub const FRAME_WINDOW_LEN: usize = 120;

/// Default RTT threshold (ms) above which a network alert is raised.
pub const HIGH_RTT_THRESHOLD_MS: u32 = 120;

/// Single-frame telemetry observation recorded in integer units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameSample {
    pub frame_us: u64,
    pub draw_calls: u32,
    pub hologram_summons: u32,
    pub network_rtt_ms: u32,
}

impl FrameSample {
    /// Zeroed frame sample constant for inline fixed-size buffer initialization.
    pub const ZERO: Self = Self {
        frame_us: 0,
        draw_calls: 0,
        hologram_summons: 0,
        network_rtt_ms: 0,
    };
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

/// Fixed-size zero-allocation rolling ring buffer holding up to [`FRAME_WINDOW_LEN`] samples.
///
/// Maintains an incrementally sorted `u64` mirror of active `frame_us` values and an exact
/// `u128` running sum so [`Self::push`] never allocates on the heap and [`Self::percentiles`]
/// runs in `O(1)` time with zero allocations.
#[derive(Clone)]
pub struct FrameProfiler {
    window_capacity: usize,
    head: usize,
    len: usize,
    sum_us: u128,
    samples: [FrameSample; FRAME_WINDOW_LEN],
    sorted_us: [u64; FRAME_WINDOW_LEN],
}

impl Default for FrameProfiler {
    fn default() -> Self {
        Self::new(FRAME_WINDOW_LEN)
    }
}

impl fmt::Debug for FrameProfiler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameProfiler")
            .field("window_capacity", &self.window_capacity)
            .field("len", &self.len)
            .field("percentiles", &self.percentiles())
            .finish()
    }
}

impl PartialEq for FrameProfiler {
    fn eq(&self, other: &Self) -> bool {
        if self.window_capacity != other.window_capacity || self.len != other.len {
            return false;
        }
        (0..self.len).all(|idx| self.sample_at(idx) == other.sample_at(idx))
    }
}

impl Eq for FrameProfiler {}

struct SamplesSlice<'a>(&'a FrameProfiler);

impl Serialize for SamplesSlice<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut seq = serializer.serialize_seq(Some(self.0.len))?;
        for idx in 0..self.0.len {
            seq.serialize_element(&self.0.sample_at(idx))?;
        }
        seq.end()
    }
}

impl Serialize for FrameProfiler {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("FrameProfiler", 2)?;
        state.serialize_field("window_capacity", &self.window_capacity)?;
        state.serialize_field("samples", &SamplesSlice(self))?;
        state.end()
    }
}

struct FrameSamplesBuf {
    items: [FrameSample; FRAME_WINDOW_LEN],
    count: usize,
}

impl<'de> Deserialize<'de> for FrameSamplesBuf {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FrameSamplesVisitor;

        impl<'de> Visitor<'de> for FrameSamplesVisitor {
            type Value = FrameSamplesBuf;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a sequence of FrameSample entries")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut buf = FrameSamplesBuf {
                    items: [FrameSample::ZERO; FRAME_WINDOW_LEN],
                    count: 0,
                };
                while let Some(sample) = seq.next_element::<FrameSample>()? {
                    if buf.count < FRAME_WINDOW_LEN {
                        buf.items[buf.count] = sample;
                        buf.count += 1;
                    } else {
                        buf.items.copy_within(1..FRAME_WINDOW_LEN, 0);
                        buf.items[FRAME_WINDOW_LEN - 1] = sample;
                    }
                }
                Ok(buf)
            }
        }

        deserializer.deserialize_seq(FrameSamplesVisitor)
    }
}

impl<'de> Deserialize<'de> for FrameProfiler {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        enum Field {
            WindowCapacity,
            Samples,
        }

        impl<'de> Deserialize<'de> for Field {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct FieldVisitor;

                impl Visitor<'_> for FieldVisitor {
                    type Value = Field;

                    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                        formatter.write_str("`window_capacity` or `samples`")
                    }

                    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
                    where
                        E: de::Error,
                    {
                        match value {
                            "window_capacity" => Ok(Field::WindowCapacity),
                            "samples" => Ok(Field::Samples),
                            _ => Err(de::Error::unknown_field(
                                value,
                                &["window_capacity", "samples"],
                            )),
                        }
                    }
                }

                deserializer.deserialize_identifier(FieldVisitor)
            }
        }

        struct FrameProfilerVisitor;

        impl<'de> Visitor<'de> for FrameProfilerVisitor {
            type Value = FrameProfiler;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("struct FrameProfiler")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut window_capacity: Option<usize> = None;
                let mut samples_buf: Option<FrameSamplesBuf> = None;

                while let Some(key) = map.next_key::<Field>()? {
                    match key {
                        Field::WindowCapacity => {
                            if window_capacity.is_some() {
                                return Err(de::Error::duplicate_field("window_capacity"));
                            }
                            window_capacity = Some(map.next_value()?);
                        }
                        Field::Samples => {
                            if samples_buf.is_some() {
                                return Err(de::Error::duplicate_field("samples"));
                            }
                            samples_buf = Some(map.next_value()?);
                        }
                    }
                }

                let cap = window_capacity.unwrap_or(FRAME_WINDOW_LEN);
                let mut profiler = FrameProfiler::new(cap);
                if let Some(buf) = samples_buf {
                    for idx in 0..buf.count {
                        profiler.push(buf.items[idx]);
                    }
                }
                Ok(profiler)
            }
        }

        deserializer.deserialize_struct(
            "FrameProfiler",
            &["window_capacity", "samples"],
            FrameProfilerVisitor,
        )
    }
}

impl FrameProfiler {
    /// Creates a new zero-allocation frame profiler with capacity clamped to
    /// `1..=FRAME_WINDOW_LEN`.
    #[must_use]
    pub const fn new(capacity: usize) -> Self {
        let cap = if capacity == 0 {
            1
        } else if capacity > FRAME_WINDOW_LEN {
            FRAME_WINDOW_LEN
        } else {
            capacity
        };
        Self {
            window_capacity: cap,
            head: 0,
            len: 0,
            sum_us: 0,
            samples: [FrameSample::ZERO; FRAME_WINDOW_LEN],
            sorted_us: [0; FRAME_WINDOW_LEN],
        }
    }

    /// Returns the configured rolling ring capacity (`1..=FRAME_WINDOW_LEN`).
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.window_capacity
    }

    /// Clears all recorded samples and resets running aggregates without allocating.
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.sum_us = 0;
    }

    /// Pushes one frame sample, evicting the oldest sample when full, with zero heap allocation.
    pub fn push(&mut self, sample: FrameSample) {
        let new_us = sample.frame_us;
        if self.len == self.window_capacity {
            let old_us = self.samples[self.head].frame_us;
            self.samples[self.head] = sample;
            self.head = (self.head + 1) % self.window_capacity;

            if old_us != new_us {
                self.sum_us = self.sum_us - u128::from(old_us) + u128::from(new_us);
                let active_len = self.len;
                let old_idx = self.sorted_us[..active_len]
                    .binary_search(&old_us)
                    .unwrap_or(0);
                if new_us > old_us {
                    let tail_offset =
                        self.sorted_us[old_idx + 1..active_len].partition_point(|&v| v < new_us);
                    let insert_idx = old_idx + tail_offset;
                    if tail_offset > 0 {
                        self.sorted_us
                            .copy_within(old_idx + 1..=insert_idx, old_idx);
                    }
                    self.sorted_us[insert_idx] = new_us;
                } else {
                    let insert_idx = self.sorted_us[..old_idx].partition_point(|&v| v < new_us);
                    if insert_idx < old_idx {
                        self.sorted_us
                            .copy_within(insert_idx..old_idx, insert_idx + 1);
                    }
                    self.sorted_us[insert_idx] = new_us;
                }
            }
        } else {
            let write_idx = (self.head + self.len) % self.window_capacity;
            self.samples[write_idx] = sample;
            let insert_idx = self.sorted_us[..self.len].partition_point(|&v| v < new_us);
            if insert_idx < self.len {
                self.sorted_us
                    .copy_within(insert_idx..self.len, insert_idx + 1);
            }
            self.sorted_us[insert_idx] = new_us;
            self.len += 1;
            self.sum_us += u128::from(new_us);
        }
        debug_assert!(self.sorted_us[..self.len].windows(2).all(|w| w[0] <= w[1]));
    }

    /// Returns the logical sample at `offset` (`0` = oldest, `len - 1` = newest).
    #[inline]
    fn sample_at(&self, offset: usize) -> FrameSample {
        let idx = (self.head + offset) % self.window_capacity;
        self.samples[idx]
    }

    /// Returns the most recently pushed frame sample, if any.
    #[must_use]
    pub fn latest(&self) -> Option<FrameSample> {
        if self.len == 0 {
            None
        } else {
            Some(self.sample_at(self.len - 1))
        }
    }

    /// Returns the number of samples currently retained in the rolling window.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns true if no samples have been recorded yet.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the active sorted frame durations slice (ascending integer microseconds).
    #[must_use]
    pub fn as_sorted_us_slice(&self) -> &[u64] {
        &self.sorted_us[..self.len]
    }

    /// Computes exact nearest-rank integer P50/P95/P99 frame-time percentiles in `O(1)` time
    /// with zero heap allocation.
    #[must_use]
    pub fn percentiles(&self) -> FramePercentiles {
        if self.len == 0 {
            return FramePercentiles::default();
        }

        let sorted = &self.sorted_us[..self.len];
        let len = self.len;
        let avg = (self.sum_us / (len as u128)) as u64;

        FramePercentiles {
            sample_count: len,
            min_frame_us: sorted[0],
            p50_frame_us: nearest_rank_percentile(sorted, 50),
            p95_frame_us: nearest_rank_percentile(sorted, 95),
            p99_frame_us: nearest_rank_percentile(sorted, 99),
            max_frame_us: sorted[len - 1],
            avg_frame_us: avg,
        }
    }
}

/// Pure integer nearest-rank percentile on an ascending slice.
/// Returns `0` when `sorted_ascending` is empty.
#[must_use]
pub fn nearest_rank_percentile(sorted_ascending: &[u64], percentile: usize) -> u64 {
    if sorted_ascending.is_empty() {
        return 0;
    }
    let len = sorted_ascending.len();
    let clamped = percentile.clamp(1, 100);
    let rank = (len.saturating_mul(clamped)).div_ceil(100);
    let idx = rank.saturating_sub(1).min(len - 1);
    sorted_ascending[idx]
}

/// Compact zero-allocation bitmask of live frame-budget and platform alarm flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FrameBudgetAlarmFlags(u16);

impl FrameBudgetAlarmFlags {
    pub const NONE: Self = Self(0);
    pub const FRAME_P95_BREACH: Self = Self(1 << 0);
    pub const FRAME_P99_SPIKE: Self = Self(1 << 1);
    pub const DESKTOP_RTX_BUDGET_BREACH: Self = Self(1 << 2);
    pub const BROWSER_WEBGPU_BUDGET_BREACH: Self = Self(1 << 3);
    pub const BROWSER_WEBGL2_BUDGET_BREACH: Self = Self(1 << 4);
    pub const MOBILE_BUDGET_BREACH: Self = Self(1 << 5);
    pub const DRAW_CALL_BREACH: Self = Self(1 << 6);
    pub const HOLOGRAM_SUMMON_BREACH: Self = Self(1 << 7);
    pub const GPU_ARENA_WATERMARK_HIGH: Self = Self(1 << 8);
    pub const GPU_ARENA_LEAK_DETECTED: Self = Self(1 << 9);
    pub const WASM_HEAP_BREACH: Self = Self(1 << 10);
    pub const HIGH_NETWORK_RTT: Self = Self(1 << 11);
    pub const THERMAL_THROTTLE_ACTIVE: Self = Self(1 << 12);

    const PLATFORM_BUDGET_MASK: u16 = Self::DESKTOP_RTX_BUDGET_BREACH.0
        | Self::BROWSER_WEBGPU_BUDGET_BREACH.0
        | Self::BROWSER_WEBGL2_BUDGET_BREACH.0
        | Self::MOBILE_BUDGET_BREACH.0;

    /// Returns the raw packed bit representation.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Constructs flags from raw bits, clearing any unused reserved bits.
    #[must_use]
    pub const fn from_bits_truncate(bits: u16) -> Self {
        Self(bits & ((1 << 13) - 1))
    }

    /// Returns true if no alarms are currently active.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns true if all bits in `other` are set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Sets all bits from `other` into `self`.
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Returns true if any Desktop, Browser WebGPU/WebGL2, or Mobile frame-budget alarm is set.
    #[must_use]
    pub const fn any_platform_budget_breach(self) -> bool {
        (self.0 & Self::PLATFORM_BUDGET_MASK) != 0
    }
}

/// Zero-allocation pure integer evaluator for [`FrameBudgetAlarmFlags`].
#[must_use]
pub fn evaluate_alarm_flags(
    profile: &TierProfile,
    percentiles: FramePercentiles,
    latest: Option<FrameSample>,
    arena: GpuArenaSnapshot,
    wasm_heap_used_mb: u32,
    network_rtt_ms: u32,
    thermal_state: ThermalState,
) -> FrameBudgetAlarmFlags {
    let mut flags = FrameBudgetAlarmFlags::NONE;

    if percentiles.sample_count > 0 {
        if percentiles.p95_frame_us > profile.frame_budget_us {
            flags.insert(FrameBudgetAlarmFlags::FRAME_P95_BREACH);
            match profile.tier {
                RenderQualityTier::DesktopUltraRaytraced | RenderQualityTier::DesktopHighSolari => {
                    flags.insert(FrameBudgetAlarmFlags::DESKTOP_RTX_BUDGET_BREACH);
                }
                RenderQualityTier::BrowserWebGpu => {
                    flags.insert(FrameBudgetAlarmFlags::BROWSER_WEBGPU_BUDGET_BREACH);
                }
                RenderQualityTier::BrowserWebGl2Fallback => {
                    flags.insert(FrameBudgetAlarmFlags::BROWSER_WEBGL2_BUDGET_BREACH);
                }
                RenderQualityTier::MobileVulkanMetal | RenderQualityTier::MobileThermalSaver => {
                    flags.insert(FrameBudgetAlarmFlags::MOBILE_BUDGET_BREACH);
                }
            }
        }
        let p99_limit = profile.frame_budget_us.saturating_mul(150) / 100;
        if percentiles.p99_frame_us > p99_limit {
            flags.insert(FrameBudgetAlarmFlags::FRAME_P99_SPIKE);
        }
    }

    if let Some(sample) = latest {
        if sample.draw_calls > profile.max_draw_calls {
            flags.insert(FrameBudgetAlarmFlags::DRAW_CALL_BREACH);
        }
        if sample.hologram_summons > profile.max_hologram_summons {
            flags.insert(FrameBudgetAlarmFlags::HOLOGRAM_SUMMON_BREACH);
        }
    }

    if arena.usage_pct >= ARENA_WATERMARK_HIGH_PCT {
        flags.insert(FrameBudgetAlarmFlags::GPU_ARENA_WATERMARK_HIGH);
    }

    if arena.leaked_bytes > 0 {
        flags.insert(FrameBudgetAlarmFlags::GPU_ARENA_LEAK_DETECTED);
    }

    if let Some(budget_mb) = profile.wasm_heap_budget_mb
        && wasm_heap_used_mb > budget_mb
    {
        flags.insert(FrameBudgetAlarmFlags::WASM_HEAP_BREACH);
    }

    if network_rtt_ms > HIGH_RTT_THRESHOLD_MS {
        flags.insert(FrameBudgetAlarmFlags::HIGH_NETWORK_RTT);
    }

    if thermal_state >= ThermalState::Serious {
        flags.insert(FrameBudgetAlarmFlags::THERMAL_THROTTLE_ACTIVE);
    }

    flags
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
    #[serde(default)]
    pub alarm_flags: FrameBudgetAlarmFlags,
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
