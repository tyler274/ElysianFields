//! Render domain differential runner composing `ef-diff-render` and `ef-gpu-arena-verifier`.

use ef_diff_render::{
    CanonicalDiffScene, RenderDiffReport, RenderDiffSuiteConfig, RenderDiffThreshold, RenderMode,
    RgbaF32Frame, RgbaFrame, compare_frames, render_canonical_scene, render_diff_heatmap_png,
    run_render_diff_suite,
};
use ef_gpu_arena_verifier::run_gpu_arena_verifier_showcase;
use serde::{Deserialize, Serialize};

use crate::DiffTriadError;
use crate::report::{DomainStatus, Fnv1a64, TriadDomainKind, TriadDomainSummary};

/// Standard PNG magic signature verified on in-memory golden diff heatmaps.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Configuration for the render differential verification domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderDomainConfig {
    /// Square resolution evaluated across all canonical `ef-diff-render` scenes.
    pub resolution: u32,
    /// Maximum tolerated VRAM arena leak bytes across the soak audit (`0` for strict gate).
    pub max_arena_leaked_bytes: u64,
    /// Optional golden-frame probe enforcing strict PSNR/SSIM/OKLab+Sobel budgets.
    pub golden_probe_threshold: RenderDiffThreshold,
    /// Whether to emit and validate an in-memory golden diff heatmap PNG.
    pub verify_heatmap_png: bool,
    /// Optional injected HDR NaN/Inf count simulating a shader corruption regression.
    pub injected_nan_or_inf_count: Option<usize>,
    /// Optional injected PSNR drop (dB) below threshold simulating a quality regression.
    pub injected_psnr_override_db: Option<f32>,
    /// Optional injected arena leaked bytes simulating a VRAM lifetime regression.
    pub injected_arena_leaked_bytes: Option<u64>,
}

impl Default for RenderDomainConfig {
    fn default() -> Self {
        Self {
            resolution: 32,
            max_arena_leaked_bytes: 0,
            golden_probe_threshold: RenderDiffThreshold::strict_cross_tier(),
            verify_heatmap_png: true,
            injected_nan_or_inf_count: None,
            injected_psnr_override_db: None,
            injected_arena_leaked_bytes: None,
        }
    }
}

/// Consolidated metrics and pass/fail verdict for the render differential domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderDomainReport {
    /// Fail-closed verdict for the render domain.
    pub status: DomainStatus,
    /// Number of sub-checks passed.
    pub checks_passed: usize,
    /// Total sub-checks evaluated.
    pub checks_total: usize,
    /// Number of detected regression deltas (must be `0` to pass).
    pub regression_delta_count: usize,
    /// Square resolution rendered across canonical scenes.
    pub resolution: u32,
    /// Total scene-vs-tier comparisons evaluated (`4 scenes x 3 tiers = 12`).
    pub scene_comparisons: usize,
    /// Worst (minimum) PSNR in dB observed across all comparisons.
    pub min_psnr_db: f32,
    /// Worst (minimum) windowed SSIM observed across all comparisons.
    pub min_ssim: f32,
    /// Worst (maximum) OKLab + Sobel perceptual edge error observed.
    pub max_perceptual_edge_err: f32,
    /// Total non-finite (`NaN`/`Inf`) HDR pixels observed (including any injected probe).
    pub nan_or_inf_count: usize,
    /// Byte length of the in-memory golden diff heatmap PNG (`0` if skipped).
    pub heatmap_png_bytes: usize,
    /// Verified PNG signature magic match for the emitted heatmap.
    pub heatmap_png_valid: bool,
    /// VRAM arena frames soaked by `ef-gpu-arena-verifier`.
    pub arena_soak_frames: u32,
    /// Live VRAM arena bytes remaining after soak completion (`0` required).
    pub arena_leaked_bytes: u64,
    /// FNV-1a digest from `ef-diff-render`.
    pub render_suite_hash: u64,
    /// FNV-1a digest from `ef-gpu-arena-verifier`.
    pub arena_digest: u64,
    /// Combined deterministic FNV-1a digest for the render domain.
    pub domain_digest: u64,
    /// Failure diagnostics (empty when passed).
    pub failure_reasons: Vec<String>,
}

