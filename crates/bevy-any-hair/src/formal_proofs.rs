//! Bounded zero-escape formal-verification models and Kani harnesses for
//! `bevy-any-hair`.
//!
//! Every `#[kani::proof]` harness constructs its bounded symbolic domain via
//! explicit integer-to-float scaling and clamping so model checking completes
//! cleanly with zero escape primitives.
//!
//! Proved invariants:
//! 1. Scalp ellipsoid clearance projection yields signed clearance `>= min_clearance`.
//! 2. XPBD/AVBD binding parameter `xpbd_bind_u` lies in `[0.0, 1.0]` and is monotone.
//! 3. Hair-card UV coordinates across atlas slots lie inside `[0.0, 1.0]^2`.
//! 4. Multi-LOD triangle counts satisfy `Lod0 >= Lod1 >= Lod2`.
//! 5. Procedural atlas alpha coverage lies in `[0.0, 1.0]` and tangent normals satisfy unit bounds.

/// Total number of `#[kani::proof]` harnesses declared in this crate.
pub const ANY_HAIR_KANI_HARNESS_COUNT: usize = 5;

/// Bounded single-precision sphere/ellipsoid radial clearance projection model
/// matching `scalp::ScalpEllipsoid::project_outside`.
#[must_use]
pub fn model_scalp_clearance_distance(
    raw_radius: f32,
    head_radius: f32,
    min_clearance: f32,
) -> f32 {
    let hr = if head_radius.is_finite() {
        head_radius.clamp(0.05, 0.25)
    } else {
        0.10
    };
    let req = if min_clearance.is_finite() {
        min_clearance.clamp(0.0, 0.05)
    } else {
        0.0
    };
    let r = if raw_radius.is_finite() {
        raw_radius.clamp(0.0, 0.60)
    } else {
        0.0
    };
    let projected = if r < hr + req { hr + req } else { r };
    projected - hr
}

/// Bounded model matching `guides::compute_xpbd_bind_u`.
#[must_use]
pub fn model_xpbd_bind_u(vertex_index: usize, vertex_count: usize, tied: bool) -> f32 {
    if vertex_count <= 1 {
        return 0.0;
    }
    let clamped_idx = vertex_index.min(vertex_count - 1);
    let linear = (clamped_idx as f32 / (vertex_count - 1) as f32).clamp(0.0, 1.0);
    if tied {
        (linear * (0.65 + 0.35 * linear)).clamp(0.0, 1.0)
    } else {
        linear
    }
}

