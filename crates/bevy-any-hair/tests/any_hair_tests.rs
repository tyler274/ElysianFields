use bevy_any_hair::{
    AnyHairConfig, DEFAULT_MASTER_GUIDE_COUNT, GuideConfig, GuideError, HairAtlasConfig,
    HairFlowField, MAX_MASTER_GUIDE_COUNT, MIN_MASTER_GUIDE_COUNT, ScalpEllipsoid, ScalpProxy,
    SolidHairMesh, Vec3, Vec3Ext, bake_procedural_atlas, build_groom_manifest, build_hair_groom,
    eval_catmull_rom, eval_natural_cubic_spline, export_cards_obj, export_groom_manifest_json,
    max_curvature_step,
};

#[test]
fn scalp_proxy_bvh_prevents_penetration_on_interior_points() {
    let ellipsoid = ScalpEllipsoid::default();
    let scalp = ScalpProxy::uv_sphere(ellipsoid, 12, 18);
    assert!(scalp.bvh_node_count() > 1);

    let req = ellipsoid.min_clearance;
    let probes = [
        Vec3::ZERO,
        Vec3::new(0.02, 0.03, -0.01),
        Vec3::new(-0.04, 0.08, 0.04),
        Vec3::new(0.085, 0.0, 0.0),
        Vec3::new(0.0, -0.095, -0.05),
    ];

    for p in probes {
        let projected = scalp.enforce_point_clearance(p, req);
        let q = scalp.query_clearance(projected);
        assert!(
            q.signed_distance + 1.0e-5 >= req,
            "projected point penetrated scalp: sd={} < req={}",
            q.signed_distance,
            req
        );
        assert!(projected.is_finite());
        assert!(q.normal.is_finite());
    }
}

#[test]
fn flow_field_covers_parting_whorl_bangs_braids_and_ponytails() {
    let layered = HairFlowField::center_part_layered();
    let left_part = layered.evaluate(Vec3::new(-0.015, 0.095, 0.02), Vec3::new(-0.15, 0.96, 0.2));
    let right_part = layered.evaluate(Vec3::new(0.015, 0.095, 0.02), Vec3::new(0.15, 0.96, 0.2));
    assert!(left_part.parting_sign < 0.0);
    assert!(right_part.parting_sign > 0.0);
    assert!(left_part.tangent.x < right_part.tangent.x);

    let bangs = layered.evaluate(Vec3::new(0.0, 0.072, 0.082), Vec3::new(0.0, 0.65, 0.76));
    assert!(bangs.bangs_weight > 0.5);
    assert!(bangs.tangent.y < 0.0);
    assert!(bangs.tangent.z > 0.0);

    let twins = HairFlowField::twin_tails_with_bangs();
    let left_tail = twins.evaluate(Vec3::new(-0.09, 0.03, -0.05), Vec3::new(-0.85, 0.25, -0.45));
    let right_tail = twins.evaluate(Vec3::new(0.09, 0.03, -0.05), Vec3::new(0.85, 0.25, -0.45));
    assert_eq!(left_tail.tie_group_id, 1);
    assert_eq!(right_tail.tie_group_id, 2);
    assert!(left_tail.tie_weight > 0.1 && right_tail.tie_weight > 0.1);

    let braid = HairFlowField::braided_side_part();
    let seam = braid.evaluate(Vec3::new(0.012, 0.01, -0.085), Vec3::new(0.12, 0.05, -0.99));
    assert!(seam.braid_seam_weight > 0.4);
    assert_eq!(seam.tie_group_id, 1);
}

#[test]
fn guide_count_bounds_and_c2_spline_continuity() {
    let too_few = GuideConfig {
        master_guide_count: MIN_MASTER_GUIDE_COUNT - 1,
        ..GuideConfig::default()
    };
    assert_eq!(
        too_few.validate(),
        Err(GuideError::InvalidMasterGuideCount(
            MIN_MASTER_GUIDE_COUNT - 1
        ))
    );

    let too_many = GuideConfig {
        master_guide_count: MAX_MASTER_GUIDE_COUNT + 1,
        ..GuideConfig::default()
    };
    assert_eq!(
        too_many.validate(),
        Err(GuideError::InvalidMasterGuideCount(
            MAX_MASTER_GUIDE_COUNT + 1
        ))
    );

    let knots = vec![
        Vec3::new(0.0, 0.10, 0.0),
        Vec3::new(0.02, 0.06, -0.03),
        Vec3::new(0.04, 0.01, -0.05),
        Vec3::new(0.03, -0.05, -0.06),
        Vec3::new(0.01, -0.12, -0.05),
    ];
    let spline = eval_natural_cubic_spline(&knots, 49);
    assert_eq!(spline.len(), 49);
    assert!(spline[0].dist(knots[0]) < 1.0e-5);
    assert!(spline[48].dist(knots[4]) < 1.0e-5);
    let step = max_curvature_step(&spline);
    assert!(
        step.is_finite() && step < 0.002,
        "curvature step too large: {step}"
    );

    let mid = eval_catmull_rom(knots[0], knots[1], knots[2], knots[3], 0.5);
    assert!(mid.is_finite());
}

