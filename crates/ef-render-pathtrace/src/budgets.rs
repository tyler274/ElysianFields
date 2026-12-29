//! Frame-time and VRAM arena budget audits across target hardware profiles.

use serde::{Deserialize, Serialize};

/// Target deployment envelope defining strict frame-time and VRAM arena caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetProfile {
    /// Desktop Tier 1-3 target at 60 Hz (`16.6 ms`).
    Desktop60Hz,
    /// Desktop Tier 1-3 target at 120 Hz real-frame budget (`8.3 ms`).
    Desktop120Hz,
    /// Handheld APU / mobile flagship target at 60 Hz (`16.6 ms`).
    Handheld60Hz,
    /// Browser WebGPU target floor at 30 Hz (`33.3 ms`).
    MobileWebGpu30Hz,
}

impl TargetProfile {
    /// Target frame budget in milliseconds.
    pub const fn target_frame_ms(self) -> f32 {
        match self {
            Self::Desktop60Hz | Self::Handheld60Hz => 16.6,
            Self::Desktop120Hz => 8.3,
            Self::MobileWebGpu30Hz => 33.3,
        }
    }

    /// Maximum combined tracked VRAM arena budget in MiB.
    pub const fn max_vram_mb(self) -> u32 {
        match self {
            Self::Desktop60Hz | Self::Desktop120Hz => 1024,
            Self::Handheld60Hz => 384,
            Self::MobileWebGpu30Hz => 192,
        }
    }

    /// Maximum geometry/BVH acceleration-structure arena in MiB.
    pub const fn max_geometry_mb(self) -> u32 {
        match self {
            Self::Desktop60Hz | Self::Desktop120Hz => 256,
            Self::Handheld60Hz => 64,
            Self::MobileWebGpu30Hz => 32,
        }
    }

    /// Maximum online Neural Radiance Cache arena in MiB (`0` when disabled).
    pub const fn max_radiance_cache_mb(self) -> u32 {
        match self {
            Self::Desktop60Hz | Self::Desktop120Hz => 48,
            Self::Handheld60Hz | Self::MobileWebGpu30Hz => 0,
        }
    }

    /// Maximum upscaler / transient guide-buffer arena in MiB.
    pub const fn max_upscaler_mb(self) -> u32 {
        match self {
            Self::Desktop60Hz | Self::Desktop120Hz => 160,
            Self::Handheld60Hz => 48,
            Self::MobileWebGpu30Hz => 32,
        }
    }

    /// Maximum active texture / NTC atlas pool in MiB.
    pub const fn max_textures_mb(self) -> u32 {
        match self {
            Self::Desktop60Hz | Self::Desktop120Hz => 512,
            Self::Handheld60Hz => 192,
            Self::MobileWebGpu30Hz => 64,
        }
    }
}

/// Measured per-frame pass timings in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameTimingSample {
    /// End-to-end measured frame time in milliseconds.
    pub total_ms: f32,
    /// BVH / TLAS / BLAS refit pass time in milliseconds.
    pub bvh_build_ms: f32,
    /// Path-tracing / ReSTIR / hosiery evaluation pass time in milliseconds.
    pub pathtrace_ms: f32,
    /// Upscaler / ray-reconstruction / SVGF pass time in milliseconds.
    pub upscale_ms: f32,
    /// Post-upscale VFX and UI composition pass time in milliseconds.
    pub ui_ms: f32,
}

impl FrameTimingSample {
    /// Sum of the individual tracked sub-passes.
    pub fn tracked_pass_sum_ms(&self) -> f32 {
        self.bvh_build_ms + self.pathtrace_ms + self.upscale_ms + self.ui_ms
    }

    fn all_valid(&self) -> bool {
        [
            self.total_ms,
            self.bvh_build_ms,
            self.pathtrace_ms,
            self.upscale_ms,
            self.ui_ms,
        ]
        .into_iter()
        .all(|t| t.is_finite() && t >= 0.0)
    }
}

/// Resident memory consumption across bounded rendering arenas in MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VramArenaUsage {
    /// Geometry, BLAS/TLAS, and scratch buffer usage in MiB.
    pub geometry_mb: u32,
    /// Online Neural Radiance Cache weights and training ring usage in MiB.
    pub radiance_cache_mb: u32,
    /// Upscaler history and demodulation guide targets in MiB.
    pub upscaler_mb: u32,
    /// Active texture / NTC atlas pool usage in MiB.
    pub textures_mb: u32,
}

