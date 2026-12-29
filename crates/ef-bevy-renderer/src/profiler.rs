//! Explicit hardware execution labeling and deterministic `p50`/`p95`/`p99`
//! pass timestamp profiler failing closed on missing labels or budget misses.

use std::collections::BTreeMap;

use bevy::prelude::Resource;
use ef_render_pathtrace::FrameTimingSample;
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::RendererError;
use crate::graph::EfRenderNodeKind;

/// Default warmup frames discarded before recording profiler percentiles.
pub const SHOWCASE_WARMUP_FRAMES: usize = 30;

/// Default measured frame window for showcase timestamp profiling.
pub const SHOWCASE_MEASURED_FRAMES: usize = 300;

/// Explicit classification of the host execution environment captured alongside timings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HardwareExecutionLabel {
    /// Headless CI runner executing pure CPU/ECS scheduling without a GPU adapter.
    HeadlessCi,
    /// Software or browser WebGPU adapter lacking vendor RT/tensor extensions.
    SoftwareWebGpu,
    /// Mobile or handheld integrated SoC with hybrid RT capabilities.
    MobileSoc,
    /// Discrete desktop GPU with hardware ray tracing and tensor acceleration.
    DesktopRtGpu,
}

impl HardwareExecutionLabel {
    /// Ordered list of every supported execution label.
    pub const ALL: [Self; 4] = [
        Self::HeadlessCi,
        Self::SoftwareWebGpu,
        Self::MobileSoc,
        Self::DesktopRtGpu,
    ];

    /// Stable lowercase identifier for reports and JSON logs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HeadlessCi => "headless_ci",
            Self::SoftwareWebGpu => "software_webgpu",
            Self::MobileSoc => "mobile_soc",
            Self::DesktopRtGpu => "desktop_rt_gpu",
        }
    }

    /// Whether this execution label represents a physical GPU adapter.
    #[must_use]
    pub const fn is_hardware_gpu(self) -> bool {
        matches!(self, Self::MobileSoc | Self::DesktopRtGpu)
    }

    /// Whether hardware ray tracing is expected on this label.
    #[must_use]
    pub const fn supports_hw_rt(self) -> bool {
        matches!(self, Self::MobileSoc | Self::DesktopRtGpu)
    }

    /// Whether dedicated ML super-resolution / ray reconstruction is expected.
    #[must_use]
    pub const fn supports_neural_upscaler(self) -> bool {
        matches!(self, Self::MobileSoc | Self::DesktopRtGpu)
    }
}

/// Aggregated percentile timing result for one `EfRenderGraph` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassTimingSample {
    /// Profiled render-graph node.
    pub node: EfRenderNodeKind,
    /// Number of measured (post-warmup) samples aggregated.
    pub sample_count: usize,
    /// Median frame pass time in milliseconds.
    pub p50_ms: f32,
    /// 95th percentile pass time in milliseconds.
    pub p95_ms: f32,
    /// 99th percentile pass time in milliseconds.
    pub p99_ms: f32,
    /// Hard per-pass budget threshold in milliseconds.
    pub budget_ms: f32,
    /// Whether `p95_ms <= budget_ms` and `p99_ms <= budget_ms`.
    pub passed: bool,
}

/// Consolidated profiler verdict across all measured frames and render-graph nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilerSummary {
    /// Mandatory explicit hardware execution label.
    pub hardware_label: HardwareExecutionLabel,
    /// Warmup frames discarded prior to measurement.
    pub warmup_frames: usize,
    /// Total post-warmup frames measured.
    pub measured_frames: usize,
    /// Median end-to-end frame time in milliseconds.
    pub total_p50_ms: f32,
    /// 95th percentile end-to-end frame time in milliseconds.
    pub total_p95_ms: f32,
    /// 99th percentile end-to-end frame time in milliseconds.
    pub total_p99_ms: f32,
    /// Hard platform frame budget in milliseconds.
    pub frame_budget_ms: f32,
    /// Per-node percentile breakdown in canonical node order.
    pub passes: Vec<PassTimingSample>,
    /// Whether every pass and the end-to-end frame stayed within budget.
    pub all_passes_passed: bool,
}

