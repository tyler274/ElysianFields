//! Regression tests for `bevy-any-hair` audit hardening:
//! upper caps on `GuideConfig`, finite hair-card width multipliers and short
//! guide slices, capped atlas `strands_per_column`, and non-finite clearance
//! and `smoothstep` guards.
#![forbid(unsafe_code)]

use bevy_any_hair::{
    Aabb3, GuideConfig, GuideError, HairAtlasConfig, HairCardConfig, HairFlowField,
    MAX_CHILDREN_PER_GUIDE, MAX_CONTROL_KNOT_COUNT, MAX_POINTS_PER_GUIDE, MasterGuide,
    ScalpEllipsoid, ScalpProxy, Vec3, bake_procedural_atlas, generate_guides_and_children,
    generate_hair_card_lods, smoothstep,
};

#[test]
fn guide_config_rejects_unbounded_sample_knot_and_child_counts() {
    let scalp = ScalpProxy::from_ellipsoid(ScalpEllipsoid::default());
    let flow = HairFlowField::center_part_layered();

    let bad_points = GuideConfig {
        points_per_guide: MAX_POINTS_PER_GUIDE + 1,
        ..GuideConfig::default()
    };
    assert!(matches!(
        generate_guides_and_children(&scalp, &flow, Default::default(), None, &bad_points),
        Err(GuideError::InvalidSampleCount(_))
    ));

    let bad_knots = GuideConfig {
        control_knot_count: MAX_CONTROL_KNOT_COUNT + 1,
        ..GuideConfig::default()
    };
    assert!(matches!(
        generate_guides_and_children(&scalp, &flow, Default::default(), None, &bad_knots),
        Err(GuideError::InvalidSampleCount(_))
    ));

    let bad_children = GuideConfig {
        children_per_guide: MAX_CHILDREN_PER_GUIDE + 1,
        ..GuideConfig::default()
    };
    assert!(matches!(
        generate_guides_and_children(&scalp, &flow, Default::default(), None, &bad_children),
        Err(GuideError::InvalidSampleCount(_))
    ));
}

#[test]
fn card_lods_atlas_clearance_and_math_sanitize_non_finite_and_extreme_inputs() {
    let scalp = ScalpProxy::from_ellipsoid(ScalpEllipsoid::default());
    let guide = MasterGuide {
        id: 0,
        control_points: vec![Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.0, 0.0, 0.0)],
        points: vec![Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.0, 0.0, 0.0)],
        tangents: Vec::new(),
        widths: Vec::new(),
        uv_root: [0.5, 0.5],
        tie_group_id: 0,
        xpbd_bind_u: vec![0.0, 1.0],
        xpbd_surface_hold: vec![1.0, 0.0],
        is_bangs: false,
        clump_radius: 0.01,
    };

    let card_cfg = HairCardConfig {
        width_multiplier: f32::NAN,
        ..HairCardConfig::default()
    };
    let lods = generate_hair_card_lods(&scalp, &[guide], &card_cfg);
    assert!(
        lods.lod0
            .vertices
            .iter()
            .all(|v| v.position.is_finite() && v.normal.is_finite() && v.tangent.is_finite())
    );

    let atlas = bake_procedural_atlas(&HairAtlasConfig {
        width: 16,
        height: 16,
        columns: 2,
        strands_per_column: usize::MAX,
        ..HairAtlasConfig::default()
    })
    .expect("capped strands_per_column should finish cleanly");
    assert_eq!(atlas.albedo_alpha.width, 16);

    let projected = scalp.enforce_point_clearance(Vec3::ZERO, f32::INFINITY);
    assert!(projected.is_finite());

    let box_expanded = Aabb3 {
        min: Vec3::ZERO,
        max: Vec3::ONE,
    }
    .expand_margin(f32::INFINITY);
    assert!(box_expanded.min.is_finite() && box_expanded.max.is_finite());

    let s = smoothstep(-f32::MAX, f32::MAX, 0.0);
    assert!(s.is_finite());
}
