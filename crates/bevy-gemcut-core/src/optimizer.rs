//! Deterministic merit-function optimizer for crown and pavilion cutting angles.

use serde::{Deserialize, Serialize};

use crate::format::GemDesign;
use crate::geometry::{GemGeometryError, build_gem_mesh};
use crate::optics::{MineralProfile, OpticalMetrics, RaytraceConfig, trace_gem_optics};

/// Scalar weighting applied to [`OpticalMetrics`] during angle optimization.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeritWeights {
    pub iso_brightness: f64,
    pub cos_brightness: f64,
    pub fire: f64,
    pub scintillation: f64,
    pub window_penalty: f64,
}

impl Default for MeritWeights {
    fn default() -> Self {
        Self {
            iso_brightness: 0.40,
            cos_brightness: 0.25,
            fire: 0.20,
            scintillation: 0.15,
            window_penalty: 0.50,
        }
    }
}

/// Evaluates the weighted scalar optical merit score for `metrics`.
#[must_use]
pub fn compute_merit_score(metrics: &OpticalMetrics, weights: &MeritWeights) -> f64 {
    weights.iso_brightness * metrics.iso_brightness
        + weights.cos_brightness * metrics.cos_brightness
        + weights.fire * metrics.fire
        + weights.scintillation * metrics.scintillation
        - weights.window_penalty * metrics.windowing
}

/// Search bounds and raytracing parameters for [`optimize_crown_pavilion_angles`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptimizationConfig {
    /// Allowed crown angle delta range in degrees relative to the input design.
    pub crown_delta_range_deg: (f64, f64),
    /// Allowed pavilion angle delta range in degrees relative to the input design.
    pub pavilion_delta_range_deg: (f64, f64),
    /// Initial coordinate pattern-search step size in degrees.
    pub initial_step_deg: f64,
    /// Number of step-halving refinement iterations.
    pub iterations: usize,
    pub raytrace: RaytraceConfig,
    pub weights: MeritWeights,
}

impl Default for OptimizationConfig {
    fn default() -> Self {
        Self {
            crown_delta_range_deg: (-8.0, 8.0),
            pavilion_delta_range_deg: (-8.0, 8.0),
            initial_step_deg: 2.0,
            iterations: 4,
            raytrace: RaytraceConfig {
                grid_res: 12,
                max_bounces: 12,
                spectral_samples: 3,
                tilt_angles_deg: vec![0.0, 8.0],
            },
            weights: MeritWeights::default(),
        }
    }
}

/// Output produced by [`optimize_crown_pavilion_angles`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptimizationResult {
    pub design: GemDesign,
    pub initial_metrics: OpticalMetrics,
    pub final_metrics: OpticalMetrics,
    pub initial_score: f64,
    pub final_score: f64,
    pub crown_delta_deg: f64,
    pub pavilion_delta_deg: f64,
    pub evaluations: usize,
}

fn apply_angle_deltas(base: &GemDesign, crown_delta: f64, pavilion_delta: f64) -> GemDesign {
    let mut candidate = base.clone();
    for tier in &mut candidate.tiers {
        let abs_a = tier.angle_deg.abs();
        if abs_a < 1.0e-3 || abs_a >= 89.5 {
            continue;
        }
        let new_abs = if tier.angle_deg.is_sign_negative() {
            (abs_a + pavilion_delta).clamp(15.0, 75.0)
        } else {
            (abs_a + crown_delta).clamp(10.0, 70.0)
        };
        let old_sin = abs_a.to_radians().sin();
        let new_sin = new_abs.to_radians().sin();
        // Preserve radial meetpoint alignment at the girdle when tilting tiers.
        if old_sin > 1.0e-6 && new_sin > 1.0e-6 {
            tier.distance *= new_sin / old_sin;
        }
        tier.angle_deg = if tier.angle_deg.is_sign_negative() {
            -new_abs
        } else {
            new_abs
        };
    }
    candidate
}

/// Runs a deterministic coordinate pattern search over crown and pavilion angle offsets,
/// preserving radial girdle meetpoints and guaranteeing monotonic merit improvement.
pub fn optimize_crown_pavilion_angles(
    design: &GemDesign,
    profile: &MineralProfile,
    config: &OptimizationConfig,
) -> Result<OptimizationResult, GemGeometryError> {
    let initial_mesh = build_gem_mesh(design)?;
    let initial_metrics = trace_gem_optics(&initial_mesh, profile, &config.raytrace);
    let initial_score = compute_merit_score(&initial_metrics, &config.weights);

    let mut best_design = design.clone();
    let mut best_metrics = initial_metrics;
    let mut best_score = initial_score;
    let mut best_cd = 0.0_f64;
    let mut best_pd = 0.0_f64;
    let mut evaluations = 1usize;

    let mut step = config.initial_step_deg.max(0.25);
    let (cd_min, cd_max) = config.crown_delta_range_deg;
    let (pd_min, pd_max) = config.pavilion_delta_range_deg;

    let directions: [(f64, f64); 8] = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
    ];

    for _ in 0..config.iterations.max(1) {
        let mut improved = false;
        for &(dc, dp) in &directions {
            let cand_cd = (best_cd + dc * step).clamp(cd_min, cd_max);
            let cand_pd = (best_pd + dp * step).clamp(pd_min, pd_max);
            if (cand_cd - best_cd).abs() < 1.0e-9 && (cand_pd - best_pd).abs() < 1.0e-9 {
                continue;
            }
            let cand_design = apply_angle_deltas(design, cand_cd, cand_pd);
            let Ok(cand_mesh) = build_gem_mesh(&cand_design) else {
                continue;
            };
            if !cand_mesh.metrics.is_bounded || cand_mesh.metrics.volume_mm3 <= 1.0e-5 {
                continue;
            }
            let cand_metrics = trace_gem_optics(&cand_mesh, profile, &config.raytrace);
            let cand_score = compute_merit_score(&cand_metrics, &config.weights);
            evaluations += 1;

            if cand_score > best_score + 1.0e-9 {
                best_design = cand_design;
                best_metrics = cand_metrics;
                best_score = cand_score;
                best_cd = cand_cd;
                best_pd = cand_pd;
                improved = true;
            }
        }
        if !improved {
            step *= 0.5;
        }
    }

    Ok(OptimizationResult {
        design: best_design,
        initial_metrics,
        final_metrics: best_metrics,
        initial_score,
        final_score: best_score,
        crown_delta_deg: best_cd,
        pavilion_delta_deg: best_pd,
        evaluations,
    })
}
