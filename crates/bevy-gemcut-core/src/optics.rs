//! Mineral optical profiles, dielectric Fresnel/TIR physics, Cauchy dispersion,
//! Beer-Lambert absorption, and deterministic CPU spectral raytracing.

use serde::{Deserialize, Serialize};

use crate::geometry::{GemMesh, GemVec3Ext, Vec3};

/// Fraunhofer C line wavelength in micrometers (red).
pub const FRAUNHOFER_C_UM: f64 = 0.6563;
/// Fraunhofer D line wavelength in micrometers (sodium yellow reference).
pub const FRAUNHOFER_D_UM: f64 = 0.5893;
/// Fraunhofer F line wavelength in micrometers (blue).
pub const FRAUNHOFER_F_UM: f64 = 0.4861;

/// Maximum ray bounce depth permitted by the reference spectral raytracer.
pub const MAX_RAY_BOUNCES: usize = 16;
/// Maximum primary ray grid resolution per axis permitted by the reference raytracer.
pub const MAX_RAYTRACE_GRID_RES: usize = 256;
/// Maximum stratified spectral wavelength samples permitted by the reference raytracer.
pub const MAX_SPECTRAL_SAMPLES: usize = 64;

/// Identifiers for the twelve built-in real mineral optical profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MineralKind {
    Diamond,
    Corundum,
    Quartz,
    Emerald,
    Garnet,
    Zircon,
    Sphene,
    Moissanite,
    Yag,
    CubicZirconia,
    Tourmaline,
    Tanzanite,
}

/// Complete optical and physical specification of a faceted gemstone mineral.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MineralProfile {
    pub kind: MineralKind,
    pub name: &'static str,
    /// Reference refractive index at the Fraunhofer D line (`589.3 nm`).
    pub refractive_index: f64,
    /// Classical gemological dispersion `n(F) - n(C)`.
    pub dispersion: f64,
    /// Cauchy constant `B0` in `n(lambda_um) = B0 + B1 / lambda_um^2`.
    pub cauchy_b0: f64,
    /// Cauchy constant `B1` in `n(lambda_um) = B0 + B1 / lambda_um^2`.
    pub cauchy_b1: f64,
    /// Specific gravity (grams per cubic centimeter).
    pub specific_gravity: f64,
    /// Beer-Lambert linear absorption coefficients `[R, G, B]` in `mm^-1`.
    pub absorption_rgb: [f64; 3],
    /// Magnitude of birefringence (`0.0` for isotropic materials).
    pub birefringence: f64,
    /// Directional pleochroism tint multipliers `[X, Y, Z]` (normalized RGB strength).
    pub pleochroism_rgb: [[f64; 3]; 3],
}

impl MineralProfile {
    /// Constructs a calibrated isotropic Cauchy profile matching `ri_d` and
    /// `dispersion_fc = n(F) - n(C)`.
    #[must_use]
    pub fn calibrated(
        kind: MineralKind,
        name: &'static str,
        ri_d: f64,
        dispersion_fc: f64,
        specific_gravity: f64,
        absorption_rgb: [f64; 3],
    ) -> Self {
        let inv_f2 = 1.0 / (FRAUNHOFER_F_UM * FRAUNHOFER_F_UM);
        let inv_c2 = 1.0 / (FRAUNHOFER_C_UM * FRAUNHOFER_C_UM);
        let inv_d2 = 1.0 / (FRAUNHOFER_D_UM * FRAUNHOFER_D_UM);
        let safe_ri = if ri_d.is_finite() { ri_d.max(1.0) } else { 1.0 };
        let safe_disp = if dispersion_fc.is_finite() {
            dispersion_fc.max(0.0)
        } else {
            0.0
        };
        let b1 = safe_disp / (inv_f2 - inv_c2);
        let b0 = safe_ri - b1 * inv_d2;
        Self {
            kind,
            name,
            refractive_index: safe_ri,
            dispersion: safe_disp,
            cauchy_b0: b0,
            cauchy_b1: b1,
            specific_gravity,
            absorption_rgb,
            birefringence: 0.0,
            pleochroism_rgb: [[1.0, 1.0, 1.0]; 3],
        }
    }