/// Pre-allocated timestamp profiler capturing `p50`/`p95`/`p99` latencies across
/// warmed-up frames and failing closed on missing hardware labels or budget misses.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuTimestampProfiler {
    hardware_label: Option<HardwareExecutionLabel>,
    target: PlatformRenderTarget,
    warmup_frames: usize,
    frames_recorded: usize,
    measured_frames: usize,
    pass_budgets_ms: BTreeMap<EfRenderNodeKind, f32>,
    pass_samples_ms: BTreeMap<EfRenderNodeKind, Vec<f32>>,
    frame_totals_ms: Vec<f32>,
}

impl GpuTimestampProfiler {
    /// Construct a pre-allocated profiler for `target` and optional explicit `hardware_label`.
    #[must_use]
    pub fn new(
        target: PlatformRenderTarget,
        hardware_label: Option<HardwareExecutionLabel>,
        warmup_frames: usize,
        expected_measured_frames: usize,
    ) -> Self {
        let mut pass_budgets_ms = BTreeMap::new();
        let mut pass_samples_ms = BTreeMap::new();
        for node in EfRenderNodeKind::ALL {
            pass_budgets_ms.insert(node, node.budget_ms(target));
            pass_samples_ms.insert(node, Vec::with_capacity(expected_measured_frames));
        }

        Self {
            hardware_label,
            target,
            warmup_frames,
            frames_recorded: 0,
            measured_frames: 0,
            pass_budgets_ms,
            pass_samples_ms,
            frame_totals_ms: Vec::with_capacity(expected_measured_frames),
        }
    }

    /// Assign or update the explicit hardware execution label.
    pub fn set_hardware_label(&mut self, label: HardwareExecutionLabel) {
        self.hardware_label = Some(label);
    }

    /// Return the configured hardware label, if present.
    #[must_use]
    pub const fn hardware_label(&self) -> Option<HardwareExecutionLabel> {
        self.hardware_label
    }

    /// Override the hard millisecond budget enforced for `node`.
    pub fn set_pass_budget(&mut self, node: EfRenderNodeKind, budget_ms: f32) {
        self.pass_budgets_ms.insert(node, budget_ms);
    }

    /// Total frames submitted (including warmup frames).
    #[must_use]
    pub const fn frames_recorded(&self) -> usize {
        self.frames_recorded
    }

    /// Total post-warmup frames retained in percentile buffers.
    #[must_use]
    pub const fn measured_frames(&self) -> usize {
        self.measured_frames
    }

    /// Record one frame's per-node pass timings in milliseconds.
    ///
    /// Rejects negative or non-finite values immediately. Warmup frames are counted
    /// and validated but excluded from percentile statistics.
    pub fn record_frame(
        &mut self,
        pass_timings: &[(EfRenderNodeKind, f32)],
    ) -> Result<(), RendererError> {
        let mut total_ms = 0.0_f32;
        for &(node, value_ms) in pass_timings {
            if !value_ms.is_finite() || value_ms < 0.0 {
                return Err(RendererError::InvalidTimingSample { node, value_ms });
            }
            total_ms += value_ms;
            if !total_ms.is_finite() {
                return Err(RendererError::InvalidTimingSample {
                    node,
                    value_ms: total_ms,
                });
            }
        }

        let in_warmup = self.frames_recorded < self.warmup_frames;
        self.frames_recorded = self.frames_recorded.saturating_add(1);
        if in_warmup {
            return Ok(());
        }

        for &(node, value_ms) in pass_timings {
            if let Some(samples) = self.pass_samples_ms.get_mut(&node) {
                samples.push(value_ms);
            }
        }
        self.frame_totals_ms.push(total_ms);
        self.measured_frames = self.measured_frames.saturating_add(1);
        Ok(())
    }

