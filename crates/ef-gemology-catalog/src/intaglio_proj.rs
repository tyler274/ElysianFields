//! Orthographic PMX bust depth-buffer projector into
//! [`bevy_gemcut_core::intaglio::ReliefHeightfield`] grids suitable for Peak
//! Reverse Intaglio and Essex Crystal carving.

use std::fs;
use std::io;
use std::path::Path;

use bevy_gemcut_core::intaglio::{
    CarvingFinish, IntaglioMode, IntaglioRayConfig, MAX_RELIEF_DIM, ReliefError, ReliefHeightfield,
    trace_intaglio_ray,
};
use ef_hoyo_model_catalog::{PmxError, PmxModel, parse_pmx, sha256_bytes};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum local `.pmx` file size accepted by [`project_pmx_file_to_heightfield`] (64 MiB).
pub const MAX_PMX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Orthographic camera viewing direction used during depth-buffer projection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioProjectionAxis {
    /// Camera on `+Z` looking toward `-Z` (standard frontal PMX portrait view).
    #[default]
    FrontNegZ,
    /// Camera on `-Z` looking toward `+Z`.
    FrontPosZ,
    /// Camera on `+Y` looking toward `-Y`.
    TopNegY,
    /// Camera on `+X` looking toward `-X`.
    SideNegX,
}

/// Configuration controlling orthographic mesh-to-heightfield projection.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IntaglioProjectionConfig {
    /// Output heightfield width in pixels (`1..=MAX_RELIEF_DIM`).
    pub width: usize,
    /// Output heightfield height in pixels (`1..=MAX_RELIEF_DIM`).
    pub height: usize,
    /// Viewing axis for orthographic projection.
    pub axis: IntaglioProjectionAxis,
    /// Uniform border margin fraction left uncarved around the silhouette (`[0.0, 0.40]`).
    pub background_margin_frac: f32,
    /// Physical carving depth in millimeters stored in [`ReliefHeightfield`].
    pub max_depth_mm: f32,
    /// Radius in pixels for the soft bevel smoothing pass around silhouette boundaries.
    pub bevel_radius_px: usize,
    /// Strength in `[0.0, 1.0]` blending raw depth toward the soft bevel-smoothed field.
    pub bevel_strength: f32,
    /// Positive exponent applied to normalized depth values (`1.0` = linear).
    pub depth_gamma: f32,
    /// Optional vertical crop keeping only the upper fraction of mesh height
    /// (for example `Some(0.35)` frames a head-and-shoulders bust from a full body).
    pub bust_top_fraction: Option<f32>,
    /// When `false` (default), nearest front surface maps to `1.0` (deepest carving)
    /// and background remains `0.0`. When `true`, depth values inside the silhouette invert.
    pub invert_depth: bool,
}

impl Default for IntaglioProjectionConfig {
    fn default() -> Self {
        Self {
            width: 128,
            height: 128,
            axis: IntaglioProjectionAxis::FrontNegZ,
            background_margin_frac: 0.10,
            max_depth_mm: 2.4,
            bevel_radius_px: 2,
            bevel_strength: 0.65,
            depth_gamma: 1.0,
            bust_top_fraction: None,
            invert_depth: false,
        }
    }
}