    /// Attaches birefringence magnitude and directional pleochroism multipliers.
    #[must_use]
    pub fn with_anisotropy(mut self, birefringence: f64, pleochroism_rgb: [[f64; 3]; 3]) -> Self {
        self.birefringence = birefringence.max(0.0);
        self.pleochroism_rgb = pleochroism_rgb;
        self
    }

    /// Evaluates the Cauchy refractive index at wavelength `lambda_um` (clamped to `[0.35, 1.0]`).
    #[must_use]
    pub fn ri_at_wavelength(&self, lambda_um: f64) -> f64 {
        let l = if lambda_um.is_finite() {
            lambda_um.clamp(0.35, 1.0)
        } else {
            FRAUNHOFER_D_UM
        };
        let b0 = if self.cauchy_b0.is_finite() {
            self.cauchy_b0
        } else {
            1.0
        };
        let b1 = if self.cauchy_b1.is_finite() {
            self.cauchy_b1.max(0.0)
        } else {
            0.0
        };
        let n = b0 + b1 / (l * l);
        if n.is_finite() { n.max(1.0) } else { 1.0 }
    }

    /// Computes the gem-to-air critical angle in radians at the Fraunhofer D line.
    #[must_use]
    pub fn critical_angle_rad(&self) -> f64 {
        critical_angle_rad(self.refractive_index, 1.0)
    }

    /// Looks up a built-in mineral profile by enum variant.
    #[must_use]
    pub fn from_kind(kind: MineralKind) -> Self {
        match kind {
            MineralKind::Diamond => Self::calibrated(
                MineralKind::Diamond,
                "Diamond",
                2.417,
                0.044,
                3.52,
                [0.002, 0.002, 0.002],
            ),
            MineralKind::Corundum => Self::calibrated(
                MineralKind::Corundum,
                "Corundum",
                1.762,
                0.018,
                4.00,
                [0.08, 0.05, 0.01],
            )
            .with_anisotropy(
                0.008,
                [[0.92, 0.94, 1.0], [0.86, 0.90, 1.0], [0.96, 0.96, 1.0]],
            ),
            MineralKind::Quartz => Self::calibrated(
                MineralKind::Quartz,
                "Quartz",
                1.544,
                0.013,
                2.65,
                [0.005, 0.005, 0.005],
            )
            .with_anisotropy(0.009, [[1.0, 1.0, 1.0]; 3]),
            MineralKind::Emerald => Self::calibrated(
                MineralKind::Emerald,
                "Emerald",
                1.577,
                0.014,
                2.72,
                [0.18, 0.02, 0.14],
            )
            .with_anisotropy(
                0.006,
                [[0.75, 1.0, 0.85], [0.65, 1.0, 0.92], [0.80, 0.98, 0.80]],
            ),
            MineralKind::Garnet => Self::calibrated(
                MineralKind::Garnet,
                "Garnet",
                1.770,
                0.022,
                3.95,
                [0.03, 0.24, 0.28],
            ),
            MineralKind::Zircon => Self::calibrated(
                MineralKind::Zircon,
                "Zircon",
                1.925,
                0.039,
                4.65,
                [0.02, 0.02, 0.03],
            )
            .with_anisotropy(
                0.059,
                [[0.96, 0.98, 1.0], [1.0, 0.98, 0.94], [0.97, 0.97, 1.0]],
            ),
            MineralKind::Sphene => Self::calibrated(
                MineralKind::Sphene,
                "Sphene",
                1.900,
                0.051,
                3.52,
                [0.04, 0.02, 0.10],
            )
            .with_anisotropy(
                0.130,
                [[1.0, 0.95, 0.72], [0.82, 0.96, 0.65], [0.98, 0.88, 0.68]],
            ),
            MineralKind::Moissanite => Self::calibrated(
                MineralKind::Moissanite,
                "Moissanite",
                2.650,
                0.104,
                3.22,
                [0.003, 0.003, 0.004],
            )
            .with_anisotropy(
                0.043,
                [[0.98, 0.99, 1.0], [1.0, 0.99, 0.96], [0.99, 1.0, 0.98]],
            ),
            MineralKind::Yag => Self::calibrated(
                MineralKind::Yag,
                "YAG",
                1.830,
                0.028,
                4.55,
                [0.004, 0.004, 0.004],
            ),
            MineralKind::CubicZirconia => Self::calibrated(
                MineralKind::CubicZirconia,
                "Cubic Zirconia",
                2.150,
                0.060,
                5.80,
                [0.003, 0.003, 0.003],
            ),
            MineralKind::Tourmaline => Self::calibrated(
                MineralKind::Tourmaline,
                "Tourmaline",
                1.624,
                0.017,
                3.06,
                [0.14, 0.03, 0.10],
            )
            .with_anisotropy(
                0.020,
                [[0.72, 0.98, 0.86], [0.64, 0.86, 0.92], [0.82, 0.96, 0.78]],
            ),
            MineralKind::Tanzanite => Self::calibrated(
                MineralKind::Tanzanite,
                "Tanzanite",
                1.692,
                0.021,
                3.35,
                [0.11, 0.10, 0.02],
            )
            .with_anisotropy(
                0.009,
                [[0.70, 0.76, 1.0], [0.82, 0.68, 0.98], [0.92, 0.66, 0.78]],
            ),
        }
    }
}

