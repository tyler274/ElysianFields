//! Bounded formal-verification reference models and zero-escape Kani harnesses
//! for `avian-avbd-cloth`.
//!
//! Every `#[kani::proof]` harness constructs its bounded symbolic domain via
//! explicit clamping and integer-to-float scaling rather than assumption
//! predicates, ensuring zero proof escapes and fast bounded model checking.
//!
//! Proved invariants:
//! 1. AVBD 3x3 SPD vertex-block solve finiteness and infinity-norm boundedness
//!    under extreme stiffness ratios (`1e2` to `1e7`).
//! 2. AVBD Newton step displacement clamp finiteness and bound enforcement.
//! 3. OGC capsule contact non-penetration (post-projection radius >= offset shell)
//!    and projection idempotency.
//! 4. Skindentation trough (`<= 0.0`) and adjacent bulge (`>= 0.0`) finite bounds
//!    with disjoint support.
//! 5. 120 Hz implicit Euler harmonic jiggle energy monotonicity (rest energy never
//!    increases beyond IEEE-754 rounding slack).

/// Number of `#[kani::proof]` harnesses declared in this module.
pub const AVIAN_AVBD_KANI_HARNESS_COUNT: usize = 5;

/// Minimum diagonal regularization floor matching `avbd.rs`.
pub const AVBD_MIN_HESSIAN_DIAG: f64 = 1e-12;

/// Minimum determinant guard matching `avbd.rs`.
pub const AVBD_MIN_DETERMINANT: f64 = 1e-24;

/// Fixed 120 Hz timestep (seconds) matching [`crate::DEFAULT_FIXED_DT`].
pub const JIGGLE_FIXED_DT_F64: f64 = 1.0 / 120.0;

/// Discrete stiffness decade table spanning compliant cloth (`1e2`) to
/// inextensible straps (`1e7`).
pub const STIFFNESS_DECADES: [f64; 6] = [1.0e2, 1.0e3, 1.0e4, 1.0e5, 1.0e6, 1.0e7];

/// Signed skindentation sample separating inward trough and outward bulge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkindentationSignedSample {
    /// Signed inward displacement under the strap (`<= 0.0`, meters).
    pub trough_signed: f32,
    /// Non-negative trough magnitude (`>= 0.0`, meters).
    pub trough_depth: f32,
    /// Non-negative flanking flesh bulge displacement (`>= 0.0`, meters).
    pub bulge: f32,
    /// Combined signed surface displacement (`trough_signed + bulge`, meters).
    pub net_signed: f32,
}

/// Output of a single 1D implicit Euler damped harmonic oscillator step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImplicitOscillatorStep1d {
    /// Next position displacement relative to rest.
    pub next_x: f64,
    /// Next linear velocity.
    pub next_v: f64,
    /// Linear system determinant (`1 + h c / m + h^2 k / m`).
    pub det: f64,
    /// Total mechanical energy before the step.
    pub energy_before: f64,
    /// Total mechanical energy after the step.
    pub energy_after: f64,
    /// Exact non-negative dissipation identity
    /// `0.5 k (dx)^2 + 0.5 m (dv)^2 + c h (v')^2`.
    pub dissipation: f64,
}

/// Exact `f64` 3x3 symmetric positive-definite Cramer's-rule solver mirroring
/// `avbd::solve_3x3_spd`.
#[must_use]
pub fn avbd_solve_3x3_spd_f64(mut a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    for (i, row) in a.iter_mut().enumerate() {
        if row[i] < AVBD_MIN_HESSIAN_DIAG {
            row[i] = AVBD_MIN_HESSIAN_DIAG;
        }
    }

    let c00 = a[1][1] * a[2][2] - a[1][2] * a[2][1];
    let c01 = a[1][2] * a[2][0] - a[1][0] * a[2][2];
    let c02 = a[1][0] * a[2][1] - a[1][1] * a[2][0];
    let det = a[0][0] * c00 + a[0][1] * c01 + a[0][2] * c02;
    if !det.is_finite() || det.abs() < AVBD_MIN_DETERMINANT {
        return None;
    }

    let c11 = a[0][0] * a[2][2] - a[0][2] * a[2][0];
    let c12 = a[0][1] * a[2][0] - a[0][0] * a[2][1];
    let c22 = a[0][0] * a[1][1] - a[0][1] * a[1][0];

    let inv_det = 1.0 / det;
    let x0 = (c00 * b[0] + c01 * b[1] + c02 * b[2]) * inv_det;
    let x1 = (c01 * b[0] + c11 * b[1] + c12 * b[2]) * inv_det;
    let x2 = (c02 * b[0] + c12 * b[1] + c22 * b[2]) * inv_det;

    if x0.is_finite() && x1.is_finite() && x2.is_finite() {
        Some([x0, x1, x2])
    } else {
        None
    }
}