    /// Compute `p50`/`p95`/`p99` summaries and fail closed if the hardware label is
    /// missing, no post-warmup samples were collected, or any pass/frame missed budget.
    pub fn finalize(&self) -> Result<ProfilerSummary, RendererError> {
        let hardware_label = self
            .hardware_label
            .ok_or(RendererError::MissingHardwareLabel)?;
        if self.measured_frames == 0 || self.frame_totals_ms.is_empty() {
            return Err(RendererError::InsufficientProfilerSamples);
        }

        let mut passes = Vec::with_capacity(EfRenderNodeKind::ALL.len());
        let mut first_violation: Option<RendererError> = None;

        for node in EfRenderNodeKind::ALL {
            let Some(raw) = self.pass_samples_ms.get(&node) else {
                continue;
            };
            if raw.is_empty() {
                continue;
            }
            let mut sorted = raw.clone();
            sorted.sort_by(f32::total_cmp);

            let p50_ms = percentile_sorted(&sorted, 0.50);
            let p95_ms = percentile_sorted(&sorted, 0.95);
            let p99_ms = percentile_sorted(&sorted, 0.99);
            let budget_ms = self
                .pass_budgets_ms
                .get(&node)
                .copied()
                .unwrap_or_else(|| node.budget_ms(self.target));
            let passed = p95_ms <= budget_ms && p99_ms <= budget_ms;

            if !passed && first_violation.is_none() {
                first_violation = Some(RendererError::PassBudgetExceeded {
                    node,
                    p95_ms,
                    p99_ms,
                    budget_ms,
                });
            }

            passes.push(PassTimingSample {
                node,
                sample_count: sorted.len(),
                p50_ms,
                p95_ms,
                p99_ms,
                budget_ms,
                passed,
            });
        }

        let mut sorted_totals = self.frame_totals_ms.clone();
        sorted_totals.sort_by(f32::total_cmp);
        let total_p50_ms = percentile_sorted(&sorted_totals, 0.50);
        let total_p95_ms = percentile_sorted(&sorted_totals, 0.95);
        let total_p99_ms = percentile_sorted(&sorted_totals, 0.99);
        let frame_budget_ms = self.target.frame_budget_ms();

        if let Some(err) = first_violation {
            return Err(err);
        }
        if total_p95_ms > frame_budget_ms || total_p99_ms > frame_budget_ms {
            return Err(RendererError::FrameBudgetExceeded {
                p95_ms: total_p95_ms,
                p99_ms: total_p99_ms,
                budget_ms: frame_budget_ms,
            });
        }

        Ok(ProfilerSummary {
            hardware_label,
            warmup_frames: self.warmup_frames,
            measured_frames: self.measured_frames,
            total_p50_ms,
            total_p95_ms,
            total_p99_ms,
            frame_budget_ms,
            passes,
            all_passes_passed: true,
        })
    }
}

/// Deterministic nearest-rank percentile on a non-empty, sorted slice of finite floats.
#[must_use]
pub fn percentile_sorted(sorted: &[f32], quantile: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let clamped = if quantile.is_finite() {
        quantile.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let rank = ((sorted.len() as f32) * clamped).ceil().max(1.0) as usize;
    sorted[(rank - 1).min(sorted.len() - 1)]
}

/// Convert a [`ProfilerSummary`] into an `ef-render-pathtrace` [`FrameTimingSample`]
/// using median pass costs.
#[must_use]
pub fn to_pathtrace_timing_sample(summary: &ProfilerSummary) -> FrameTimingSample {
    let find_p50 = |node: EfRenderNodeKind| -> f32 {
        summary
            .passes
            .iter()
            .find(|p| p.node == node)
            .map_or(0.0, |p| p.p50_ms)
    };
    let bvh_build_ms = find_p50(EfRenderNodeKind::EfBvhRefitNode);
    let pathtrace_ms = find_p50(EfRenderNodeKind::EfGbufferHosieryNode)
        + find_p50(EfRenderNodeKind::EfRestirDiGiNode)
        + find_p50(EfRenderNodeKind::EfNrcCacheNode);
    let upscale_ms = find_p50(EfRenderNodeKind::EfUpscalerCompositeNode);
    let ui_ms = find_p50(EfRenderNodeKind::EfVfxTabletopNode);

    FrameTimingSample {
        total_ms: summary.total_p50_ms,
        bvh_build_ms,
        pathtrace_ms,
        upscale_ms,
        ui_ms,
    }
}
