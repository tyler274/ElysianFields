//! G144 QA audit suite for `bevy-wesl-gemstone`:
//! non-finite safety across `xyz_to_linear_srgb`, `spectral_absorption_coeff`,
//! convex polyhedron / capped cylinder intersections, dispersion spread, and
//! analytical intaglio relief evaluation.

#![forbid(unsafe_code)]

use bevy_wesl_gemstone::ConcaveMandrelDescriptor;
use bevy_wesl_gemstone::cpu_ref::{
    eval_intaglio_relief_normal, intersect_capped_cylinder, intersect_convex_polyhedron,
    procedural_relief_height, refraction_angular_spread_rad, spectral_absorption_coeff,
    trace_intaglio_parallax_uv, xyz_to_linear_srgb,
};

#[test]
fn gemstone_cpu_ref_sanitizes_non_finite_color_and_intersection_inputs() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let rgb = xyz_to_linear_srgb([bad, 1.0, f32::INFINITY]);
        assert!(rgb.iter().all(|c| c.is_finite() && *c >= 0.0));

        let coeff = spectral_absorption_coeff(bad, [bad, 0.2, f32::INFINITY]);
        assert!(coeff.is_finite() && coeff >= 0.0);

        let spread = refraction_angular_spread_rad(bad, bad, bad, bad);
        assert!(spread.is_finite() && spread >= 0.0);

        let h = procedural_relief_height([bad, 0.5]);
        assert!(h.is_finite() && (0.0..=1.0).contains(&h));

        let n = eval_intaglio_relief_normal([bad, 0.5], bad);
        assert!(n.iter().all(|c| c.is_finite()));

        let (depth, uv) =
            trace_intaglio_parallax_uv([bad, 0.5], [0.0, -1.0, 0.0], true, true, false);
        assert!(depth.is_finite() && (0.0..=1.0).contains(&depth));
        assert!(uv.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
    }

    let planes = [
        [1.0, 0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, -1.0, 0.0, 1.0],
    ];
    assert!(intersect_convex_polyhedron([f32::NAN, 0.0, 0.0], [0.0, -1.0, 0.0], &planes).is_none());
    assert!(
        intersect_convex_polyhedron([0.0, 0.0, 0.0], [0.0, f32::INFINITY, 0.0], &planes).is_none()
    );
    assert!(
        intersect_convex_polyhedron(
            [0.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            &[[0.0, 1.0, 0.0, f32::NAN]]
        )
        .is_none()
    );

    let mandrel = ConcaveMandrelDescriptor {
        axis: [0.0, 1.0, 0.0],
        radius: 0.5,
        origin: [0.0, 0.0, 0.0],
        half_length: 1.0,
    };
    assert!(intersect_capped_cylinder([f32::NAN, 0.0, 2.0], [0.0, 0.0, -1.0], &mandrel).is_none());
    assert!(
        intersect_capped_cylinder([0.0, 0.0, 2.0], [0.0, 0.0, f32::INFINITY], &mandrel).is_none()
    );
    let valid_hit = intersect_capped_cylinder([0.0, 0.0, 2.0], [0.0, 0.0, -1.0], &mandrel);
    assert!(valid_hit.is_some());
}