/// Computes the determinant of a regularized 3x3 matrix in `f64`.
#[must_use]
pub fn avbd_det_3x3_f64(mut a: [[f64; 3]; 3]) -> f64 {
    for (i, row) in a.iter_mut().enumerate() {
        if row[i] < AVBD_MIN_HESSIAN_DIAG {
            row[i] = AVBD_MIN_HESSIAN_DIAG;
        }
    }
    let c00 = a[1][1] * a[2][2] - a[1][2] * a[2][1];
    let c01 = a[1][2] * a[2][0] - a[1][0] * a[2][2];
    let c02 = a[1][0] * a[2][1] - a[1][1] * a[2][0];
    a[0][0] * c00 + a[0][1] * c01 + a[0][2] * c02
}

/// Clamps each component of a Newton step so no component exceeds `max_step`
/// and checks squared magnitude against `max_step * max_step` without calling
/// transcendental functions.
#[must_use]
pub fn avbd_clamp_newton_step_f64(delta: [f64; 3], max_step: f64) -> [f64; 3] {
    let cap = if max_step.is_finite() && max_step > 0.0 {
        max_step
    } else {
        1.0e-5
    };
    let mut out = [0.0_f64; 3];
    for (dst, &val) in out.iter_mut().zip(delta.iter()) {
        if val.is_finite() {
            *dst = val.clamp(-cap, cap);
        }
    }
    let norm_sq = out[0] * out[0] + out[1] * out[1] + out[2] * out[2];
    let cap_sq = cap * cap;
    if norm_sq > cap_sq && norm_sq.is_finite() {
        let inv_l1 = 1.0 / (out[0].abs() + out[1].abs() + out[2].abs());
        if inv_l1.is_finite() {
            let s = cap * inv_l1;
            out = [out[0] * s, out[1] * s, out[2] * s];
        } else {
            out = [0.0, 0.0, 0.0];
        }
    }
    out
}

/// Projects a radial distance from a capsule centerline onto or outside the
/// OGC offset shell `radius + offset + extra_offset`, matching
/// `ogc::OgcObstacle::Capsule::query_point` and `OgcSolver::project_penetration_free`.
///
/// Returns `(projected_radius, signed_distance_after)`.
#[must_use]
pub fn ogc_project_capsule_radius_f32(
    dist: f32,
    radius: f32,
    offset: f32,
    extra_offset: f32,
) -> (f32, f32) {
    let safe_dist = if dist.is_finite() { dist.max(0.0) } else { 0.0 };
    let safe_radius = if radius.is_finite() {
        radius.max(0.0)
    } else {
        0.0
    };
    let safe_offset = if offset.is_finite() {
        offset.max(0.0)
    } else {
        0.0
    };
    let safe_extra = if extra_offset.is_finite() {
        extra_offset.max(0.0)
    } else {
        0.0
    };
    let shell = safe_radius + safe_offset + safe_extra;
    let signed_before = safe_dist - shell;
    let mut projected = if signed_before < 0.0 {
        safe_dist + (-signed_before)
    } else {
        safe_dist
    };
    // Match the final non-penetration guard in `project_penetration_free`.
    let residual = projected - shell;
    if residual < 0.0 {
        projected += -residual;
    }
    if projected < shell {
        projected = shell;
    }
    let signed_after = (projected - shell).max(0.0);
    (projected, signed_after)
}

