#![forbid(unsafe_code)]

//! G141 QA verifying 120 Hz skeletal FK playback, cloth collider capsule
//! extraction, non-finite/huge sample time and blend-weight clamping, and
//! overflow-free integer spring/joint bounds.

use ef_rig_anim::blend_tree::MAX_BLEND_TREE_DEPTH;
use ef_rig_anim::{
    BlendTreeNode, HumanoidSkeleton, JointAngleLimits, MAX_BONE_CHAIN_DEPTH, MAX_JOINT_MRAD,
    MAX_SPRING_VELOCITY_MRAD_PER_STEP, MIN_JOINT_MRAD, RigAnimBoundsError, SpringJointState,
    build_stage3d_beat_clip, clamp_joint_angle_mrad_pure, evaluate_blend_tree,
    extract_cloth_collider_capsules, sample_clip, step_spring_joint_pure,
    validate_bone_chain_depth_pure,
};

#[test]
fn skeleton_fk_and_cloth_collider_capsules_stay_finite_across_120hz_playback() {
    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    skeleton.validate().expect("standard 19-bone VRM skeleton");

    let clip = build_stage3d_beat_clip("resolve_wave");
    let mut prev_capsules_hash = Vec::new();
    for tick in 0..120_u32 {
        let t = tick as f32 / 120.0;
        let pose_a = sample_clip(&clip, t);
        let pose_b = sample_clip(&clip, t);
        assert_eq!(pose_a, pose_b);

        let world = skeleton
            .compute_world_poses(&pose_a.poses)
            .expect("FK world poses must stay finite");
        let capsules = extract_cloth_collider_capsules(&skeleton, &world);
        assert!(!capsules.is_empty());
        for cap in &capsules {
            assert!(cap.start.is_finite());
            assert!(cap.end.is_finite());
            assert!(cap.radius.is_finite() && cap.radius >= 0.005);
            let sim_cap = cap.to_sim_capsule();
            assert!(sim_cap.center_a.iter().all(|v| v.is_finite()));
            assert!(sim_cap.center_b.iter().all(|v| v.is_finite()));
            assert!(sim_cap.radius.is_finite() && sim_cap.radius >= 0.005);
        }
        if tick == 0 {
            prev_capsules_hash = capsules;
        }
    }
    let replay_world = skeleton
        .compute_world_poses(&sample_clip(&clip, 0.0).poses)
        .expect("replay FK");
    assert_eq!(
        extract_cloth_collider_capsules(&skeleton, &replay_world),
        prev_capsules_hash
    );
}

#[test]
fn non_finite_and_huge_sample_times_and_blend_weights_clamp_safely() {
    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    let clip = build_stage3d_beat_clip("salute");

    for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -100.0, 1.0e20] {
        let pose = sample_clip(&clip, bad_t);
        let world = skeleton
            .compute_world_poses(&pose.poses)
            .expect("world poses finite for sanitized sample time");
        for tf in world.values() {
            assert!(tf.translation.is_finite());
            assert!(tf.rotation.is_finite());
        }
    }

    let a = BlendTreeNode::ClipSample {
        clip: clip.clone(),
        time_secs: 0.0,
    };
    let b = BlendTreeNode::ClipSample {
        clip,
        time_secs: 0.5,
    };
    for bad_w in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 99.0] {
        let blended = evaluate_blend_tree(&BlendTreeNode::Lerp1D {
            a: Box::new(a.clone()),
            b: Box::new(b.clone()),
            alpha: bad_w,
        });
        let world = skeleton
            .compute_world_poses(&blended.poses)
            .expect("lerp blend stays finite");
        for tf in world.values() {
            assert!(tf.translation.is_finite());
            assert!(tf.rotation.is_finite());
        }

        let masked = evaluate_blend_tree(&BlendTreeNode::UpperBodyMask {
            base: Box::new(a.clone()),
            overlay: Box::new(b.clone()),
            weight: bad_w,
        });
        let masked_world = skeleton
            .compute_world_poses(&masked.poses)
            .expect("masked blend stays finite");
        for tf in masked_world.values() {
            assert!(tf.translation.is_finite());
            assert!(tf.rotation.is_finite());
        }
    }

    // Exceeding MAX_BLEND_TREE_DEPTH terminates cleanly without stack overflow.
    let leaf = a.clone();
    let mut deep = a;
    for _ in 0..=MAX_BLEND_TREE_DEPTH {
        deep = BlendTreeNode::Lerp1D {
            a: Box::new(deep),
            b: Box::new(leaf.clone()),
            alpha: 0.5,
        };
    }
    let deep_pose = evaluate_blend_tree(&deep);
    assert!(!deep_pose.poses.is_empty());
    let deep_world = skeleton
        .compute_world_poses(&deep_pose.poses)
        .expect("depth-bounded blend stays finite");
    for tf in deep_world.values() {
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_finite());
    }
}

#[test]
fn integer_joint_and_spring_bounds_hold_under_extreme_inputs() {
    assert_eq!(
        validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH),
        Ok(MAX_BONE_CHAIN_DEPTH)
    );
    assert_eq!(
        validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH + 1),
        Err(RigAnimBoundsError::BoneChainTooDeep {
            depth: MAX_BONE_CHAIN_DEPTH + 1,
        })
    );
    assert_eq!(
        JointAngleLimits::new(500, -500),
        Err(RigAnimBoundsError::InvertedJointLimits {
            min_mrad: 500,
            max_mrad: -500,
        })
    );
    assert_eq!(
        JointAngleLimits::new(MIN_JOINT_MRAD - 1, 0),
        Err(RigAnimBoundsError::JointLimitOutOfRange {
            value_mrad: MIN_JOINT_MRAD - 1,
        })
    );
    assert_eq!(
        JointAngleLimits::new(0, MAX_JOINT_MRAD + 1),
        Err(RigAnimBoundsError::JointLimitOutOfRange {
            value_mrad: MAX_JOINT_MRAD + 1,
        })
    );

    let limits = JointAngleLimits::new(-1_000, 1_000).expect("valid joint limits");
    assert_eq!(clamp_joint_angle_mrad_pure(i32::MAX, limits), 1_000);
    assert_eq!(clamp_joint_angle_mrad_pure(i32::MIN, limits), -1_000);

    let mut state = SpringJointState {
        angle_mrad: i32::MIN,
        velocity_mrad: i32::MAX,
    };
    for _ in 0..120 {
        state = step_spring_joint_pure(state, i32::MAX, limits, u16::MAX, u16::MAX);
        assert!((-1_000..=1_000).contains(&state.angle_mrad));
        assert!(
            (-MAX_SPRING_VELOCITY_MRAD_PER_STEP..=MAX_SPRING_VELOCITY_MRAD_PER_STEP)
                .contains(&state.velocity_mrad)
        );
    }
    assert_eq!(state.angle_mrad, 1_000);
    assert_eq!(state.velocity_mrad, 0);
}
