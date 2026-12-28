//! Differential rendering metrics (MAE, RMSE, PSNR, windowed SSIM, OKLab + Sobel
//! FLIP-inspired spatial-edge error, outlier percentage, HDR NaN/Inf checks) and
//! diff-heatmap PNG emission.

use serde::{Deserialize, Serialize};

use crate::DiffRenderError;
use crate::image_buffer::{
    RgbaF32Frame, RgbaFrame, encode_frame_png, fnv1a_frame_hash, oklab_delta_e, srgb_to_oklab,
};

/// Finite upper cap applied to PSNR (in dB) when two frames are bit-identical,
/// guaranteeing JSON-safe numeric serialization.
pub const MAX_FINITE_PSNR_DB: f32 = 100.0;

const SSIM_C1: f64 = 0.01 * 0.01;
const SSIM_C2: f64 = 0.03 * 0.03;

/// Acceptance thresholds evaluated by [`compare_frames`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RenderDiffThreshold {
    /// Minimum acceptable PSNR in decibels (`MAX_FINITE_PSNR_DB` for identical frames).
    pub min_psnr_db: f32,
    /// Minimum acceptable mean windowed SSIM (`-1.0..=1.0`).
    pub min_ssim: f32,
    /// Maximum acceptable combined OKLab delta E + Sobel edge error.
    pub max_perceptual_err: f32,
    /// Maximum acceptable percentage (`0.0..=100.0`) of outlier pixels.
    pub max_outlier_pixel_pct: f32,
    /// Absolute per-channel delta above which a pixel counts as an outlier (`0..=255`).
    pub outlier_channel_delta: u8,
}

impl RenderDiffThreshold {
    /// Strict parity threshold preset for cross-tier desktop/neural/mobile comparisons.
    #[must_use]
    pub const fn strict_cross_tier() -> Self {
        Self {
            min_psnr_db: 32.0,
            min_ssim: 0.92,
            max_perceptual_err: 0.08,
            max_outlier_pixel_pct: 2.0,
            outlier_channel_delta: 24,
        }
    }

    /// Guard preset tuned to catch high-frequency hosiery sheer shifts and fishnet moire aliasing.
    #[must_use]
    pub const fn hosiery_moire_guard() -> Self {
        Self {
            min_psnr_db: 30.0,
            min_ssim: 0.90,
            max_perceptual_err: 0.065,
            max_outlier_pixel_pct: 1.5,
            outlier_channel_delta: 20,
        }
    }

    fn validate(&self) -> Result<(), DiffRenderError> {
        let valid = self.min_psnr_db.is_finite()
            && self.min_ssim.is_finite()
            && (-1.0..=1.0).contains(&self.min_ssim)
            && self.max_perceptual_err.is_finite()
            && self.max_outlier_pixel_pct.is_finite()
            && self.max_perceptual_err >= 0.0
            && (0.0..=100.0).contains(&self.max_outlier_pixel_pct);
        if !valid {
            return Err(DiffRenderError::InvalidParameter(
                "threshold bounds must be finite and within valid ranges",
            ));
        }
        Ok(())
    }
}

/// Quantitative comparison metrics between a reference and candidate frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RenderDiffMetrics {
    /// Mean absolute error over normalized RGBA channels (`0.0..=1.0`).
    pub mae: f32,
    /// Root mean squared error over normalized RGBA channels (`0.0..=1.0`).
    pub rmse: f32,
    /// Maximum single-channel absolute delta (`0..=255`).
    pub max_channel_delta: u8,
    /// Peak signal-to-noise ratio in dB, capped at [`MAX_FINITE_PSNR_DB`] when identical.
    pub psnr_db: f32,
    /// Mean windowed luminance SSIM (`-1.0..=1.0`).
    pub ssim: f32,
    /// Mean FLIP-inspired perceptual error combining OKLab delta E and Sobel edge magnitude delta.
    pub perceptual_edge_err: f32,
    /// Percentage (`0.0..=100.0`) of pixels exceeding `outlier_channel_delta`.
    pub outlier_pixel_pct: f32,
    /// Count of HDR candidate pixels containing at least one `NaN` or `Inf` channel.
    pub nan_or_inf_count: usize,
}