/// Evaluates the bounded skindentation trough and adjacent bulge profile from
/// clamped normalized kernel weights `cos_sq` (`cos^2(pi*u/2)`) and `sin_sq`
/// (`sin^2(pi*(u-1)/spread)`), matching `garter_strap.rs`.
#[must_use]
pub fn skindentation_profile_from_kernel(
    u_norm: f32,
    cos_sq: f32,
    sin_sq: f32,
    tension: f32,
    max_depth: f32,
    bulge_ratio: f32,
    spread: f32,
) -> SkindentationSignedSample {
    let u = if u_norm.is_finite() {
        u_norm.max(0.0)
    } else {
        0.0
    };
    let c2 = if cos_sq.is_finite() {
        cos_sq.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s2 = if sin_sq.is_finite() {
        sin_sq.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = if tension.is_finite() {
        tension.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let depth = if max_depth.is_finite() {
        max_depth.max(0.0)
    } else {
        0.0
    };
    let ratio = if bulge_ratio.is_finite() {
        bulge_ratio.max(0.0)
    } else {
        0.0
    };
    let sp = if spread.is_finite() {
        spread.max(0.25)
    } else {
        0.25
    };
    let bulge_amp = ratio / sp;

    let (trough_depth, bulge) = if u <= 1.0 {
        let raw = (c2 * t * depth).clamp(0.0, depth);
        (raw, 0.0)
    } else if u <= 1.0 + sp {
        let max_bulge = bulge_amp * depth;
        let raw = (bulge_amp * s2 * t * depth).clamp(0.0, max_bulge);
        (0.0, raw)
    } else {
        (0.0, 0.0)
    };
    let trough_signed = -trough_depth;
    let net_signed = trough_signed + bulge;
    SkindentationSignedSample {
        trough_signed,
        trough_depth,
        bulge,
        net_signed,
    }
}

/// Evaluates the exact mechanical energy of a 1D damped harmonic oscillator.
#[must_use]
pub fn oscillator_energy_1d_f64(x: f64, v: f64, stiffness: f64, mass: f64) -> f64 {
    0.5 * mass * v * v + 0.5 * stiffness * x * x
}

/// Advances a 1D harmonic oscillator by one implicit Euler step `h` with zero
/// external acceleration, mirroring `jiggle::implicit_oscillator_vec3`.
#[must_use]
pub fn implicit_euler_energy_step_f64(
    x: f64,
    v: f64,
    stiffness: f64,
    damping: f64,
    mass: f64,
    h: f64,
) -> ImplicitOscillatorStep1d {
    let k = stiffness.max(0.0);
    let c = damping.max(0.0);
    let m = mass.max(1.0e-5);
    let dt = h.max(1.0e-6);

    let inv_m = 1.0 / m;
    let a = 1.0 + dt * c * inv_m;
    let b = dt * k * inv_m;
    let det = a + dt * b;
    let inv_det = 1.0 / det;

    let next_x = (x * a + v * dt) * inv_det;
    let next_v = (v - x * b) * inv_det;

    let energy_before = oscillator_energy_1d_f64(x, v, k, m);
    let energy_after = oscillator_energy_1d_f64(next_x, next_v, k, m);
    let dx = next_x - x;
    let dv = next_v - v;
    let dissipation = 0.5 * k * dx * dx + 0.5 * m * dv * dv + c * dt * next_v * next_v;

    ImplicitOscillatorStep1d {
        next_x,
        next_v,
        det,
        energy_before,
        energy_after,
        dissipation,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn bounded_stiffness(decade_raw: u8, mantissa_raw: u8) -> f64 {
        let idx = (decade_raw as usize) % STIFFNESS_DECADES.len();
        let frac = 1.0 + f64::from(mantissa_raw) / 255.0;
        STIFFNESS_DECADES[idx] * frac
    }

    #[kani::proof]
    fn verify_avbd_3x3_spd_solve_finite_and_bounded() {
        let d0 = bounded_stiffness(kani::any(), kani::any());
        let d1 = bounded_stiffness(kani::any(), kani::any());
        let d2 = bounded_stiffness(kani::any(), kani::any());

        // Strictly diagonally dominant symmetric coupling (|off_diag| <= 0.125 * min).
        let c01_scale = f64::from(kani::any::<i8>()) / 1024.0;
        let c02_scale = f64::from(kani::any::<i8>()) / 1024.0;
        let c12_scale = f64::from(kani::any::<i8>()) / 1024.0;
        let c01 = c01_scale * d0.min(d1);
        let c02 = c02_scale * d0.min(d2);
        let c12 = c12_scale * d1.min(d2);

        let a = [[d0, c01, c02], [c01, d1, c12], [c02, c12, d2]];
        let rhs = [
            f64::from(kani::any::<i16>()) * 0.5,
            f64::from(kani::any::<i16>()) * 0.5,
            f64::from(kani::any::<i16>()) * 0.5,
        ];

        let det = avbd_det_3x3_f64(a);
        assert!(det.is_finite());
        assert!(det > 0.0);

        let sol = avbd_solve_3x3_spd_f64(a, rhs);
        assert!(sol.is_some());
        let x = sol.unwrap();
        assert!(x[0].is_finite() && x[1].is_finite() && x[2].is_finite());

        // Ahlberg-Nilson-Varah infinity-norm bound for strictly diagonally dominant systems.
        let m0 = d0 - (c01.abs() + c02.abs());
        let m1 = d1 - (c01.abs() + c12.abs());
        let m2 = d2 - (c02.abs() + c12.abs());
        let min_margin = m0.min(m1).min(m2);
        let rhs_inf = rhs[0].abs().max(rhs[1].abs()).max(rhs[2].abs());
        let bound = (rhs_inf / min_margin) * 1.01 + 1.0e-9;
        assert!(x[0].abs() <= bound);
        assert!(x[1].abs() <= bound);
        assert!(x[2].abs() <= bound);
    }

    #[kani::proof]
    fn verify_avbd_newton_step_clamp_bounded() {
        let dx = f64::from(kani::any::<i16>()) * 0.01;
        let dy = f64::from(kani::any::<i16>()) * 0.01;
        let dz = f64::from(kani::any::<i16>()) * 0.01;
        let max_step = 0.001 + f64::from(kani::any::<u16>()) * 0.0001;

        let clamped = avbd_clamp_newton_step_f64([dx, dy, dz], max_step);
        assert!(clamped[0].is_finite() && clamped[1].is_finite() && clamped[2].is_finite());
        assert!(clamped[0].abs() <= max_step);
        assert!(clamped[1].abs() <= max_step);
        assert!(clamped[2].abs() <= max_step);

        let norm_sq = clamped[0] * clamped[0] + clamped[1] * clamped[1] + clamped[2] * clamped[2];
        let cap_sq = max_step * max_step;
        assert!(norm_sq <= cap_sq * (1.0 + 1.0e-12) + 1.0e-18);
    }

    #[kani::proof]
    fn verify_ogc_capsule_non_penetration() {
        let dist = f32::from(kani::any::<u16>()) * 0.001;
        let radius = f32::from(kani::any::<u16>()) * 0.0005;
        let offset = f32::from(kani::any::<u8>()) * 0.0005;
        let extra = f32::from(kani::any::<u8>()) * 0.0005;
        let shell = radius + offset + extra;

        let (proj, signed_after) = ogc_project_capsule_radius_f32(dist, radius, offset, extra);
        assert!(proj.is_finite());
        assert!(signed_after.is_finite());
        assert!(proj >= shell);
        assert!(signed_after >= 0.0);

        // No spurious outward displacement when already clear of the shell.
        if dist >= shell {
            assert_eq!(proj, dist);
        }

        // Projection idempotency.
        let (proj2, signed_after2) = ogc_project_capsule_radius_f32(proj, radius, offset, extra);
        assert_eq!(proj2, proj);
        assert_eq!(signed_after2, signed_after);
    }

    #[kani::proof]
    fn verify_skindentation_trough_and_bulge_bounds() {
        let u_norm = f32::from(kani::any::<u16>()) * 0.0002;
        let cos_sq = f32::from(kani::any::<u8>()) / 255.0;
        let sin_sq = f32::from(kani::any::<u8>()) / 255.0;
        let tension = f32::from(kani::any::<u8>()) / 255.0;
        let max_depth = f32::from(kani::any::<u8>()) * 0.00005;
        let bulge_ratio = f32::from(kani::any::<u8>()) * 0.01;
        let spread = 0.25 + f32::from(kani::any::<u8>()) * 0.02;

        let sample = skindentation_profile_from_kernel(
            u_norm,
            cos_sq,
            sin_sq,
            tension,
            max_depth,
            bulge_ratio,
            spread,
        );

        assert!(sample.trough_signed.is_finite());
        assert!(sample.trough_depth.is_finite());
        assert!(sample.bulge.is_finite());
        assert!(sample.net_signed.is_finite());

        // Trough is non-positive signed displacement bounded by [-max_depth, 0.0].
        assert!(sample.trough_signed <= 0.0);
        assert!(sample.trough_signed >= -max_depth);
        assert!(sample.trough_depth >= 0.0);
        assert!(sample.trough_depth <= max_depth);

        // Bulge is non-negative and bounded by (bulge_ratio / spread) * max_depth.
        let bulge_cap = (bulge_ratio / spread) * max_depth;
        assert!(sample.bulge >= 0.0);
        assert!(sample.bulge <= bulge_cap);

        // Disjoint support between trough and bulge regions.
        assert!(!(sample.trough_depth > 0.0 && sample.bulge > 0.0));
        assert!(sample.net_signed >= -max_depth);
        assert!(sample.net_signed <= bulge_cap);

        if u_norm > 1.0 + spread {
            assert_eq!(sample.trough_signed, 0.0);
            assert_eq!(sample.bulge, 0.0);
        }
    }

    #[kani::proof]
    fn verify_jiggle_120hz_implicit_euler_energy_monotonicity() {
        let x = f64::from(kani::any::<i16>()) * 0.001;
        let v = f64::from(kani::any::<i16>()) * 0.001;
        let k = f64::from(kani::any::<u16>()) * 0.05;
        let c = f64::from(kani::any::<u16>()) * 0.005;
        let m = 0.01 + f64::from(kani::any::<u8>()) * 0.01;

        let step = implicit_euler_energy_step_f64(x, v, k, c, m, JIGGLE_FIXED_DT_F64);
        assert!(step.det.is_finite() && step.det >= 1.0);
        assert!(step.next_x.is_finite() && step.next_v.is_finite());
        assert!(step.energy_before.is_finite() && step.energy_before >= 0.0);
        assert!(step.energy_after.is_finite() && step.energy_after >= 0.0);
        assert!(step.dissipation.is_finite() && step.dissipation >= 0.0);

        let slack = 1.0e-9 * (step.energy_before + 1.0);
        assert!(step.energy_after <= step.energy_before + slack);
    }
}