/// Returns all twelve built-in real mineral optical profiles in canonical order.
#[must_use]
pub fn mineral_profiles() -> Vec<MineralProfile> {
    vec![
        MineralProfile::from_kind(MineralKind::Diamond),
        MineralProfile::from_kind(MineralKind::Corundum),
        MineralProfile::from_kind(MineralKind::Quartz),
        MineralProfile::from_kind(MineralKind::Emerald),
        MineralProfile::from_kind(MineralKind::Garnet),
        MineralProfile::from_kind(MineralKind::Zircon),
        MineralProfile::from_kind(MineralKind::Sphene),
        MineralProfile::from_kind(MineralKind::Moissanite),
        MineralProfile::from_kind(MineralKind::Yag),
        MineralProfile::from_kind(MineralKind::CubicZirconia),
        MineralProfile::from_kind(MineralKind::Tourmaline),
        MineralProfile::from_kind(MineralKind::Tanzanite),
    ]
}

/// Exact unpolarized dielectric Fresnel reflectance in `[0.0, 1.0]`.
///
/// Returns `1.0` when total internal reflection occurs.
#[must_use]
pub fn fresnel_unpolarized(cos_i: f64, n1: f64, n2: f64) -> f64 {
    if !cos_i.is_finite() || !n1.is_finite() || !n2.is_finite() {
        return 1.0;
    }
    let ci = cos_i.abs().clamp(0.0, 1.0);
    let safe_n1 = n1.max(1.0);
    let safe_n2 = n2.max(1.0);
    let eta = safe_n1 / safe_n2;
    let sin2_t = eta * eta * (1.0 - ci * ci);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin2_t).max(0.0).sqrt();
    let rs_denom = safe_n1 * ci + safe_n2 * ct;
    let rp_denom = safe_n1 * ct + safe_n2 * ci;
    if rs_denom <= 1.0e-15 || rp_denom <= 1.0e-15 {
        return 1.0;
    }
    let rs = (safe_n1 * ci - safe_n2 * ct) / rs_denom;
    let rp = (safe_n1 * ct - safe_n2 * ci) / rp_denom;
    (0.5 * (rs * rs + rp * rp)).clamp(0.0, 1.0)
}