/// Pass/fail differential report for a single rendered frame comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderDiffReport {
    /// Scene or comparison identifier.
    pub scene_name: String,
    /// `true` when every metric satisfies the supplied threshold and HDR buffers are finite.
    pub passed: bool,
    /// Computed numerical error metrics.
    pub metrics: RenderDiffMetrics,
    /// Human-readable descriptions of any violated thresholds.
    pub failure_reasons: Vec<String>,
    /// FNV-1a hash of the reference sRGB frame.
    pub frame_hash_ref: u64,
    /// FNV-1a hash of the candidate sRGB frame.
    pub frame_hash_cand: u64,
}

/// Compare `reference` against `candidate` (and optional HDR `candidate_hdr`) under `threshold`.
///
/// PSNR is explicitly capped at [`MAX_FINITE_PSNR_DB`] (`100.0` dB) when frames are identical
/// so serialized JSON reports never contain non-finite floating-point values.
pub fn compare_frames(
    scene: &str,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    candidate_hdr: Option<&RgbaF32Frame>,
    threshold: &RenderDiffThreshold,
) -> Result<RenderDiffReport, DiffRenderError> {
    threshold.validate()?;
    validate_matching_frames(reference, candidate)?;

    let nan_or_inf_count = if let Some(hdr) = candidate_hdr {
        hdr.validate()?;
        if hdr.width != candidate.width || hdr.height != candidate.height {
            return Err(DiffRenderError::DimensionMismatch {
                expected_width: candidate.width,
                expected_height: candidate.height,
                actual_width: hdr.width,
                actual_height: hdr.height,
            });
        }
        hdr.count_non_finite()
    } else {
        0
    };

    let pixel_count = reference.pixels.len();
    let channel_count = (pixel_count * 4) as f64;
    let mut sum_abs = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    let mut max_channel_delta = 0_u8;
    let mut outlier_pixels = 0_usize;

    let mut ref_lab = Vec::with_capacity(pixel_count);
    let mut cand_lab = Vec::with_capacity(pixel_count);
    let mut ref_lum = Vec::with_capacity(pixel_count);
    let mut cand_lum = Vec::with_capacity(pixel_count);

    for (rp, cp) in reference.pixels.iter().zip(&candidate.pixels) {
        let mut px_max_delta = 0_u8;
        for ch in 0..4 {
            let delta_u8 = rp[ch].abs_diff(cp[ch]);
            if delta_u8 > max_channel_delta {
                max_channel_delta = delta_u8;
            }
            if delta_u8 > px_max_delta {
                px_max_delta = delta_u8;
            }
            let diff_norm = f64::from(delta_u8) / 255.0;
            sum_abs += diff_norm;
            sum_sq += diff_norm * diff_norm;
        }
        if px_max_delta > threshold.outlier_channel_delta {
            outlier_pixels += 1;
        }

        let r_norm = [
            f32::from(rp[0]) / 255.0,
            f32::from(rp[1]) / 255.0,
            f32::from(rp[2]) / 255.0,
        ];
        let c_norm = [
            f32::from(cp[0]) / 255.0,
            f32::from(cp[1]) / 255.0,
            f32::from(cp[2]) / 255.0,
        ];
        ref_lab.push(srgb_to_oklab(r_norm));
        cand_lab.push(srgb_to_oklab(c_norm));
        ref_lum.push(rec709_luma(r_norm));
        cand_lum.push(rec709_luma(c_norm));
    }

    let mae = (sum_abs / channel_count) as f32;
    let mse = sum_sq / channel_count;
    let rmse = mse.sqrt() as f32;
    let psnr_db = if mse <= 0.0 {
        MAX_FINITE_PSNR_DB
    } else {
        let raw = 10.0 * (1.0 / mse).log10();
        raw.min(f64::from(MAX_FINITE_PSNR_DB)) as f32
    };

    let ssim = compute_windowed_ssim(
        reference.width as usize,
        reference.height as usize,
        &ref_lum,
        &cand_lum,
    );
    let perceptual_edge_err = compute_perceptual_edge_err(
        reference.width as usize,
        reference.height as usize,
        &ref_lab,
        &cand_lab,
    );
    let outlier_pixel_pct = (outlier_pixels as f64 / pixel_count as f64 * 100.0) as f32;

    let metrics = RenderDiffMetrics {
        mae,
        rmse,
        max_channel_delta,
        psnr_db,
        ssim,
        perceptual_edge_err,
        outlier_pixel_pct,
        nan_or_inf_count,
    };

    let mut failure_reasons = Vec::new();
    if nan_or_inf_count > 0 {
        failure_reasons.push(format!(
            "HDR candidate contains {nan_or_inf_count} non-finite pixel(s)"
        ));
    }
    if psnr_db < threshold.min_psnr_db {
        failure_reasons.push(format!(
            "PSNR {psnr_db:.2} dB below minimum {:.2} dB",
            threshold.min_psnr_db
        ));
    }
    if ssim < threshold.min_ssim {
        failure_reasons.push(format!(
            "SSIM {ssim:.4} below minimum {:.4}",
            threshold.min_ssim
        ));
    }
    if perceptual_edge_err > threshold.max_perceptual_err {
        failure_reasons.push(format!(
            "perceptual edge error {perceptual_edge_err:.4} exceeds maximum {:.4}",
            threshold.max_perceptual_err
        ));
    }
    if outlier_pixel_pct > threshold.max_outlier_pixel_pct {
        failure_reasons.push(format!(
            "outlier pixels {outlier_pixel_pct:.2}% exceed maximum {:.2}% (delta > {})",
            threshold.max_outlier_pixel_pct, threshold.outlier_channel_delta
        ));
    }

    Ok(RenderDiffReport {
        scene_name: scene.to_owned(),
        passed: failure_reasons.is_empty(),
        metrics,
        failure_reasons,
        frame_hash_ref: fnv1a_frame_hash(reference),
        frame_hash_cand: fnv1a_frame_hash(candidate),
    })
}

