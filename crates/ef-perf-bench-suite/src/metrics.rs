//! Deterministic performance metric types, explicit hardware class labeling,
//! and nearest-rank percentile computation.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version tag embedded in every serialized [`PerfReportV1`] document.
pub const SCHEMA_VERSION: &str = "1.0";

/// Explicit execution environment label attached to every benchmark report.
///
/// Measurements from different [`HardwareClass`] values must never be mixed,
/// averaged, or compared against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HardwareClass {
    /// Pure CPU deterministic simulation, soak, and parser workloads (no GPU context).
    HeadlessCi,
    /// Emulated or software WebGPU adapter (functional parity only, never FPS sign-off).
    SoftwareWebGpu,
    /// Named mobile SoC with driver version, thermal state, and render scale.
    MobileSoc,
    /// Discrete GPU with hardware RT cores, driver version, API, and upscaler state.
    DesktopRtGpu,
}

impl HardwareClass {
    /// Canonical kebab-case string representation matching JSON serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HeadlessCi => "headless-ci",
            Self::SoftwareWebGpu => "software-webgpu",
            Self::MobileSoc => "mobile-soc",
            Self::DesktopRtGpu => "desktop-rt-gpu",
        }
    }

    /// Returns `true` only for real hardware GPU classes eligible for FPS sign-off.
    #[must_use]
    pub const fn is_valid_for_gpu_fps(self) -> bool {
        matches!(self, Self::MobileSoc | Self::DesktopRtGpu)
    }
}

impl fmt::Display for HardwareClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for HardwareClass {
    type Err = MetricsError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim() {
            "headless-ci" => Ok(Self::HeadlessCi),
            "software-webgpu" => Ok(Self::SoftwareWebGpu),
            "mobile-soc" => Ok(Self::MobileSoc),
            "desktop-rt-gpu" => Ok(Self::DesktopRtGpu),
            other => Err(MetricsError::UnknownHardwareClass {
                value: other.to_owned(),
            }),
        }
    }
}

/// Typed errors emitted when validating or computing performance metrics.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum MetricsError {
    /// Unrecognized hardware class slug.
    #[error(
        "unknown hardware class '{value}' (expected: headless-ci, software-webgpu, mobile-soc, desktop-rt-gpu)"
    )]
    UnknownHardwareClass { value: String },
    /// Sample slice was empty.
    #[error("metric '{name}' received zero measured samples")]
    EmptySamples { name: String },
    /// Sample slice contained a non-finite or negative elapsed time.
    #[error("metric '{name}' received invalid elapsed sample {value} ms")]
    InvalidSample { name: String, value: f64 },
}

/// Summary statistics and determinism digest for a single named benchmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchMetric {
    /// Stable snake_case benchmark identifier.
    pub name: String,
    /// Number of measured iterations (excluding warmup).
    pub iterations: u32,
    /// 50th percentile (median) elapsed latency in milliseconds.
    pub p50_ms: f64,
    /// 95th percentile elapsed latency in milliseconds.
    pub p95_ms: f64,
    /// 99th percentile elapsed latency in milliseconds.
    pub p99_ms: f64,
    /// Maximum observed elapsed latency in milliseconds.
    pub max_ms: f64,
    /// Mean throughput in operations per second (`1000.0 / mean_ms`).
    pub ops_per_sec: f64,
    /// Deterministic FNV-1a 64-bit digest of the workload outputs.
    pub deterministic_digest: u64,
}

impl BenchMetric {
    /// Returns `true` when iterations >= 1, all floats are finite and non-negative,
    /// and percentiles satisfy `0.0 <= p50 <= p95 <= p99 <= max`.
    #[must_use]
    pub fn has_valid_stats(&self) -> bool {
        self.iterations >= 1
            && self.p50_ms.is_finite()
            && self.p95_ms.is_finite()
            && self.p99_ms.is_finite()
            && self.max_ms.is_finite()
            && self.ops_per_sec.is_finite()
            && self.p50_ms >= 0.0
            && self.p50_ms <= self.p95_ms
            && self.p95_ms <= self.p99_ms
            && self.p99_ms <= self.max_ms
            && self.ops_per_sec >= 0.0
    }
}