/// Critical angle in radians for light passing from `n_high` to `n_low`.
#[must_use]
pub fn critical_angle_rad(n_high: f64, n_low: f64) -> f64 {
    if !n_high.is_finite() || !n_low.is_finite() {
        return 0.0;
    }
    let hi = n_high.max(1.0);
    let lo = n_low.max(0.0).min(hi);
    (lo / hi).clamp(0.0, 1.0).asin()
}

/// Beer-Lambert optical transmittance `exp(-coeff * path_len_mm)` in `[0.0, 1.0]`.
#[must_use]
pub fn beer_lambert_transmittance(absorption_coeff: f64, path_len_mm: f64) -> f64 {
    let c = if absorption_coeff.is_finite() {
        absorption_coeff.max(0.0)
    } else {
        0.0
    };
    let d = if path_len_mm.is_finite() {
        path_len_mm.max(0.0)
    } else {
        0.0
    };
    (-(c * d)).exp().clamp(0.0, 1.0)
}

fn refract_vec(incident: Vec3, normal: Vec3, eta: f64) -> Option<Vec3> {
    let cos_i = -incident.dot(normal);
    let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
    if k < 0.0 {
        return None;
    }
    Some((incident.scale(eta) + normal.scale(eta * cos_i - k.sqrt())).normalized())
}

/// Configuration for the deterministic CPU spectral raytracer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaytraceConfig {
    /// Grid resolution across the stone's horizontal footprint (`grid_res * grid_res`).
    pub grid_res: usize,
    /// Maximum internal reflections (capped at [`MAX_RAY_BOUNCES`]).
    pub max_bounces: usize,
    /// Number of stratified spectral wavelength samples across `[0.42, 0.68] um`.
    pub spectral_samples: usize,
    /// Camera tilt angles in degrees used to measure scintillation contrast.
    pub tilt_angles_deg: Vec<f64>,
}

impl Default for RaytraceConfig {
    fn default() -> Self {
        Self {
            grid_res: 24,
            max_bounces: MAX_RAY_BOUNCES,
            spectral_samples: 5,
            tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
        }
    }
}

/// Quantitative optical performance summary returned by [`trace_gem_optics`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OpticalMetrics {
    /// Isotropic upper-hemisphere light return fraction in `[0.0, 1.0]`.
    pub iso_brightness: f64,
    /// Cosine-weighted upper-hemisphere light return fraction in `[0.0, 1.0]`.
    pub cos_brightness: f64,
    /// Spectral exit-angle dispersion metric (fire) in `[0.0, 1.0]`.
    pub fire: f64,
    /// Scintillation contrast across tilt angles and neighboring rays in `[0.0, 1.0]`.
    pub scintillation: f64,
    /// Fraction of incident energy leaking out the pavilion without returning in `[0.0, 1.0]`.
    pub windowing: f64,
    /// Total number of primary ray-wavelength evaluations performed.
    pub rays_traced: usize,
}

fn intersect_convex_enter(mesh: &GemMesh, origin: Vec3, dir: Vec3) -> Option<(f64, Vec3, usize)> {
    if !origin.x.is_finite()
        || !origin.y.is_finite()
        || !origin.z.is_finite()
        || !dir.x.is_finite()
        || !dir.y.is_finite()
        || !dir.z.is_finite()
    {
        return None;
    }
    let mut t_enter = f64::NEG_INFINITY;
    let mut t_exit = f64::INFINITY;
    let mut enter_normal = Vec3::new(0.0, 1.0, 0.0);
    let mut enter_plane_idx = 0usize;

    for (idx, plane) in mesh.planes.iter().enumerate() {
        let denom = plane.normal.dot(dir);
        let numer = plane.distance - plane.normal.dot(origin);
        if !denom.is_finite() || !numer.is_finite() {
            return None;
        }
        if denom.abs() < 1.0e-12 {
            if numer < -1.0e-9 {
                return None;
            }
            continue;
        }
        let t = numer / denom;
        if !t.is_finite() {
            return None;
        }
        if denom < 0.0 {
            if t > t_enter {
                t_enter = t;
                enter_normal = plane.normal;
                enter_plane_idx = idx;
            }
        } else if t < t_exit {
            t_exit = t;
        }
        if t_enter > t_exit + 1.0e-9 {
            return None;
        }
    }

    if t_exit < 0.0 {
        return None;
    }
    let t_hit = t_enter.max(0.0);
    Some((t_hit, enter_normal, enter_plane_idx))
}

