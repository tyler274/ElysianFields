//! G144 audit QA tests for `ef-rig-anim` covering clip retargeting
//! determinism, blend-tree evaluation, and extreme integer spring stability.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_rig_anim::{
    AnimationClip, AnimationKeyframe, BlendTreeNode, BoneTrack, HumanoidBone, HumanoidSkeleton,
    JointAngleLimits, Quat, RetargetConfig, RigAnimBoundsError, SpringJointState, TransformPose,
    Vec3, evaluate_blend_tree, retarget_clip, step_spring_joint_pure,
};

#[test]
fn extreme_integer_spring_steps_stay_bounded_and_converge() {
    assert!(matches!(
        JointAngleLimits::new(500, -500),
        Err(RigAnimBoundsError::InvertedJointLimits { .. })
    ));
    assert!(matches!(
        JointAngleLimits::new(-4_000, 0),
        Err(RigAnimBoundsError::JointLimitOutOfRange { .. })
    ));

    let limits = JointAngleLimits::new(-800, 800).expect("valid limits");
    let mut state = SpringJointState {
        angle_mrad: i32::MAX,
        velocity_mrad: i32::MIN,
    };
    for _ in 0..64 {
        state = step_spring_joint_pure(state, 400, limits, u16::MAX, 6_000);
        assert!(state.angle_mrad >= limits.min_mrad && state.angle_mrad <= limits.max_mrad);
        assert!(state.velocity_mrad.abs() <= 1_500);
    }

    // Hard stop zeroes outward velocity immediately.
    let stop = step_spring_joint_pure(
        SpringJointState {
            angle_mrad: limits.max_mrad,
            velocity_mrad: 1_200,
        },
        limits.max_mrad,
        limits,
        10_000,
        0,
    );
    assert_eq!(stop.angle_mrad, limits.max_mrad);
    assert!(stop.velocity_mrad <= 0);
}

#[test]
fn retarget_clip_and_blend_tree_produce_finite_deterministic_poses() {
    let source = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    let target = HumanoidSkeleton::standard_vrm_skeleton(1.25);

    let clip = AnimationClip {
        name: "idle_test".to_owned(),
        duration_secs: 1.0,
        looping: true,
        tracks: vec![BoneTrack {
            bone: HumanoidBone::Hips,
            keyframes: vec![
                AnimationKeyframe {
                    time_secs: 0.0,
                    local_pose: TransformPose::new(
                        Vec3::new(0.0, 0.53, 0.0),
                        Quat::IDENTITY,
                        Vec3::ONE,
                    ),
                },
                AnimationKeyframe {
                    time_secs: 1.0,
                    local_pose: TransformPose::new(
                        Vec3::new(0.1, 0.56, 0.0),
                        Quat::from_axis_angle(Vec3::UNIT_Y, 0.5),
                        Vec3::ONE,
                    ),
                },
            ],
        }],
    };

    let ret_a = retarget_clip(&source, &target, &clip, &RetargetConfig::default())
        .expect("retarget succeeds");
    let ret_b = retarget_clip(&source, &target, &clip, &RetargetConfig::default())
        .expect("retarget repeats");
    assert_eq!(ret_a.clip, ret_b.clip);

    let tree = BlendTreeNode::Lerp1D {
        a: Box::new(BlendTreeNode::ClipSample {
            clip: ret_a.clip.clone(),
            time_secs: 0.25,
        }),
        b: Box::new(BlendTreeNode::ClipSample {
            clip: ret_a.clip,
            time_secs: f32::NAN,
        }),
        alpha: f32::NAN,
    };
    let pose = evaluate_blend_tree(&tree);
    assert!(pose.poses.values().all(|p| p.is_finite()));

    let fk = target
        .compute_world_poses(&BTreeMap::new())
        .expect("fk succeeds");
    assert!(fk.values().all(|p| p.is_finite()));
}