/// Emit a PNG heatmap visualizing per-pixel color, channel, and spatial-edge error
/// across a dark-blue -> yellow -> magenta ramp.
pub fn render_diff_heatmap_png(
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
) -> Result<Vec<u8>, DiffRenderError> {
    validate_matching_frames(reference, candidate)?;
    let width = reference.width as usize;
    let height = reference.height as usize;
    let count = reference.pixels.len();

    let mut ref_lab = Vec::with_capacity(count);
    let mut cand_lab = Vec::with_capacity(count);
    for (rp, cp) in reference.pixels.iter().zip(&candidate.pixels) {
        ref_lab.push(srgb_to_oklab([
            f32::from(rp[0]) / 255.0,
            f32::from(rp[1]) / 255.0,
            f32::from(rp[2]) / 255.0,
        ]));
        cand_lab.push(srgb_to_oklab([
            f32::from(cp[0]) / 255.0,
            f32::from(cp[1]) / 255.0,
            f32::from(cp[2]) / 255.0,
        ]));
    }

    let mut out_pixels = Vec::with_capacity(count);
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let rp = reference.pixels[idx];
            let cp = candidate.pixels[idx];
            let max_delta = (0..4).map(|ch| rp[ch].abs_diff(cp[ch])).max().unwrap_or(0);
            let ch_err = f32::from(max_delta) / 64.0;
            let color_err = oklab_delta_e(ref_lab[idx], cand_lab[idx]) * 2.5;
            let g_ref = sobel_lightness_magnitude(width, height, &ref_lab, x, y);
            let g_cand = sobel_lightness_magnitude(width, height, &cand_lab, x, y);
            let edge_err = (g_ref - g_cand).abs() * 2.0;

            let severity = ch_err.max(color_err).max(edge_err).clamp(0.0, 1.0);
            out_pixels.push(heatmap_ramp(severity));
        }
    }

    let frame = RgbaFrame::new(reference.width, reference.height, out_pixels)?;
    encode_frame_png(&frame)
}

fn validate_matching_frames(
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
) -> Result<(), DiffRenderError> {
    reference.validate()?;
    candidate.validate()?;
    if reference.width != candidate.width || reference.height != candidate.height {
        return Err(DiffRenderError::DimensionMismatch {
            expected_width: reference.width,
            expected_height: reference.height,
            actual_width: candidate.width,
            actual_height: candidate.height,
        });
    }
    Ok(())
}

#[inline]
fn rec709_luma(rgb: [f32; 3]) -> f64 {
    0.2126 * f64::from(rgb[0]) + 0.7152 * f64::from(rgb[1]) + 0.0722 * f64::from(rgb[2])
}