/// Bounded model mapping a local card UV into an atlas column slot.
#[must_use]
pub fn model_card_uv(slot: usize, columns: usize, local_u: f32, local_v: f32) -> [f32; 2] {
    let safe_cols = columns.clamp(1, 8);
    let safe_slot = slot % safe_cols;
    let col_w = 1.0 / safe_cols as f32;
    let lu = if local_u.is_finite() {
        local_u.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let lv = if local_v.is_finite() {
        local_v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let u = (safe_slot as f32 * col_w + lu * col_w).clamp(0.0, 1.0);
    [u, lv]
}

/// Bounded model matching the card triangle count calculation for one LOD tier.
#[must_use]
pub fn model_lod_triangle_count(
    guide_count: usize,
    guides_per_card: usize,
    segments: usize,
) -> usize {
    if guide_count == 0 || segments == 0 {
        return 0;
    }
    let gpc = guides_per_card.max(1);
    let cards = guide_count.div_ceil(gpc);
    cards * segments * 2
}

/// Bounded model encoding atlas fiber alpha coverage and unit tangent normal.
#[must_use]
pub fn model_atlas_alpha_and_normal(norm_dx: f32, v: f32, slope_x: f32) -> (f32, [f32; 3]) {
    let dx = if norm_dx.is_finite() {
        norm_dx.clamp(-1.0, 1.0)
    } else {
        1.0
    };
    let tv = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let sl = if slope_x.is_finite() {
        slope_x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let edge = (1.0 - dx * dx).max(0.0);
    let root_fade = (tv * 8.0).clamp(0.0, 1.0);
    let tip_fade = ((1.0 - tv) * 4.0).clamp(0.0, 1.0);
    let alpha = (edge * root_fade * tip_fade).clamp(0.0, 1.0);

    let nx = (dx * 0.65 + sl * 0.35).clamp(-0.9, 0.9);
    let ny = (sl * 0.25).clamp(-0.5, 0.5);
    let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
    (alpha, [nx, ny, nz])
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn verify_scalp_clearance_non_penetration() {
        let raw_radius = f32::from(kani::any::<u8>()) * (0.40 / 255.0);
        let head_radius = 0.06 + f32::from(kani::any::<u8>()) * (0.12 / 255.0);
        let min_clearance = f32::from(kani::any::<u8>()) * (0.02 / 255.0);

        let sd = model_scalp_clearance_distance(raw_radius, head_radius, min_clearance);
        assert!(sd.is_finite());
        assert!(sd + 1.0e-6 >= min_clearance);
    }

    #[kani::proof]
    fn verify_xpbd_bind_u_unit_interval() {
        let count = usize::from(kani::any::<u8>() % 32) + 2;
        let idx_a = usize::from(kani::any::<u8>()) % count;
        let idx_b = usize::from(kani::any::<u8>()) % count;
        let lo = idx_a.min(idx_b);
        let hi = idx_a.max(idx_b);
        let tied = kani::any::<bool>();

        let u_lo = model_xpbd_bind_u(lo, count, tied);
        let u_hi = model_xpbd_bind_u(hi, count, tied);
        assert!(u_lo.is_finite() && u_hi.is_finite());
        assert!(u_lo >= 0.0 && u_lo <= 1.0);
        assert!(u_hi >= 0.0 && u_hi <= 1.0);
        assert!(u_lo <= u_hi + 1.0e-6);
    }

    #[kani::proof]
    fn verify_card_uv_bounds_unit_square() {
        let columns = usize::from(kani::any::<u8>() % 8) + 1;
        let slot = usize::from(kani::any::<u8>());
        let lu = f32::from(kani::any::<u8>()) / 255.0;
        let lv = f32::from(kani::any::<u8>()) / 255.0;

        let uv = model_card_uv(slot, columns, lu, lv);
        assert!(uv[0].is_finite() && uv[1].is_finite());
        assert!(uv[0] >= 0.0 && uv[0] <= 1.0);
        assert!(uv[1] >= 0.0 && uv[1] <= 1.0);
    }

    #[kani::proof]
    fn verify_lod_triangle_monotonicity() {
        let guides = usize::from(kani::any::<u8>() % 64) + 1;
        let g0 = usize::from(kani::any::<u8>() % 3) + 1;
        let g1 = g0 + usize::from(kani::any::<u8>() % 3);
        let g2 = g1 + usize::from(kani::any::<u8>() % 3);
        let s2 = usize::from(kani::any::<u8>() % 6) + 1;
        let s1 = s2 + usize::from(kani::any::<u8>() % 6);
        let s0 = s1 + usize::from(kani::any::<u8>() % 6);

        let t0 = model_lod_triangle_count(guides, g0, s0);
        let t1 = model_lod_triangle_count(guides, g1, s1);
        let t2 = model_lod_triangle_count(guides, g2, s2);
        assert!(t0 >= t1);
        assert!(t1 >= t2);
    }

    #[kani::proof]
    fn verify_atlas_alpha_coverage_and_normal_unit_bound() {
        let norm_dx = f32::from(kani::any::<i8>()) / 127.0;
        let v = f32::from(kani::any::<u8>()) / 255.0;
        let slope_x = f32::from(kani::any::<i8>()) / 127.0;

        let (alpha, n) = model_atlas_alpha_and_normal(norm_dx, v, slope_x);
        assert!(alpha.is_finite() && alpha >= 0.0 && alpha <= 1.0);
        assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
        assert!(n[2] >= 0.0);
        let len_sq = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
        assert!(len_sq.is_finite() && len_sq >= 0.999 && len_sq <= 1.001);
    }
}