/// Timestamp-free, versioned benchmark report suitable for fail-closed ratcheting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerfReportV1 {
    /// Report schema version (always [`SCHEMA_VERSION`]).
    pub schema_version: String,
    /// Explicit execution class preventing cross-tier comparison.
    pub hardware_class: HardwareClass,
    /// Human-readable ASCII device/environment label.
    pub device_label: String,
    /// Ordered list of measured benchmark metrics.
    pub metrics: Vec<BenchMetric>,
}

impl PerfReportV1 {
    /// Constructs a new report tagged with [`SCHEMA_VERSION`].
    #[must_use]
    pub fn new(
        hardware_class: HardwareClass,
        device_label: impl Into<String>,
        metrics: Vec<BenchMetric>,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            hardware_class,
            device_label: device_label.into(),
            metrics,
        }
    }

    /// Looks up a metric by its exact name.
    #[must_use]
    pub fn metric(&self, name: &str) -> Option<&BenchMetric> {
        self.metrics.iter().find(|m| m.name == name)
    }
}

/// Computes nearest-rank `p50`, `p95`, `p99`, `max`, and `ops_per_sec` from raw samples.
pub fn compute_metric_from_samples(
    name: impl Into<String>,
    samples_ms: &[f64],
    deterministic_digest: u64,
) -> Result<BenchMetric, MetricsError> {
    let name = name.into();
    if samples_ms.is_empty() {
        return Err(MetricsError::EmptySamples { name });
    }

    let mut sorted = Vec::with_capacity(samples_ms.len());
    let mut sum = 0.0_f64;
    for &sample in samples_ms {
        if !sample.is_finite() || sample < 0.0 {
            return Err(MetricsError::InvalidSample {
                name,
                value: sample,
            });
        }
        sorted.push(sample);
        sum += sample;
    }

    sorted.sort_by(f64::total_cmp);

    let p50_ms = nearest_rank(&sorted, 50);
    let p95_ms = nearest_rank(&sorted, 95);
    let p99_ms = nearest_rank(&sorted, 99);
    let max_ms = sorted[sorted.len() - 1];
    let mean_ms = sum / (sorted.len() as f64);
    let ops_per_sec = if mean_ms.is_finite() && mean_ms > 0.0 {
        let raw = 1_000.0 / mean_ms;
        if raw.is_finite() { raw } else { 0.0 }
    } else {
        0.0
    };
    let iterations = u32::try_from(sorted.len()).unwrap_or(u32::MAX);

    Ok(BenchMetric {
        name,
        iterations,
        p50_ms,
        p95_ms,
        p99_ms,
        max_ms,
        ops_per_sec,
        deterministic_digest,
    })
}

fn nearest_rank(sorted: &[f64], percentile: usize) -> f64 {
    debug_assert!(!sorted.is_empty());
    let n = sorted.len();
    let rank_u128 = ((n as u128).saturating_mul(percentile as u128))
        .div_ceil(100)
        .clamp(1, n as u128);
    let rank = usize::try_from(rank_u128).unwrap_or(n);
    sorted[rank - 1]
}

/// Deterministic FNV-1a 64-bit digest builder used to pin benchmark outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestBuilder {
    state: u64,
}

impl DigestBuilder {
    const OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01B3;

    /// Creates a new digest builder initialized to the FNV-1a offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: Self::OFFSET_BASIS,
        }
    }

    /// Mixes raw bytes into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(Self::PRIME);
        }
    }

    /// Mixes a `u64` value in little-endian byte order.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Mixes a `usize` value widened to `u64`.
    pub fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    /// Mixes a `u32` value in little-endian byte order.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Mixes a boolean as a single byte.
    pub fn write_bool(&mut self, value: bool) {
        self.write_bytes(&[u8::from(value)]);
    }

    /// Mixes a quantized finite `f64` (micro-unit rounding) for cross-platform determinism.
    pub fn write_quantized_f64(&mut self, value: f64) {
        let clamped = if value.is_finite() { value } else { 0.0 };
        let micro = (clamped * 1_000_000.0).round() as i64;
        self.write_bytes(&micro.to_le_bytes());
    }

    /// Returns the finalized 64-bit digest.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

impl Default for DigestBuilder {
    fn default() -> Self {
        Self::new()
    }
}
