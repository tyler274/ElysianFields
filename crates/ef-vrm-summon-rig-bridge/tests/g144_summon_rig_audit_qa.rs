//! G144 audit QA tests for `ef-vrm-summon-rig-bridge` covering
//! `GarmentDepthGrid` huge/non-finite triangle rejection, `HairContactSolver`
//! timestamp-poisoning prevention & degenerate matrix/sample guards,
//! `audit_silhouette_gap` non-finite guards, `AvbdHairDistanceConstraint`
//! sanitization, and `pmx_blueprint_to_summon_rig` `unit_scale_to_meters` validation.

#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::{
    BlueprintOptions, CoordinateSpace, build_rig_blueprint_with_options, parse_pmx,
};
use ef_vrm_summon_rig_bridge::{
    AvbdHairDistanceConstraint, AvbdHairDistanceKind, GarmentDepthGrid, HairContactSolver,
    HairSkinSample, HairStrandSpec, HairSupportZoneKind, MAT4_IDENTITY, PmxSummonRigOptions,
    SilhouetteGapAuditConfig, VrmSummonError, audit_silhouette_gap, pmx_blueprint_to_summon_rig,
};

fn build_minimal_pmx_bytes() -> Vec<u8> {
    let mut b = Vec::new();
    let push_str = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(&(s.len() as i32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    };
    b.extend_from_slice(b"PMX ");
    b.extend_from_slice(&2.1_f32.to_le_bytes());
    b.extend_from_slice(&[8, 1, 0, 2, 1, 1, 1, 1, 1]);
    push_str(&mut b, "Min");
    push_str(&mut b, "Min");
    push_str(&mut b, "test");
    push_str(&mut b, "test");
    // 0 vertices, indices, textures, materials, bones, morphs, frames, rbs, joints, soft bodies
    for _ in 0..10 {
        b.extend_from_slice(&0_i32.to_le_bytes());
    }
    b
}

#[test]
fn garment_depth_grid_and_solver_reject_non_finite_and_extreme_inputs() {
    let mut grid = GarmentDepthGrid::new();
    // Huge finite vertices must not overflow grid coordinates or poison depth values.
    grid.add_triangle([
        [-1.0e38, 1.0e38, 0.5],
        [1.0e38, -1.0e38, 0.5],
        [1.0e38, 1.0e38, 0.5],
    ]);
    grid.add_triangle([
        [f32::NAN, 1.2, 0.1],
        [0.1, 1.2, 0.1],
        [0.0, 1.3, f32::INFINITY],
    ]);
    grid.finish_front_flood_fill();
    assert_eq!(grid.authored_cell_count(), 0);
    assert_eq!(grid.depth([0.0, 1.2, 0.0]), -1.0);

    // Non-finite timestamp must trigger a reset without poisoning last_state.
    let spec = HairStrandSpec {
        joint: 2,
        parent: None,
        root: [0.0, 1.42, -0.04],
        axis: [0.0, -1.0, 0.0],
        length: 0.12,
        frequency: 16.0,
        inertia: 0.3,
        max_swing: 0.25,
        support: HairSupportZoneKind::Back,
    };
    let rear_sample = HairSkinSample {
        pos: [0.0, 1.30, -0.04],
        joints: [2, 0, 0, 0],
        weights: [1.0, 0.0, 0.0, 0.0],
        levers: vec![(0, [0.0, -0.12, 0.0])],
    };
    let body_tri = [[-0.1, 1.15, 0.05], [0.1, 1.15, 0.05], [0.0, 1.40, 0.05]];
    let mut solver =
        HairContactSolver::from_geometry(vec![spec], Some(1), &[body_tri], &[], &[rear_sample]);
    assert!(solver.exact_torso_gap([f32::NAN, 1.2, 0.0]).is_none());

    assert!(solver.advance_springs(0.0, [0.0, 0.0, 0.0, 1.0]));
    assert!(!solver.advance_springs(16.0, [0.0, 0.0, 0.0, 1.0]));
    assert!(solver.advance_springs(f64::NAN, [0.0, 0.0, 0.0, 1.0]));
    let resets_after_nan = solver.hitch_reset_count();
    assert_eq!(resets_after_nan, 1);
    // Next valid frame at +16 ms continues cleanly without a spurious second reset.
    assert!(!solver.advance_springs(32.0, [0.0, 0.0, 0.0, 1.0]));
    assert_eq!(solver.hitch_reset_count(), resets_after_nan);

    // Degenerate zeroed chest matrix and NaN-poisoned joint must produce finite output.
    let mut palette = [MAT4_IDENTITY; 3];
    palette[1] = [[0.0; 4]; 4];
    let _ = solver.apply_with_head_pose(48.0, [0.0, 0.0, 0.0, 1.0], &mut palette);
    assert!(palette[2].iter().flatten().all(|v| v.is_finite()));

    let mut bad_palette = [MAT4_IDENTITY; 3];
    bad_palette[1][0][0] = f32::NAN;
    let _ = solver.apply_with_head_pose(64.0, [0.0, 0.0, 0.0, 1.0], &mut bad_palette);
    assert!(bad_palette[2].iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn silhouette_gap_avbd_constraint_and_pmx_scale_validation() {
    let valid_tri = [[-0.1, 1.2, 0.05], [0.1, 1.2, 0.05], [0.0, 1.4, 0.05]];
    let nan_tri = [[f32::NAN, 1.2, 0.05], [0.1, 1.2, 0.05], [0.0, 1.4, 0.05]];

    let bad_cfg = SilhouetteGapAuditConfig {
        scale_px_per_m: f32::NAN,
        ..SilhouetteGapAuditConfig::default()
    };
    let bad_rep = audit_silhouette_gap(&[valid_tri], &[valid_tri], &bad_cfg);
    assert!(!bad_rep.passed);
    assert_eq!(bad_rep.covered_rows, 0);

    let nan_rep =
        audit_silhouette_gap(&[nan_tri], &[nan_tri], &SilhouetteGapAuditConfig::default());
    assert!(!nan_rep.passed);
    assert_eq!(nan_rep.covered_rows, 0);

    let c_inf = AvbdHairDistanceConstraint::new(
        0,
        1,
        f32::INFINITY,
        f32::INFINITY,
        AvbdHairDistanceKind::InextensibleStrap,
    );
    assert_eq!(c_inf.rest_length, 0.0);
    assert_eq!(c_inf.stiffness, 0.0);
    assert!(c_inf.penalty.is_finite());

    let c_nan = AvbdHairDistanceConstraint::new(
        0,
        1,
        f32::NAN,
        f32::NAN,
        AvbdHairDistanceKind::ClothStretch,
    );
    assert_eq!(c_nan.rest_length, 0.0);
    assert_eq!(c_nan.stiffness, 0.0);
    assert!(c_nan.penalty.is_finite());

    let bytes = build_minimal_pmx_bytes();
    let model = parse_pmx(&bytes).expect("minimal pmx parse");
    let blueprint = build_rig_blueprint_with_options(
        &model,
        BlueprintOptions {
            coordinate_space: CoordinateSpace::BevyRightHanded,
        },
    )
    .expect("blueprint build");

    let mut opts = PmxSummonRigOptions {
        unit_scale_to_meters: Some(f32::NAN),
        ..PmxSummonRigOptions::default()
    };
    assert!(matches!(
        pmx_blueprint_to_summon_rig(&blueprint, &opts),
        Err(VrmSummonError::NonFiniteValue {
            field: "unit_scale_to_meters"
        })
    ));

    opts.unit_scale_to_meters = Some(-0.5);
    assert!(matches!(
        pmx_blueprint_to_summon_rig(&blueprint, &opts),
        Err(VrmSummonError::OutOfRange {
            field: "unit_scale_to_meters",
            ..
        })
    ));

    opts.unit_scale_to_meters = Some(0.1);
    assert!(pmx_blueprint_to_summon_rig(&blueprint, &opts).is_ok());
}
