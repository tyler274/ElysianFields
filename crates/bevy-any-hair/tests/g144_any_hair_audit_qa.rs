//! G144 QA audit suite for `bevy-any-hair`:
//! scalp ellipsoid and BVH clearance safety on non-finite queries, invalid
//! mesh index rejection, degenerate frame basis guards, and deterministic
//! guide/child synthesis.

#![forbid(unsafe_code)]

use bevy_any_hair::flow_field::HairFlowField;
use bevy_any_hair::guides::{GuideConfig, SolidHairMesh, generate_guides_and_children};
use bevy_any_hair::math::{Vec3, Vec3Ext};
use bevy_any_hair::scalp::{HairlineMask, ScalpEllipsoid, ScalpError, ScalpProxy};

#[test]
fn scalp_ellipsoid_and_bvh_sanitize_non_finite_queries_and_bad_indices() {
    let ellip = ScalpEllipsoid::default();
    let proxy = ScalpProxy::uv_sphere(ellip, 6, 8);
    assert!(proxy.bvh_node_count() > 0);

    for bad in [
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(0.0, f32::INFINITY, 0.0),
        Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
    ] {
        assert_eq!(ellip.signed_distance(bad), 0.0);
        let q = proxy.query_clearance(bad);
        assert!(q.signed_distance.is_finite());
        assert!(q.normal.is_finite());
        assert!((q.normal.length() - 1.0).abs() <= 1.0e-4);
    }

    assert!(matches!(
        ScalpProxy::from_mesh(ellip, vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![]),
        Err(ScalpError::EmptyMesh)
    ));
    assert!(matches!(
        ScalpProxy::from_mesh(ellip, vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![[0, 1, 9]]),
        Err(ScalpError::IndexOutOfBounds {
            index: 9,
            vertex_count: 3
        })
    ));

    let (t, b) = Vec3::new(f32::NAN, 0.0, 0.0).orthonormal_basis();
    assert!(t.is_finite() && b.is_finite());
    assert!((t.length() - 1.0).abs() <= 1.0e-4);
    assert!((b.length() - 1.0).abs() <= 1.0e-4);
}

#[test]
fn guide_synthesis_is_deterministic_and_solid_mesh_checks_bounds() {
    let ellip = ScalpEllipsoid::default();
    let proxy = ScalpProxy::from_ellipsoid(ellip);
    assert!(SolidHairMesh::new(vec![Vec3::ZERO, Vec3::X], vec![[0, 1, 2]]).is_err());

    let flow = HairFlowField::default();
    let cfg = GuideConfig {
        master_guide_count: 580,
        points_per_guide: 8,
        control_knot_count: 5,
        children_per_guide: 2,
        seed: 0x05EE_D144,
        ..GuideConfig::default()
    };
    let g1 = generate_guides_and_children(&proxy, &flow, HairlineMask::default(), None, &cfg)
        .expect("groom 1");
    let g2 = generate_guides_and_children(&proxy, &flow, HairlineMask::default(), None, &cfg)
        .expect("groom 2");
    assert_eq!(g1.master_guides.len(), 580);
    assert_eq!(g1.child_strands.len(), 1160);
    assert_eq!(g1.master_guides[0].points, g2.master_guides[0].points);
    assert_eq!(g1.child_strands[0].points, g2.child_strands[0].points);
    assert!(
        g1.master_guides
            .iter()
            .flat_map(|m| m.points.iter().chain(&m.tangents))
            .all(|v| v.is_finite())
    );
}