#[test]
fn end_to_end_pipeline_lods_clearance_xpbd_and_exports() {
    let scalp = ScalpProxy::uv_sphere(ScalpEllipsoid::default(), 10, 14);
    let flow = HairFlowField::twin_tails_with_bangs();
    let solid = SolidHairMesh::synthetic_shell(&scalp, 0.04, 0.22);
    let config = AnyHairConfig {
        atlas: HairAtlasConfig {
            width: 128,
            height: 128,
            columns: 4,
            strands_per_column: 18,
            ..HairAtlasConfig::default()
        },
        ..AnyHairConfig::default()
    };

    let groom = build_hair_groom(scalp, flow, Some(&solid), config).expect("pipeline succeeds");
    assert_eq!(
        groom.strands.master_guides.len(),
        DEFAULT_MASTER_GUIDE_COUNT
    );
    assert_eq!(
        groom.strands.child_strands.len(),
        DEFAULT_MASTER_GUIDE_COUNT * groom.config.guides.children_per_guide
    );
    assert!(groom.strands.child_strands.iter().any(|c| c.is_flyaway));
    assert!(
        groom
            .strands
            .master_guides
            .iter()
            .any(|g| g.tie_group_id == 1)
    );
    assert!(
        groom
            .strands
            .master_guides
            .iter()
            .any(|g| g.tie_group_id == 2)
    );

    let req = groom.scalp.ellipsoid.min_clearance;
    for g in &groom.strands.master_guides {
        assert_eq!(g.points.len(), groom.config.guides.points_per_guide);
        assert_eq!(g.xpbd_bind_u.len(), g.points.len());
        assert_eq!(g.xpbd_surface_hold.len(), g.points.len());
        assert!((g.xpbd_bind_u[0] - 0.0).abs() < 1.0e-6);
        assert!((g.xpbd_bind_u[g.xpbd_bind_u.len() - 1] - 1.0).abs() < 1.0e-5);
        for (&p, (&u, &h)) in g
            .points
            .iter()
            .zip(g.xpbd_bind_u.iter().zip(g.xpbd_surface_hold.iter()))
        {
            assert!((0.0..=1.0).contains(&u));
            assert!((0.0..=1.0).contains(&h));
            let sd = groom.scalp.query_clearance(p).signed_distance;
            assert!(sd + 1.0e-5 >= req, "guide vertex penetrated scalp: {sd}");
        }
    }

    assert!(groom.cards.is_monotonic());
    assert!(groom.cards.lod0.triangle_count() > groom.cards.lod1.triangle_count());
    assert!(groom.cards.lod1.triangle_count() > groom.cards.lod2.triangle_count());
    for mesh in [&groom.cards.lod0, &groom.cards.lod1, &groom.cards.lod2] {
        for v in &mesh.vertices {
            assert!((0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1]));
            assert!((0.0..=1.0).contains(&v.xpbd_bind_u));
            assert!((0.0..=1.0).contains(&v.xpbd_surface_hold));
        }
    }

    let obj = export_cards_obj(&groom.cards.lod2, "hair_lod2");
    assert!(obj.is_ascii());
    assert!(obj.contains("o hair_lod2"));
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("v ")).count(),
        groom.cards.lod2.vertex_count()
    );
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("vt ")).count(),
        groom.cards.lod2.vertex_count()
    );
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("vn ")).count(),
        groom.cards.lod2.vertex_count()
    );
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("f ")).count(),
        groom.cards.lod2.triangle_count()
    );

    let manifest_json = export_groom_manifest_json(&groom).expect("manifest json serializes");
    assert!(manifest_json.is_ascii());
    let manifest_json_2 = export_groom_manifest_json(&groom).expect("manifest deterministic");
    assert_eq!(manifest_json, manifest_json_2);
    let manifest = build_groom_manifest(&groom);
    assert_eq!(manifest.master_guide_count, DEFAULT_MASTER_GUIDE_COUNT);
    assert_eq!(manifest.tie_group_count, 2);
    assert_eq!(manifest.lods.len(), 3);
    assert!(manifest.atlas.albedo_coverage > 0.10);
}

#[test]
fn procedural_atlas_is_deterministic_and_normal_unit_bounded() {
    let cfg = HairAtlasConfig {
        width: 128,
        height: 128,
        columns: 4,
        strands_per_column: 20,
        ..HairAtlasConfig::default()
    };
    let a = bake_procedural_atlas(&cfg).expect("atlas bake A");
    let b = bake_procedural_atlas(&cfg).expect("atlas bake B");
    assert_eq!(a, b);
    assert_eq!(a.albedo_alpha.pixels.len(), 128 * 128 * 4);
    assert_eq!(a.normal_flow.pixels.len(), 128 * 128 * 4);
    assert_eq!(a.strand_data.pixels.len(), 128 * 128 * 4);

    let cov = a.albedo_alpha.alpha_coverage();
    assert!(cov > 0.15 && cov <= 1.0, "unexpected alpha coverage: {cov}");

    for px in a.normal_flow.pixels.as_chunks::<4>().0 {
        let nx = (f32::from(px[0]) - 128.0) / 127.0;
        let ny = (f32::from(px[1]) - 128.0) / 127.0;
        let nz = (f32::from(px[2]) - 128.0) / 127.0;
        let len_sq = nx * nx + ny * ny + nz * nz;
        assert!(nz >= 0.0, "negative Z normal texel found");
        assert!(
            len_sq <= 1.06,
            "normal length squared exceeded unit bound: {len_sq}"
        );
    }
}
