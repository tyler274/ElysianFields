//! G146 E2E coverage for `ef-vrm-summon-rig-bridge`: extreme finite spawn
//! anchors and huge/non-finite head pose stability in `HairContactSolver`.

#![forbid(unsafe_code)]

use ef_vrm_summon_rig_bridge::{
    HairContactSolver, HairSkinSample, HairStrandSpec, HairSupportZoneKind, MAT4_IDENTITY,
    SummonCardAnchor, VrmSummonError, compute_spawn_transform,
};

#[test]
fn spawn_transform_and_hair_solver_stay_finite_on_extreme_inputs() {
    let huge = SummonCardAnchor {
        object_id: 7,
        position: [1.0e25, -1.0e25, f32::MAX],
        yaw_rad: 1.0e10,
        requested_scale: 1.0e25,
    };
    let tx = compute_spawn_transform(&huge).expect("extreme finite anchor should clamp");
    assert!(tx.was_clamped);
    assert!(
        tx.world_position
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 10.0)
    );
    assert!(tx.yaw_rad.is_finite() && tx.yaw_rad.abs() <= std::f32::consts::PI + 1.0e-5);
    assert!(tx.clamped_scale.is_finite() && tx.clamped_scale > 0.0);

    let nan_anchor = SummonCardAnchor {
        position: [f32::NAN, 0.0, 0.0],
        ..huge
    };
    assert!(matches!(
        compute_spawn_transform(&nan_anchor),
        Err(VrmSummonError::NonFiniteValue { .. })
    ));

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
    let poses = [
        [1.0e25, -1.0e25, 1.0e25, 1.0],
        [f32::MAX, 0.0, 0.0, f32::MAX],
        [0.0, 0.0, 0.0, 0.0],
        [f32::NAN, f32::INFINITY, 0.0, 1.0],
    ];
    for (idx, pose) in poses.into_iter().enumerate() {
        let mut palette = [MAT4_IDENTITY; 3];
        let _ = solver.apply_with_head_pose((idx as f64) * 16.0, pose, &mut palette);
        assert!(palette[2].iter().flatten().all(|v| v.is_finite()));
    }
}