fn intersect_convex_exit(mesh: &GemMesh, origin: Vec3, dir: Vec3) -> Option<(f64, Vec3)> {
    if !origin.x.is_finite()
        || !origin.y.is_finite()
        || !origin.z.is_finite()
        || !dir.x.is_finite()
        || !dir.y.is_finite()
        || !dir.z.is_finite()
    {
        return None;
    }
    let mut best_t = f64::INFINITY;
    let mut best_normal = None;
    for plane in &mesh.planes {
        let denom = plane.normal.dot(dir);
        if !denom.is_finite() || denom <= 1.0e-12 {
            continue;
        }
        let t = (plane.distance - plane.normal.dot(origin)) / denom;
        if t.is_finite() && t >= -1.0e-9 && t < best_t {
            best_t = t.max(0.0);
            best_normal = Some(plane.normal);
        }
    }
    best_normal.map(|n| (best_t, n))
}

#[derive(Debug, Clone, Copy)]
struct RayOutcome {
    upper_return: f64,
    cos_return: f64,
    lower_leak: f64,
    weighted_exit_dir: Vec3,
    exit_weight: f64,
}

fn trace_single_wavelength(
    mesh: &GemMesh,
    profile: &MineralProfile,
    origin: Vec3,
    dir: Vec3,
    lambda_um: f64,
    max_bounces: usize,
) -> Option<RayOutcome> {
    let (t_hit, enter_normal, _plane_idx) = intersect_convex_enter(mesh, origin, dir)?;
    let n_gem = profile.ri_at_wavelength(lambda_um);
    let hit_pos = origin + dir.scale(t_hit);

    let cos_i = (-dir.dot(enter_normal)).clamp(0.0, 1.0);
    let r_entry = fresnel_unpolarized(cos_i, 1.0, n_gem);
    let refl_entry = dir.reflect(enter_normal).normalized();

    let mut upper_return = 0.0;
    let mut cos_return = 0.0;
    let mut lower_leak = 0.0;
    let mut weighted_exit_dir = Vec3::default();
    let mut exit_weight = 0.0;

    if refl_entry.y > 0.0 {
        upper_return += r_entry;
        cos_return += r_entry * refl_entry.y;
    }

    let Some(mut curr_dir) = refract_vec(dir, enter_normal, 1.0 / n_gem) else {
        return Some(RayOutcome {
            upper_return,
            cos_return,
            lower_leak,
            weighted_exit_dir,
            exit_weight,
        });
    };
    let mut curr_pos = hit_pos;
    let mut throughput = 1.0 - r_entry;

    let abs_mean =
        (profile.absorption_rgb[0] + profile.absorption_rgb[1] + profile.absorption_rgb[2]) / 3.0;
    let bounces = max_bounces.clamp(1, MAX_RAY_BOUNCES);

    for _ in 0..bounces {
        if throughput < 1.0e-3 {
            break;
        }
        let Some((seg_len, exit_normal)) = intersect_convex_exit(mesh, curr_pos, curr_dir) else {
            break;
        };
        throughput *= beer_lambert_transmittance(abs_mean, seg_len);
        curr_pos += curr_dir.scale(seg_len);

        let cos_exit = curr_dir.dot(exit_normal).clamp(0.0, 1.0);
        let r_exit = fresnel_unpolarized(cos_exit, n_gem, 1.0);
        let inward_normal = -exit_normal;

        if r_exit >= 1.0 - 1.0e-12 {
            curr_dir = curr_dir.reflect(inward_normal).normalized();
            continue;
        }

        let transmitted = throughput * (1.0 - r_exit);
        if let Some(d_out) = refract_vec(curr_dir, inward_normal, n_gem) {
            if d_out.y > 0.0 {
                upper_return += transmitted;
                cos_return += transmitted * d_out.y;
                weighted_exit_dir += d_out.scale(transmitted);
                exit_weight += transmitted;
            } else {
                lower_leak += transmitted;
            }
        }

        throughput *= r_exit;
        curr_dir = curr_dir.reflect(inward_normal).normalized();
    }

    Some(RayOutcome {
        upper_return,
        cos_return,
        lower_leak,
        weighted_exit_dir,
        exit_weight,
    })
}

