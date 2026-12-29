//! G143 QA tests for `ef-rig-anim` quaternion/transform finiteness,
//! skeleton hierarchy validation, and integer joint/spring clamp bounds.

#![forbid(unsafe_code)]

use ef_rig_anim::{
    HumanoidBone, HumanoidSkeleton, JointAngleLimits, MAX_BONE_CHAIN_DEPTH, MAX_JOINT_MRAD,
    MIN_JOINT_MRAD, Quat, RigAnimError, SpringJointState, TransformPose, Vec3,
    clamp_global_mrad_pure, clamp_joint_angle_mrad_pure, step_spring_joint_pure,
    validate_bone_chain_depth_pure,
};

#[test]
fn quaternion_and_transform_math_sanitize_degenerate_and_non_finite_inputs() {
    assert_eq!(Vec3::new(f32::NAN, 0.0, 0.0).normalize(), Vec3::ZERO);
    assert_eq!(Vec3::ZERO.normalize(), Vec3::ZERO);

    assert_eq!(Quat::from_axis_angle(Vec3::ZERO, 1.0), Quat::IDENTITY);
    assert_eq!(
        Quat::from_axis_angle(Vec3::UNIT_Y, f32::NAN),
        Quat::IDENTITY
    );
    assert_eq!(
        Quat::new(f32::NAN, 0.0, 0.0, 1.0).normalize(),
        Quat::IDENTITY
    );

    let q = Quat::from_axis_angle(Vec3::UNIT_Y, 0.75);
    let slerped = q.slerp(Quat::IDENTITY, f32::NAN);
    assert!((slerped.norm() - 1.0).abs() < 1.0e-5);
    assert!(slerped.is_finite());

    let composed = TransformPose::IDENTITY.compose(TransformPose::from_translation(Vec3::UNIT_X));
    assert!(composed.is_finite());
    assert_eq!(composed.translation, Vec3::UNIT_X);
}

#[test]
fn humanoid_skeleton_validation_and_fk_produce_finite_poses() {
    let skel = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    assert!(skel.validate().is_ok());

    let fk = skel
        .compute_world_poses(&skel.rest_local_map())
        .expect("fk succeeds");
    assert_eq!(fk.len(), HumanoidBone::ALL.len());
    assert!(fk.values().all(|pose| pose.is_finite()));

    let mut dup = skel.clone();
    dup.bones.push(dup.bones[0].clone());
    assert!(matches!(
        dup.validate(),
        Err(RigAnimError::DuplicateBone(_))
    ));

    let empty = HumanoidSkeleton {
        name: "empty".to_string(),
        bones: Vec::new(),
    };
    assert!(matches!(empty.validate(), Err(RigAnimError::EmptySkeleton)));
}

#[test]
fn integer_joint_limits_chain_depth_and_spring_step_stay_bounded() {
    assert_eq!(clamp_global_mrad_pure(i32::MIN), MIN_JOINT_MRAD);
    assert_eq!(clamp_global_mrad_pure(i32::MAX), MAX_JOINT_MRAD);
    assert!(validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH).is_ok());
    assert!(validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH + 1).is_err());

    let limits = JointAngleLimits {
        min_mrad: -500,
        max_mrad: 500,
    };
    assert_eq!(clamp_joint_angle_mrad_pure(-1_200, limits), -500);
    assert_eq!(clamp_joint_angle_mrad_pure(1_200, limits), 500);

    let state = SpringJointState {
        angle_mrad: 0,
        velocity_mrad: 0,
    };
    let next = step_spring_joint_pure(state, 1_500, limits, 5_000, 5_000);
    assert!(next.angle_mrad >= limits.min_mrad && next.angle_mrad <= limits.max_mrad);
}