impl RenderDomainReport {
    /// Projects this domain report into a uniform [`TriadDomainSummary`].
    #[must_use]
    pub fn summary(&self) -> TriadDomainSummary {
        TriadDomainSummary {
            domain: TriadDomainKind::Render,
            status: self.status,
            checks_passed: self.checks_passed,
            checks_total: self.checks_total,
            regression_delta_count: self.regression_delta_count,
            domain_digest: self.domain_digest,
            failure_reasons: self.failure_reasons.clone(),
        }
    }
}

/// Evaluates an arbitrary reference/candidate frame pair against a threshold for regression probes.
pub fn verify_render_frame_against_golden(
    scene_name: &str,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    candidate_hdr: Option<&RgbaF32Frame>,
    threshold: &RenderDiffThreshold,
) -> Result<RenderDiffReport, DiffTriadError> {
    Ok(compare_frames(
        scene_name,
        reference,
        candidate,
        candidate_hdr,
        threshold,
    )?)
}

/// Executes all render domain checks: PSNR/SSIM/OKLab+Sobel suite, golden diff heatmap,
/// zero NaN/Inf HDR validation, and VRAM arena zero-leak conservation audit.
pub fn run_render_domain(cfg: &RenderDomainConfig) -> Result<RenderDomainReport, DiffTriadError> {
    let suite_cfg = RenderDiffSuiteConfig {
        resolution: cfg.resolution,
        heatmap_out_dir: None,
    };
    let suite = run_render_diff_suite(&suite_cfg)?;
    let arena = run_gpu_arena_verifier_showcase();

    let mut min_psnr_db = f32::INFINITY;
    let mut min_ssim = f32::INFINITY;
    let mut max_perceptual_edge_err = 0.0_f32;
    let mut nan_or_inf_count = 0_usize;
    let mut failed_scene_count = 0_usize;

    for report in &suite.scene_reports {
        if report.metrics.psnr_db.is_finite() {
            min_psnr_db = min_psnr_db.min(report.metrics.psnr_db);
        } else {
            nan_or_inf_count = nan_or_inf_count.saturating_add(1);
        }
        if report.metrics.ssim.is_finite() {
            min_ssim = min_ssim.min(report.metrics.ssim);
        } else {
            nan_or_inf_count = nan_or_inf_count.saturating_add(1);
        }
        if report.metrics.perceptual_edge_err.is_finite() {
            max_perceptual_edge_err =
                max_perceptual_edge_err.max(report.metrics.perceptual_edge_err);
        } else {
            nan_or_inf_count = nan_or_inf_count.saturating_add(1);
        }
        nan_or_inf_count = nan_or_inf_count.saturating_add(report.metrics.nan_or_inf_count);
        if !report.passed {
            failed_scene_count = failed_scene_count.saturating_add(1);
        }
    }
    if !min_psnr_db.is_finite() {
        min_psnr_db = 0.0;
    }
    if !min_ssim.is_finite() {
        min_ssim = 0.0;
    }
    if let Some(injected_psnr) = cfg.injected_psnr_override_db {
        if injected_psnr.is_finite() {
            min_psnr_db = min_psnr_db.min(injected_psnr);
        } else {
            nan_or_inf_count = nan_or_inf_count.saturating_add(1);
        }
    }
    if let Some(injected_non_finite) = cfg.injected_nan_or_inf_count {
        nan_or_inf_count = nan_or_inf_count.saturating_add(injected_non_finite);
    }

    let (heatmap_png_bytes, heatmap_png_valid) = if cfg.verify_heatmap_png {
        let (ref_srgb, _ref_hdr) = render_canonical_scene(
            CanonicalDiffScene::CardFoilTabletop,
            RenderMode::SupersampledReference,
            cfg.resolution,
            0.0,
        )?;
        let (cand_srgb, _cand_hdr) = render_canonical_scene(
            CanonicalDiffScene::CardFoilTabletop,
            RenderMode::Tier4MobileWebGpu,
            cfg.resolution,
            0.0,
        )?;
        let png = render_diff_heatmap_png(&ref_srgb, &cand_srgb)?;
        let valid = png.len() >= PNG_MAGIC.len() && png[..PNG_MAGIC.len()] == PNG_MAGIC;
        (png.len(), valid)
    } else {
        (0, true)
    };

    let arena_leaked_bytes = cfg
        .injected_arena_leaked_bytes
        .unwrap_or(arena.soak.end_live_bytes);

    let mut checks_total = 0_usize;
    let mut checks_passed = 0_usize;
    let mut regression_delta_count = 0_usize;
    let mut failure_reasons = Vec::new();

    // Check 1: Cross-tier PSNR/SSIM/OKLab+Sobel suite pass.
    checks_total += 1;
    let psnr_budget_ok = cfg
        .injected_psnr_override_db
        .is_none_or(|p| p.is_finite() && p >= cfg.golden_probe_threshold.min_psnr_db);
    let non_empty_scenes = !suite.scene_reports.is_empty();
    if suite.passed && non_empty_scenes && failed_scene_count == 0 && psnr_budget_ok {
        checks_passed += 1;
    } else {
        let delta = failed_scene_count.max(usize::from(!psnr_budget_ok || !non_empty_scenes));
        regression_delta_count = regression_delta_count.saturating_add(delta);
        if !non_empty_scenes {
            failure_reasons.push("render suite returned zero scene comparisons".to_owned());
        }
        if !psnr_budget_ok {
            failure_reasons.push(format!(
                "render PSNR {min_psnr_db:.2} dB below threshold {:.2} dB",
                cfg.golden_probe_threshold.min_psnr_db
            ));
        }
        if failed_scene_count > 0 || !suite.passed {
            failure_reasons.push(format!(
                "{failed_scene_count} render scene comparison(s) failed threshold checks"
            ));
        }
    }

    // Check 2: Zero NaN/Inf across HDR buffers.
    checks_total += 1;
    if nan_or_inf_count == 0 {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(nan_or_inf_count);
        failure_reasons.push(format!(
            "render HDR buffers contained {nan_or_inf_count} non-finite pixel(s)"
        ));
    }

    // Check 3: Golden diff heatmap PNG emitted and valid.
    checks_total += 1;
    if heatmap_png_valid {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push("golden diff heatmap PNG failed signature verification".to_owned());
    }

    // Check 4: VRAM arena zero-leak and conservation check.
    checks_total += 1;
    let arena_ok = arena.all_passed
        && arena.soak.conservation_verified
        && arena.soak.zero_leak_verified
        && arena.soak.zero_growth_verified
        && arena_leaked_bytes <= cfg.max_arena_leaked_bytes;
    if arena_ok {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push(format!(
            "VRAM arena audit failed (leaked_bytes={arena_leaked_bytes}, max_allowed={}, soak_ok={})",
            cfg.max_arena_leaked_bytes, arena.soak.zero_leak_verified
        ));
    }

    let status = DomainStatus::from_outcome(checks_passed == checks_total, regression_delta_count);

    let mut hasher = Fnv1a64::new();
    hasher.write_str(TriadDomainKind::Render.as_str());
    hasher.write_bool(status.is_passed());
    hasher.write_u32(cfg.resolution);
    hasher.write_usize(suite.scene_reports.len());
    hasher.write_u32(min_psnr_db.to_bits());
    hasher.write_u32(min_ssim.to_bits());
    hasher.write_u32(max_perceptual_edge_err.to_bits());
    hasher.write_usize(nan_or_inf_count);
    hasher.write_usize(heatmap_png_bytes);
    hasher.write_bool(heatmap_png_valid);
    hasher.write_u32(arena.soak.frame_count);
    hasher.write_u64(arena_leaked_bytes);
    hasher.write_u64(suite.suite_hash);
    hasher.write_u64(arena.report_digest);
    hasher.write_usize(regression_delta_count);

    Ok(RenderDomainReport {
        status,
        checks_passed,
        checks_total,
        regression_delta_count,
        resolution: cfg.resolution,
        scene_comparisons: suite.scene_reports.len(),
        min_psnr_db,
        min_ssim,
        max_perceptual_edge_err,
        nan_or_inf_count,
        heatmap_png_bytes,
        heatmap_png_valid,
        arena_soak_frames: arena.soak.frame_count,
        arena_leaked_bytes,
        render_suite_hash: suite.suite_hash,
        arena_digest: arena.report_digest,
        domain_digest: hasher.finish(),
        failure_reasons,
    })
}