/// Errors produced during orthographic PMX bust projection.
#[derive(Debug, Error)]
pub enum IntaglioProjError {
    #[error("input mesh contains no vertices")]
    EmptyMesh,
    #[error("input mesh contains no valid triangles")]
    NoValidTriangles,
    #[error("invalid projection parameter: {0}")]
    InvalidParam(String),
    #[error("relief heightfield error: {0}")]
    Relief(#[from] ReliefError),
    #[error("pmx parse error: {0}")]
    Pmx(#[from] PmxError),
    #[error("io error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// Output produced by orthographic projection into a [`ReliefHeightfield`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntaglioProjectionReport {
    pub heightfield: ReliefHeightfield,
    pub source_vertices: usize,
    pub source_triangles: usize,
    pub rasterized_triangles: usize,
    pub covered_pixels: usize,
    pub coverage_ratio: f32,
    pub min_depth: f32,
    pub max_depth: f32,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    /// Deterministic SHA-256 hex digest of the little-endian `f32` depth buffer.
    pub heightfield_sha256: String,
}

/// Compact summary returned by tracing a deterministic sample grid through the
/// projected relief heightfield using `bevy_gemcut_core::intaglio::trace_intaglio_ray`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IntaglioPreviewSummary {
    pub mode: IntaglioMode,
    pub finish: CarvingFinish,
    pub sampled_rays: usize,
    pub relief_hits: usize,
    pub hit_ratio: f32,
    pub mean_parallax: f32,
    pub tir_framed_rays: usize,
}

/// Projects an indexed triangle mesh orthogonally into a normalized `[0.0, 1.0]`
/// [`ReliefHeightfield`] with background margin and soft edge beveling.
pub fn project_triangles_to_heightfield(
    positions: &[[f32; 3]],
    indices: &[u32],
    config: &IntaglioProjectionConfig,
) -> Result<IntaglioProjectionReport, IntaglioProjError> {
    if config.width == 0 || config.height == 0 {
        return Err(ReliefError::ZeroDimension {
            width: config.width,
            height: config.height,
        }
        .into());
    }
    if config.width > MAX_RELIEF_DIM || config.height > MAX_RELIEF_DIM {
        return Err(ReliefError::DimensionTooLarge {
            width: config.width,
            height: config.height,
            max: MAX_RELIEF_DIM,
        }
        .into());
    }
    if positions.is_empty() {
        return Err(IntaglioProjError::EmptyMesh);
    }
    if indices.len() < 3 {
        return Err(IntaglioProjError::NoValidTriangles);
    }
    if !config.depth_gamma.is_finite() || config.depth_gamma <= 0.0 {
        return Err(IntaglioProjError::InvalidParam(
            "depth_gamma must be positive and finite".to_owned(),
        ));
    }
    if !config.max_depth_mm.is_finite() || config.max_depth_mm <= 0.0 {
        return Err(IntaglioProjError::InvalidParam(
            "max_depth_mm must be positive and finite".to_owned(),
        ));
    }

    let margin = if config.background_margin_frac.is_finite() {
        config.background_margin_frac.clamp(0.0, 0.40)
    } else {
        0.10
    };
    let bevel_strength = if config.bevel_strength.is_finite() {
        config.bevel_strength.clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Determine optional Y cutoff for head-and-shoulders bust framing.
    let mut full_y_min = f32::INFINITY;
    let mut full_y_max = f32::NEG_INFINITY;
    for p in positions {
        if is_finite3(*p) {
            full_y_min = full_y_min.min(p[1]);
            full_y_max = full_y_max.max(p[1]);
        }
    }
    if !full_y_min.is_finite() || !full_y_max.is_finite() {
        return Err(IntaglioProjError::NoValidTriangles);
    }

    let y_cutoff = config.bust_top_fraction.and_then(|frac| {
        if frac.is_finite() {
            let f = frac.clamp(0.05, 1.0);
            let span = (full_y_max - full_y_min).max(0.0);
            Some(full_y_max - f * span)
        } else {
            None
        }
    });

    // Gather valid triangles (after optional bust crop) and compute tight AABB.
    let source_triangles = indices.len() / 3;
    let mut kept_tris: Vec<[[f32; 3]; 3]> = Vec::with_capacity(source_triangles);
    let mut bounds_min = [f32::INFINITY; 3];
    let mut bounds_max = [f32::NEG_INFINITY; 3];

    for tri in indices.as_chunks::<3>().0 {
        let Some(&p0) = positions.get(tri[0] as usize) else {
            continue;
        };
        let Some(&p1) = positions.get(tri[1] as usize) else {
            continue;
        };
        let Some(&p2) = positions.get(tri[2] as usize) else {
            continue;
        };
        if !is_finite3(p0) || !is_finite3(p1) || !is_finite3(p2) {
            continue;
        }
        if let Some(cut) = y_cutoff {
            let centroid_y = (p0[1] + p1[1] + p2[1]) / 3.0;
            if centroid_y < cut {
                continue;
            }
        }
        for p in [p0, p1, p2] {
            for k in 0..3 {
                bounds_min[k] = bounds_min[k].min(p[k]);
                bounds_max[k] = bounds_max[k].max(p[k]);
            }
        }
        kept_tris.push([p0, p1, p2]);
    }

    if kept_tris.is_empty() {
        return Err(IntaglioProjError::NoValidTriangles);
    }

    // Project bounds into orthographic (sx, sy, sz) where larger sz is closer to camera.
    let mut proj_min_x = f32::INFINITY;
    let mut proj_max_x = f32::NEG_INFINITY;
    let mut proj_min_y = f32::INFINITY;
    let mut proj_max_y = f32::NEG_INFINITY;

    for tri in &kept_tris {
        for p in tri {
            let [sx, sy, _] = project_point(*p, config.axis);
            proj_min_x = proj_min_x.min(sx);
            proj_max_x = proj_max_x.max(sx);
            proj_min_y = proj_min_y.min(sy);
            proj_max_y = proj_max_y.max(sy);
        }
    }

    let span_x = (proj_max_x - proj_min_x).max(1.0e-5);
    let span_y = (proj_max_y - proj_min_y).max(1.0e-5);
    let center_x = 0.5 * (proj_min_x + proj_max_x);
    let center_y = 0.5 * (proj_min_y + proj_max_y);

    let usable = (1.0 - 2.0 * margin).max(0.05);
    let w_f = config.width as f32;
    let h_f = config.height as f32;
    let avail_w = usable * w_f;
    let avail_h = usable * h_f;
    let scale = (avail_w / span_x).min(avail_h / span_y);
    if !span_x.is_finite()
        || !span_y.is_finite()
        || !center_x.is_finite()
        || !center_y.is_finite()
        || !scale.is_finite()
        || scale <= 0.0
    {
        return Err(IntaglioProjError::NoValidTriangles);
    }

    let len = config.width * config.height;
    let mut z_buffer = vec![f32::NEG_INFINITY; len];
    let mut hit_mask = vec![false; len];
    let mut rasterized_triangles = 0usize;

    for tri in &kept_tris {
        let mut s = [[0.0_f32; 3]; 3];
        for (i, p) in tri.iter().enumerate() {
            let [px, py, pz] = project_point(*p, config.axis);
            let x = 0.5 * w_f + (px - center_x) * scale;
            // Top of heightfield (row 0) corresponds to +sy (upright portrait).
            let y = 0.5 * h_f - (py - center_y) * scale;
            s[i] = [x, y, pz];
        }

        if !is_finite3(s[0]) || !is_finite3(s[1]) || !is_finite3(s[2]) {
            continue;
        }
        let area = edge_fn(s[0], s[1], s[2]);
        if area.abs() <= 1.0e-6 || !area.is_finite() {
            continue;
        }
        rasterized_triangles += 1;

        let min_x = s[0][0].min(s[1][0]).min(s[2][0]).floor().max(0.0) as usize;
        let max_x = s[0][0]
            .max(s[1][0])
            .max(s[2][0])
            .ceil()
            .min((config.width - 1) as f32) as usize;
        let min_y = s[0][1].min(s[1][1]).min(s[2][1]).floor().max(0.0) as usize;
        let max_y = s[0][1]
            .max(s[1][1])
            .max(s[2][1])
            .ceil()
            .min((config.height - 1) as f32) as usize;

        if min_x > max_x || min_y > max_y {
            continue;
        }

        let inv_area = 1.0 / area;
        for py in min_y..=max_y {
            let cy = (py as f32) + 0.5;
            let row_off = py * config.width;
            for px in min_x..=max_x {
                let cx = (px as f32) + 0.5;
                let w0 = edge_fn(s[1], s[2], [cx, cy, 0.0]) * inv_area;
                let w1 = edge_fn(s[2], s[0], [cx, cy, 0.0]) * inv_area;
                let w2 = edge_fn(s[0], s[1], [cx, cy, 0.0]) * inv_area;

                if w0 >= -1.0e-5 && w1 >= -1.0e-5 && w2 >= -1.0e-5 {
                    let z = w0 * s[0][2] + w1 * s[1][2] + w2 * s[2][2];
                    let idx = row_off + px;
                    if z.is_finite() && z > z_buffer[idx] {
                        z_buffer[idx] = z;
                        hit_mask[idx] = true;
                    }
                }
            }
        }
    }

    let mut z_min_hit = f32::INFINITY;
    let mut z_max_hit = f32::NEG_INFINITY;
    let mut covered_pixels = 0usize;
    for (i, &hit) in hit_mask.iter().enumerate() {
        if hit {
            covered_pixels += 1;
            z_min_hit = z_min_hit.min(z_buffer[i]);
            z_max_hit = z_max_hit.max(z_buffer[i]);
        }
    }

    let mut depths = vec![0.0_f32; len];
    if covered_pixels > 0 {
        let z_span = z_max_hit - z_min_hit;
        for i in 0..len {
            if !hit_mask[i] {
                continue;
            }
            let raw = if z_span <= 1.0e-6 {
                1.0
            } else {
                ((z_buffer[i] - z_min_hit) / z_span).clamp(0.0, 1.0)
            };
            let adjusted = if config.invert_depth { 1.0 - raw } else { raw };
            // Keep a modest baseline relief pedestal (0.12..=1.0) for silhouette readability
            // when not inverted so shallow back-edge faces stay distinct from background 0.0.
            let mapped = if config.invert_depth {
                adjusted.powf(config.depth_gamma).clamp(0.0, 1.0)
            } else {
                (0.12 + 0.88 * adjusted.powf(config.depth_gamma)).clamp(0.0, 1.0)
            };
            depths[i] = mapped;
        }
    }

    if config.bevel_radius_px > 0 && bevel_strength > 0.0 {
        let smoothed = box_blur_2d(&depths, config.width, config.height, config.bevel_radius_px);
        for i in 0..len {
            if hit_mask[i] {
                depths[i] = (depths[i] * (1.0 - bevel_strength) + smoothed[i] * bevel_strength)
                    .clamp(0.0, 1.0);
            } else {
                // Soft outer bevel feather fading smoothly into uncarved crystal.
                depths[i] = (smoothed[i] * bevel_strength * 0.5).clamp(0.0, 1.0);
            }
        }
    }

    let heightfield =
        ReliefHeightfield::new(config.width, config.height, depths, config.max_depth_mm)?;
    let heightfield_sha256 = hash_depths_le(heightfield.depths());
    let coverage_ratio = (covered_pixels as f32) / (len as f32);

    Ok(IntaglioProjectionReport {
        min_depth: heightfield.min_depth(),
        max_depth: heightfield.max_depth(),
        heightfield,
        source_vertices: positions.len(),
        source_triangles,
        rasterized_triangles,
        covered_pixels,
        coverage_ratio,
        bounds_min,
        bounds_max,
        heightfield_sha256,
    })
}

/// Projects a parsed [`PmxModel`] orthogonally into a [`ReliefHeightfield`].
pub fn project_pmx_to_heightfield(
    model: &PmxModel,
    config: &IntaglioProjectionConfig,
) -> Result<IntaglioProjectionReport, IntaglioProjError> {
    let positions: Vec<[f32; 3]> = model.vertices.iter().map(|v| v.position).collect();
    project_triangles_to_heightfield(&positions, &model.indices, config)
}

/// Reads a local `.pmx` file offline, parses it via `ef_hoyo_model_catalog::parse_pmx`,
/// and projects it orthogonally into a [`ReliefHeightfield`].
pub fn project_pmx_file_to_heightfield(
    path: &Path,
    config: &IntaglioProjectionConfig,
) -> Result<IntaglioProjectionReport, IntaglioProjError> {
    let meta = fs::metadata(path).map_err(|source| IntaglioProjError::Io {
        path: crate::to_ascii_display(&path.display().to_string()),
        source,
    })?;
    if meta.len() > MAX_PMX_FILE_BYTES {
        return Err(IntaglioProjError::InvalidParam(format!(
            "pmx file size {} exceeds limit {} bytes",
            meta.len(),
            MAX_PMX_FILE_BYTES
        )));
    }
    let bytes = fs::read(path).map_err(|source| IntaglioProjError::Io {
        path: crate::to_ascii_display(&path.display().to_string()),
        source,
    })?;
    let model = parse_pmx(&bytes)?;
    project_pmx_to_heightfield(&model, config)
}

/// Traces a deterministic 9x9 tilted ray grid through the projected relief
/// heightfield using `bevy_gemcut_core::intaglio::trace_intaglio_ray`.
#[must_use]
pub fn sample_intaglio_preview_metrics(
    report: &IntaglioProjectionReport,
    mode: IntaglioMode,
    finish: CarvingFinish,
    ior: f32,
) -> IntaglioPreviewSummary {
    const GRID: usize = 9;
    let cfg = IntaglioRayConfig {
        mode,
        finish,
        ior,
        ..IntaglioRayConfig::default()
    };
    let mut hits = 0usize;
    let mut tir_rays = 0usize;
    let mut parallax_sum = 0.0_f32;
    let view_dir = [0.16, 0.08, -0.98];

    for gy in 0..GRID {
        let v = (gy as f32) / ((GRID - 1) as f32);
        for gx in 0..GRID {
            let u = (gx as f32) / ((GRID - 1) as f32);
            let s = trace_intaglio_ray(&report.heightfield, [u, v], view_dir, &cfg);
            if s.hit_relief {
                hits += 1;
            }
            if s.tir_framed {
                tir_rays += 1;
            }
            let mag = (s.parallax_offset[0] * s.parallax_offset[0]
                + s.parallax_offset[1] * s.parallax_offset[1])
                .sqrt();
            parallax_sum += mag;
        }
    }

    let total = GRID * GRID;
    IntaglioPreviewSummary {
        mode,
        finish,
        sampled_rays: total,
        relief_hits: hits,
        hit_ratio: (hits as f32) / (total as f32),
        mean_parallax: parallax_sum / (total as f32),
        tir_framed_rays: tir_rays,
    }
}

fn project_point(p: [f32; 3], axis: IntaglioProjectionAxis) -> [f32; 3] {
    match axis {
        IntaglioProjectionAxis::FrontNegZ => [p[0], p[1], p[2]],
        IntaglioProjectionAxis::FrontPosZ => [-p[0], p[1], -p[2]],
        IntaglioProjectionAxis::TopNegY => [p[0], -p[2], p[1]],
        IntaglioProjectionAxis::SideNegX => [-p[2], p[1], p[0]],
    }
}

fn edge_fn(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> f32 {
    (p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])
}

fn is_finite3(p: [f32; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

fn box_blur_2d(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let r = radius.min(12);
    let mut temp = vec![0.0_f32; src.len()];
    let mut dst = vec![0.0_f32; src.len()];

    // Horizontal pass.
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let x0 = x.saturating_sub(r);
            let x1 = (x + r).min(width - 1);
            let mut sum = 0.0_f32;
            let mut count = 0usize;
            for sx in x0..=x1 {
                sum += src[row + sx];
                count += 1;
            }
            temp[row + x] = if count > 0 { sum / (count as f32) } else { 0.0 };
        }
    }

    // Vertical pass.
    for y in 0..height {
        let y0 = y.saturating_sub(r);
        let y1 = (y + r).min(height - 1);
        for x in 0..width {
            let mut sum = 0.0_f32;
            let mut count = 0usize;
            for sy in y0..=y1 {
                sum += temp[sy * width + x];
                count += 1;
            }
            dst[y * width + x] = if count > 0 { sum / (count as f32) } else { 0.0 };
        }
    }

    dst
}

fn hash_depths_le(depths: &[f32]) -> String {
    let mut bytes = Vec::with_capacity(depths.len() * 4);
    for &d in depths {
        bytes.extend_from_slice(&d.to_le_bytes());
    }
    sha256_bytes(&bytes)
}