/// Evaluates ISO brightness, COS brightness, fire, scintillation, and windowing
/// using deterministic analytic convex half-space spectral raytracing.
#[must_use]
pub fn trace_gem_optics(
    mesh: &GemMesh,
    profile: &MineralProfile,
    config: &RaytraceConfig,
) -> OpticalMetrics {
    let grid = config.grid_res.clamp(4, MAX_RAYTRACE_GRID_RES);
    let spec_n = config.spectral_samples.clamp(2, MAX_SPECTRAL_SAMPLES);
    let max_bounces = config.max_bounces.clamp(1, MAX_RAY_BOUNCES);

    let radius = mesh.metrics.length_mm.max(mesh.metrics.width_mm) * 0.52;
    let start_y = mesh.metrics.height_mm + 2.0;

    let mut lambdas = Vec::with_capacity(spec_n);
    for s in 0..spec_n {
        let t = (s as f64 + 0.5) / spec_n as f64;
        lambdas.push(0.42 + t * (0.68 - 0.42));
    }

    let mut iso_sum = 0.0;
    let mut cos_sum = 0.0;
    let mut leak_sum = 0.0;
    let mut fire_sum = 0.0;
    let mut fire_count = 0usize;
    let mut ray_brightness_grid = Vec::with_capacity(grid * grid);
    let mut hit_rays = 0usize;
    let mut rays_traced = 0usize;

    let primary_dir = Vec3::new(0.0, -1.0, 0.0);
    for gz in 0..grid {
        let vz = ((gz as f64 + 0.5) / grid as f64) * 2.0 - 1.0;
        for gx in 0..grid {
            let vx = ((gx as f64 + 0.5) / grid as f64) * 2.0 - 1.0;
            let origin = Vec3::new(vx * radius, start_y, vz * radius);

            let mut blue_dir: Option<Vec3> = None;
            let mut red_dir: Option<Vec3> = None;
            let mut cell_iso = 0.0;
            let mut cell_cos = 0.0;
            let mut cell_leak = 0.0;
            let mut cell_hits = 0usize;

            for (si, &lambda_um) in lambdas.iter().enumerate() {
                if let Some(outcome) = trace_single_wavelength(
                    mesh,
                    profile,
                    origin,
                    primary_dir,
                    lambda_um,
                    max_bounces,
                ) {
                    rays_traced += 1;
                    cell_iso += outcome.upper_return;
                    cell_cos += outcome.cos_return;
                    cell_leak += outcome.lower_leak;
                    cell_hits += 1;
                    if outcome.exit_weight > 1.0e-5 {
                        let exit_dir = outcome.weighted_exit_dir.normalized();
                        if si == 0 {
                            blue_dir = Some(exit_dir);
                        } else if si + 1 == spec_n {
                            red_dir = Some(exit_dir);
                        }
                    }
                }
            }

            if cell_hits > 0 {
                let inv = 1.0 / cell_hits as f64;
                let ray_iso = (cell_iso * inv).clamp(0.0, 1.0);
                iso_sum += ray_iso;
                cos_sum += (cell_cos * inv).clamp(0.0, 1.0);
                leak_sum += (cell_leak * inv).clamp(0.0, 1.0);
                ray_brightness_grid.push(ray_iso);
                hit_rays += 1;

                if let (Some(bd), Some(rd)) = (blue_dir, red_dir) {
                    let sep = (1.0 - bd.dot(rd).clamp(-1.0, 1.0)).sqrt();
                    // Scale angular spread into a perceptually readable [0, 1] index.
                    fire_sum += (sep * 2.5).clamp(0.0, 1.0);
                    fire_count += 1;
                }
            }
        }
    }

    // Integrate true tilt-dependent brightness, windowing, and scintillation
    // across the upper hemisphere of incident light directions.
    let mut tilt_means = Vec::new();
    let tilt_list = if config.tilt_angles_deg.is_empty() {
        vec![0.0, 8.0, 16.0, 24.0]
    } else {
        config.tilt_angles_deg.clone()
    };
    let tilt_grid = (grid / 2).max(8);
    let mut hemi_iso_sum = iso_sum;
    let mut hemi_cos_sum = cos_sum;
    let mut hemi_leak_sum = leak_sum;
    let mut hemi_hits = hit_rays;

    for &tilt_deg in &tilt_list {
        let rad = tilt_deg.to_radians();
        let az_steps = if tilt_deg.abs() < 1.0e-3 {
            1usize
        } else {
            4usize
        };
        let mut t_sum = 0.0;
        let mut t_hits = 0usize;
        for az in 0..az_steps {
            let phi = (az as f64 / az_steps as f64) * std::f64::consts::TAU;
            let dir =
                Vec3::new(rad.sin() * phi.cos(), -rad.cos(), rad.sin() * phi.sin()).normalized();
            for gz in 0..tilt_grid {
                let vz = ((gz as f64 + 0.5) / tilt_grid as f64) * 2.0 - 1.0;
                for gx in 0..tilt_grid {
                    let vx = ((gx as f64 + 0.5) / tilt_grid as f64) * 2.0 - 1.0;
                    let target = Vec3::new(vx * radius, 0.0, vz * radius);
                    let origin = target - dir.scale(start_y);
                    if let Some(outcome) = trace_single_wavelength(
                        mesh,
                        profile,
                        origin,
                        dir,
                        FRAUNHOFER_D_UM,
                        max_bounces,
                    ) {
                        rays_traced += 1;
                        let r_iso = outcome.upper_return.clamp(0.0, 1.0);
                        let r_cos = outcome.cos_return.clamp(0.0, 1.0);
                        let r_leak = outcome.lower_leak.clamp(0.0, 1.0);
                        t_sum += r_iso;
                        t_hits += 1;
                        hemi_iso_sum += r_iso;
                        hemi_cos_sum += r_cos;
                        hemi_leak_sum += r_leak;
                        hemi_hits += 1;
                    }
                }
            }
        }
        if t_hits > 0 {
            tilt_means.push(t_sum / t_hits as f64);
        }
    }

    let iso_brightness = if hemi_hits > 0 {
        (hemi_iso_sum / hemi_hits as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cos_brightness = if hemi_hits > 0 {
        (hemi_cos_sum / hemi_hits as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let windowing = if hemi_hits > 0 {
        (hemi_leak_sum / hemi_hits as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fire = if fire_count > 0 {
        (fire_sum / fire_count as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let head_on_mean = if hit_rays > 0 {
        iso_sum / hit_rays as f64
    } else {
        0.0
    };
    let spatial_var = if ray_brightness_grid.len() > 1 {
        let var = ray_brightness_grid
            .iter()
            .map(|&v| (v - head_on_mean) * (v - head_on_mean))
            .sum::<f64>()
            / ray_brightness_grid.len() as f64;
        var.sqrt()
    } else {
        0.0
    };
    let tilt_spread = if tilt_means.len() > 1 {
        let min_t = tilt_means.iter().copied().fold(f64::INFINITY, f64::min);
        let max_t = tilt_means.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (max_t - min_t).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let scintillation = (spatial_var * 1.4 + tilt_spread * 0.8).clamp(0.0, 1.0);

    OpticalMetrics {
        iso_brightness,
        cos_brightness,
        fire,
        scintillation,
        windowing,
        rays_traced,
    }
}