impl VramArenaUsage {
    /// Combined VRAM consumption across all tracked arenas in MiB.
    pub const fn total_mb(&self) -> u32 {
        self.geometry_mb
            .saturating_add(self.radiance_cache_mb)
            .saturating_add(self.upscaler_mb)
            .saturating_add(self.textures_mb)
    }
}

/// Audit verdict comparing observed frame timings and VRAM usage against a [`TargetProfile`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameBudgetReport {
    /// Profile evaluated.
    pub profile: TargetProfile,
    /// Hard frame-time limit in milliseconds.
    pub target_frame_ms: f32,
    /// Effective observed frame time in milliseconds.
    pub observed_frame_ms: f32,
    /// Remaining headroom (`target_frame_ms - observed_frame_ms`), negative when over budget.
    pub frame_headroom_ms: f32,
    /// Hard combined VRAM cap in MiB.
    pub max_vram_mb: u32,
    /// Observed combined VRAM consumption in MiB.
    pub observed_vram_mb: u32,
    /// Whether frame timing stayed strictly inside budget.
    pub frame_within_budget: bool,
    /// Whether combined and per-arena VRAM stayed strictly inside budget.
    pub vram_within_budget: bool,
    /// Overall pass/fail gate (`frame_within_budget && vram_within_budget`).
    pub passed: bool,
    /// Human-readable descriptions of every violated check.
    pub violations: Vec<String>,
}

/// Audit `timing` and `vram` against the hard caps configured for `profile`.
pub fn audit_frame_budget(
    profile: TargetProfile,
    timing: &FrameTimingSample,
    vram: &VramArenaUsage,
) -> FrameBudgetReport {
    let target_frame_ms = profile.target_frame_ms();
    let max_vram_mb = profile.max_vram_mb();
    let observed_vram_mb = vram.total_mb();
    let mut violations = Vec::new();

    let (observed_frame_ms, frame_within_budget) = if !timing.all_valid() {
        violations.push("frame timing sample contains non-finite or negative value".to_owned());
        (f32::NAN, false)
    } else {
        let pass_sum = timing.tracked_pass_sum_ms();
        let observed = timing.total_ms.max(pass_sum);
        if !observed.is_finite() {
            violations.push("frame timing sample sum overflowed to non-finite value".to_owned());
            (f32::NAN, false)
        } else if observed > target_frame_ms {
            violations.push(format!(
                "frame time {observed:.2} ms exceeds {target_frame_ms:.2} ms target"
            ));
            (observed, false)
        } else {
            (observed, true)
        }
    };

    let mut vram_within_budget = true;
    if observed_vram_mb > max_vram_mb {
        vram_within_budget = false;
        violations.push(format!(
            "total VRAM {observed_vram_mb} MiB exceeds {max_vram_mb} MiB cap"
        ));
    }

    check_arena(
        "geometry",
        vram.geometry_mb,
        profile.max_geometry_mb(),
        &mut vram_within_budget,
        &mut violations,
    );
    check_arena(
        "radiance_cache",
        vram.radiance_cache_mb,
        profile.max_radiance_cache_mb(),
        &mut vram_within_budget,
        &mut violations,
    );
    check_arena(
        "upscaler",
        vram.upscaler_mb,
        profile.max_upscaler_mb(),
        &mut vram_within_budget,
        &mut violations,
    );
    check_arena(
        "textures",
        vram.textures_mb,
        profile.max_textures_mb(),
        &mut vram_within_budget,
        &mut violations,
    );

    let frame_headroom_ms = if observed_frame_ms.is_finite() {
        target_frame_ms - observed_frame_ms
    } else {
        f32::NAN
    };
    let passed = frame_within_budget && vram_within_budget && violations.is_empty();

    FrameBudgetReport {
        profile,
        target_frame_ms,
        observed_frame_ms,
        frame_headroom_ms,
        max_vram_mb,
        observed_vram_mb,
        frame_within_budget,
        vram_within_budget,
        passed,
        violations,
    }
}

fn check_arena(
    name: &str,
    observed: u32,
    limit: u32,
    within_budget: &mut bool,
    violations: &mut Vec<String>,
) {
    if observed > limit {
        *within_budget = false;
        violations.push(format!(
            "{name} arena {observed} MiB exceeds {limit} MiB cap"
        ));
    }
}