fn compute_windowed_ssim(width: usize, height: usize, ref_lum: &[f64], cand_lum: &[f64]) -> f32 {
    let win = 8.min(width).min(height).max(1);
    let win_area = (win * win) as f64;
    let steps_x = width - win + 1;
    let steps_y = height - win + 1;
    let mut sum_ssim = 0.0_f64;

    for wy in 0..steps_y {
        for wx in 0..steps_x {
            let mut sum_x = 0.0_f64;
            let mut sum_y = 0.0_f64;
            let mut sum_x2 = 0.0_f64;
            let mut sum_y2 = 0.0_f64;
            let mut sum_xy = 0.0_f64;

            for dy in 0..win {
                let row = (wy + dy) * width;
                for dx in 0..win {
                    let idx = row + wx + dx;
                    let x = ref_lum[idx];
                    let y = cand_lum[idx];
                    sum_x += x;
                    sum_y += y;
                    sum_x2 += x * x;
                    sum_y2 += y * y;
                    sum_xy += x * y;
                }
            }

            let mu_x = sum_x / win_area;
            let mu_y = sum_y / win_area;
            let var_x = (sum_x2 / win_area - mu_x * mu_x).max(0.0);
            let var_y = (sum_y2 / win_area - mu_y * mu_y).max(0.0);
            let cov_xy = sum_xy / win_area - mu_x * mu_y;

            let numerator = (2.0 * mu_x * mu_y + SSIM_C1) * (2.0 * cov_xy + SSIM_C2);
            let denominator = (mu_x * mu_x + mu_y * mu_y + SSIM_C1) * (var_x + var_y + SSIM_C2);
            let window_ssim = if denominator > 0.0 {
                numerator / denominator
            } else {
                1.0
            };
            sum_ssim += window_ssim;
        }
    }

    let windows = (steps_x * steps_y) as f64;
    (sum_ssim / windows).clamp(-1.0, 1.0) as f32
}

fn compute_perceptual_edge_err(
    width: usize,
    height: usize,
    ref_lab: &[[f32; 3]],
    cand_lab: &[[f32; 3]],
) -> f32 {
    let mut sum = 0.0_f64;
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let color_err = oklab_delta_e(ref_lab[idx], cand_lab[idx]);
            let g_ref = sobel_lightness_magnitude(width, height, ref_lab, x, y);
            let g_cand = sobel_lightness_magnitude(width, height, cand_lab, x, y);
            let edge_err = (g_ref - g_cand).abs();
            sum += f64::from(0.65 * color_err + 0.35 * edge_err);
        }
    }
    (sum / (width * height) as f64) as f32
}

fn sobel_lightness_magnitude(
    width: usize,
    height: usize,
    lab: &[[f32; 3]],
    x: usize,
    y: usize,
) -> f32 {
    let sample = |sx: isize, sy: isize| -> f32 {
        let cx = sx.clamp(0, width as isize - 1) as usize;
        let cy = sy.clamp(0, height as isize - 1) as usize;
        lab[cy * width + cx][0]
    };

    let ix = x as isize;
    let iy = y as isize;
    let tl = sample(ix - 1, iy - 1);
    let tc = sample(ix, iy - 1);
    let tr = sample(ix + 1, iy - 1);
    let ml = sample(ix - 1, iy);
    let mr = sample(ix + 1, iy);
    let bl = sample(ix - 1, iy + 1);
    let bc = sample(ix, iy + 1);
    let br = sample(ix + 1, iy + 1);

    let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
    (gx * gx + gy * gy).sqrt() * 0.25
}

/// Map normalized error `t` in `[0.0, 1.0]` across dark-blue -> yellow -> magenta.
fn heatmap_ramp(t: f32) -> [u8; 4] {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let c0 = [12.0_f32, 20.0, 68.0];
    let c1 = [250.0_f32, 224.0, 52.0];
    let c2 = [255.0_f32, 24.0, 180.0];
    let (a, b, local) = if t < 0.5 {
        (c0, c1, t * 2.0)
    } else {
        (c1, c2, (t - 0.5) * 2.0)
    };
    let lerp = |u: f32, v: f32| -> u8 { (u + (v - u) * local).clamp(0.0, 255.0).round() as u8 };
    [lerp(a[0], b[0]), lerp(a[1], b[1]), lerp(a[2], b[2]), 255]
}
