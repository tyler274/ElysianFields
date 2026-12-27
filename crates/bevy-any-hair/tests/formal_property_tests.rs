use bevy_any_hair::ANY_HAIR_KANI_HARNESS_COUNT;
use bevy_any_hair::compute_xpbd_bind_u;
use bevy_any_hair::formal_proofs::{
    model_atlas_alpha_and_normal, model_card_uv, model_lod_triangle_count,
    model_scalp_clearance_distance, model_xpbd_bind_u,
};

#[test]
fn kani_harness_count_matches_contract() {
    assert_eq!(ANY_HAIR_KANI_HARNESS_COUNT, 5);
}

#[test]
fn property_scalp_clearance_non_penetration() {
    for raw_step in 0..=40 {
        let raw_r = raw_step as f32 * 0.01;
        for head_step in 0..=10 {
            let head_r = 0.06 + head_step as f32 * 0.01;
            for clear_step in 0..=10 {
                let min_c = clear_step as f32 * 0.002;
                let sd = model_scalp_clearance_distance(raw_r, head_r, min_c);
                assert!(sd.is_finite());
                assert!(sd + 1.0e-6 >= min_c, "sd={sd} < min_c={min_c}");
            }
        }
    }
    assert!(model_scalp_clearance_distance(f32::NAN, 0.09, 0.003) >= 0.003 - 1.0e-6);
}

#[test]
fn property_xpbd_bind_u_unit_interval_and_parity() {
    for &count in &[1usize, 2, 5, 16, 32] {
        for tied in [false, true] {
            let mut prev = 0.0_f32;
            for idx in 0..count {
                let model_u = model_xpbd_bind_u(idx, count, tied);
                let real_u = compute_xpbd_bind_u(idx, count, if tied { 1 } else { 0 });
                assert!(model_u.is_finite() && (0.0..=1.0).contains(&model_u));
                assert!((model_u - real_u).abs() < 1.0e-6);
                assert!(model_u + 1.0e-6 >= prev);
                prev = model_u;
            }
        }
    }
}

#[test]
fn property_card_uv_bounds_unit_square() {
    for cols in 1..=8 {
        for slot in 0..cols * 2 {
            for lu_step in 0..=10 {
                let lu = lu_step as f32 / 10.0;
                for lv_step in 0..=10 {
                    let lv = lv_step as f32 / 10.0;
                    let uv = model_card_uv(slot, cols, lu, lv);
                    assert!(uv[0].is_finite() && (0.0..=1.0).contains(&uv[0]));
                    assert!(uv[1].is_finite() && (0.0..=1.0).contains(&uv[1]));
                }
            }
        }
    }
}

#[test]
fn property_lod_triangle_monotonicity() {
    for &guides in &[1usize, 12, 120, 580, 592, 605] {
        for g0 in 1..=2 {
            for g1 in g0..=4 {
                for g2 in g1..=8 {
                    for s2 in 1..=4 {
                        for s1 in s2..=6 {
                            for s0 in s1..=10 {
                                let t0 = model_lod_triangle_count(guides, g0, s0);
                                let t1 = model_lod_triangle_count(guides, g1, s1);
                                let t2 = model_lod_triangle_count(guides, g2, s2);
                                assert!(t0 >= t1 && t1 >= t2);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn property_atlas_alpha_coverage_and_normal_unit_bound() {
    for dx_step in -10..=10 {
        let dx = dx_step as f32 / 10.0;
        for v_step in 0..=10 {
            let v = v_step as f32 / 10.0;
            for sl_step in -10..=10 {
                let sl = sl_step as f32 / 10.0;
                let (alpha, n) = model_atlas_alpha_and_normal(dx, v, sl);
                assert!(alpha.is_finite() && (0.0..=1.0).contains(&alpha));
                assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
                assert!(n[2] >= 0.0);
                let len_sq = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
                assert!((0.999..=1.001).contains(&len_sq), "len_sq={len_sq}");
            }
        }
    }
}
