//! Cross-tier canonical differential rendering suite runner and heatmap emitter.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::DiffRenderError;
use crate::metrics::{
    RenderDiffReport, RenderDiffThreshold, compare_frames, render_diff_heatmap_png,
};
use crate::scenes::{CanonicalDiffScene, RenderMode, render_canonical_scene};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Configuration for [`run_render_diff_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderDiffSuiteConfig {
    /// Square resolution (`resolution × resolution`) used for all canonical scenes.
    pub resolution: u32,
    /// Optional directory where `<scene>.heatmap.png` files are written.
    pub heatmap_out_dir: Option<PathBuf>,
}

impl Default for RenderDiffSuiteConfig {
    fn default() -> Self {
        Self {
            resolution: 32,
            heatmap_out_dir: None,
        }
    }
}

/// Aggregated cross-tier rendering differential suite output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderDiffSuiteReport {
    /// `true` when every scene and tier comparison passed all thresholds.
    pub passed: bool,
    /// Square resolution evaluated across the suite.
    pub resolution: u32,
    /// Individual scene-vs-tier comparison reports.
    pub scene_reports: Vec<RenderDiffReport>,
    /// Sanitized heatmap filenames emitted when `heatmap_out_dir` was provided.
    pub heatmap_files_written: Vec<String>,
    /// Deterministic FNV-1a digest summarizing suite configuration, hashes, and metrics.
    pub suite_hash: u64,
}

/// Execute all four canonical scenes comparing [`RenderMode::SupersampledReference`]
/// against `Tier1PathTrace`, `Tier3NeuralAssisted`, and `Tier4MobileWebGpu`.
pub fn run_render_diff_suite(
    cfg: &RenderDiffSuiteConfig,
) -> Result<RenderDiffSuiteReport, DiffRenderError> {
    if cfg.resolution == 0 || cfg.resolution > 1024 {
        return Err(DiffRenderError::InvalidResolution(cfg.resolution));
    }

    if let Some(dir) = &cfg.heatmap_out_dir {
        fs::create_dir_all(dir)?;
    }

    const CANDIDATE_MODES: [RenderMode; 3] = [
        RenderMode::Tier1PathTrace,
        RenderMode::Tier3NeuralAssisted,
        RenderMode::Tier4MobileWebGpu,
    ];

    let mut scene_reports =
        Vec::with_capacity(CanonicalDiffScene::ALL.len() * CANDIDATE_MODES.len());
    let mut heatmap_files_written = Vec::new();
    let mut passed = true;

    for scene in CanonicalDiffScene::ALL {
        let (ref_srgb, _ref_hdr) = render_canonical_scene(
            scene,
            RenderMode::SupersampledReference,
            cfg.resolution,
            0.0,
        )?;
        let threshold = match scene {
            CanonicalDiffScene::HosierySheerGradient | CanonicalDiffScene::FishnetMoireStress => {
                RenderDiffThreshold::hosiery_moire_guard()
            }
            CanonicalDiffScene::CardFoilTabletop | CanonicalDiffScene::BossSummonVfxBloom => {
                RenderDiffThreshold::strict_cross_tier()
            }
        };

        let mut worst_candidate = None;
        let mut worst_psnr = f32::INFINITY;

        for mode in CANDIDATE_MODES {
            let (cand_srgb, cand_hdr) = render_canonical_scene(scene, mode, cfg.resolution, 0.0)?;
            let name = format!("{}__{}", scene.display_name(), mode.label());
            let report = compare_frames(&name, &ref_srgb, &cand_srgb, Some(&cand_hdr), &threshold)?;
            if !report.passed {
                passed = false;
            }
            if report.metrics.psnr_db < worst_psnr {
                worst_psnr = report.metrics.psnr_db;
                worst_candidate = Some(cand_srgb);
            }
            scene_reports.push(report);
        }

        if let (Some(dir), Some(cand_frame)) = (&cfg.heatmap_out_dir, worst_candidate.as_ref()) {
            let file_name = sanitize_heatmap_filename(&format!("{}.heatmap.png", scene.slug()))?;
            let png_bytes = render_diff_heatmap_png(&ref_srgb, cand_frame)?;
            fs::write(dir.join(&file_name), png_bytes)?;
            heatmap_files_written.push(file_name);
        }
    }

    let suite_hash = compute_suite_hash(cfg.resolution, &scene_reports);
    Ok(RenderDiffSuiteReport {
        passed,
        resolution: cfg.resolution,
        scene_reports,
        heatmap_files_written,
        suite_hash,
    })
}

fn sanitize_heatmap_filename(raw: &str) -> Result<String, DiffRenderError> {
    if raw.is_empty() || raw.contains("..") || raw.contains('/') || raw.contains('\\') {
        return Err(DiffRenderError::InvalidOutputPath(raw.to_owned()));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(DiffRenderError::InvalidOutputPath(raw.to_owned()));
    }
    Ok(raw.to_owned())
}

fn compute_suite_hash(resolution: u32, reports: &[RenderDiffReport]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    hash = fnv1a_update(hash, &resolution.to_le_bytes());
    for report in reports {
        hash = fnv1a_update(hash, report.scene_name.as_bytes());
        hash = fnv1a_update(hash, &[u8::from(report.passed)]);
        hash = fnv1a_update(hash, &report.frame_hash_ref.to_le_bytes());
        hash = fnv1a_update(hash, &report.frame_hash_cand.to_le_bytes());
        hash = fnv1a_update(hash, &report.metrics.nan_or_inf_count.to_le_bytes());
        hash = fnv1a_update(hash, &report.metrics.psnr_db.to_bits().to_le_bytes());
        hash = fnv1a_update(hash, &report.metrics.ssim.to_bits().to_le_bytes());
    }
    hash
}

#[inline]
fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}
