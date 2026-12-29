#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_rig_anim::{
    AnimationClip, AnimationKeyframe, BlendTreeNode, BoneDef, BoneTrack, HumanoidBone,
    HumanoidSkeleton, JointAngleLimits, MAX_BONE_CHAIN_DEPTH, MAX_JOINT_MRAD,
    MAX_SPRING_VELOCITY_MRAD_PER_STEP, MIN_JOINT_MRAD, Quat, RIG_BPS_SCALE, RetargetConfig,
    RigAnimBoundsError, RigAnimError, SpringJointState, TransformPose, Vec3,
    build_stage3d_beat_clip, clamp_global_mrad_pure, clamp_joint_angle_mrad_pure,
    clamp_spring_bps_pure, evaluate_blend_tree, extract_cloth_collider_capsules, retarget_clip,
    step_spring_joint_pure, validate_bone_chain_depth_pure,
};

fn bone(slot: HumanoidBone, parent: Option<HumanoidBone>) -> BoneDef {
    BoneDef {
        slot,
        parent,
        rest_local_pose: TransformPose::IDENTITY,
    }
}

#[test]
fn skeleton_hierarchy_cycle_duplicate_and_depth_rejection() {
    let empty = HumanoidSkeleton {
        name: "empty".to_owned(),
        bones: Vec::new(),
    };
    assert_eq!(empty.validate(), Err(RigAnimError::EmptySkeleton));

    let dup = HumanoidSkeleton {
        name: "dup".to_owned(),
        bones: vec![
            bone(HumanoidBone::Hips, None),
            bone(HumanoidBone::Hips, None),
        ],
    };
    assert_eq!(
        dup.validate(),
        Err(RigAnimError::DuplicateBone(HumanoidBone::Hips))
    );

    let unknown_parent = HumanoidSkeleton {
        name: "orphan".to_owned(),
        bones: vec![bone(HumanoidBone::Spine, Some(HumanoidBone::Hips))],
    };
    assert_eq!(
        unknown_parent.validate(),
        Err(RigAnimError::UnknownParent {
            bone: HumanoidBone::Spine,
            parent: HumanoidBone::Hips,
        })
    );

    // Self-loop cycle.
    let self_loop = HumanoidSkeleton {
        name: "self_loop".to_owned(),
        bones: vec![bone(HumanoidBone::Hips, Some(HumanoidBone::Hips))],
    };
    assert_eq!(
        self_loop.validate(),
        Err(RigAnimError::CycleDetected(HumanoidBone::Hips))
    );

    // 2-node cycle.
    let two_cycle = HumanoidSkeleton {
        name: "two_cycle".to_owned(),
        bones: vec![
            bone(HumanoidBone::Spine, Some(HumanoidBone::Chest)),
            bone(HumanoidBone::Chest, Some(HumanoidBone::Spine)),
        ],
    };
    assert!(matches!(
        two_cycle.validate(),
        Err(RigAnimError::CycleDetected(_))
    ));

    // 3-node cycle.
    let three_cycle = HumanoidSkeleton {
        name: "three_cycle".to_owned(),
        bones: vec![
            bone(HumanoidBone::Spine, Some(HumanoidBone::Chest)),
            bone(HumanoidBone::Chest, Some(HumanoidBone::Neck)),
            bone(HumanoidBone::Neck, Some(HumanoidBone::Spine)),
        ],
    };
    assert!(matches!(
        three_cycle.validate(),
        Err(RigAnimError::CycleDetected(_))
    ));

    // Bone-chain depth cap matches the 19-bone humanoid rig.
    assert_eq!(MAX_BONE_CHAIN_DEPTH, 19);
    assert_eq!(validate_bone_chain_depth_pure(0), Ok(0));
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
}

#[test]
fn bone_count_joint_limits_spring_and_blend_weight_bounds() {
    let skel = HumanoidSkeleton::standard_vrm_skeleton(1.65);
    assert_eq!(HumanoidBone::ALL.len(), 19);
    assert_eq!(skel.bones.len(), 19);
    assert!(skel.validate().is_ok());

    for slot in HumanoidBone::ALL {
        assert_eq!(
            HumanoidBone::from_humanoid_slot(slot.to_humanoid_slot()),
            Some(slot)
        );
    }

    // JointAngleLimits validation and normalization.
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
    assert_eq!(
        JointAngleLimits::new(500, -500),
        Err(RigAnimBoundsError::InvertedJointLimits {
            min_mrad: 500,
            max_mrad: -500,
        })
    );
    let raw_inverted = JointAngleLimits {
        min_mrad: 10_000,
        max_mrad: -10_000,
    };
    assert_eq!(raw_inverted.normalized(), (MIN_JOINT_MRAD, MAX_JOINT_MRAD));
    assert_eq!(clamp_global_mrad_pure(i32::MIN), MIN_JOINT_MRAD);
    assert_eq!(clamp_global_mrad_pure(i32::MAX), MAX_JOINT_MRAD);
    assert_eq!(clamp_spring_bps_pure(u16::MAX), RIG_BPS_SCALE);
    assert_eq!(
        clamp_joint_angle_mrad_pure(
            5_000,
            JointAngleLimits::new(-1_000, 1_000).expect("valid limits")
        ),
        1_000
    );

    // Extreme spring step stays overflow-free, bounded, and zeroes outward velocity at hard stop.
    let tight = JointAngleLimits::new(-500, 500).expect("valid tight limits");
    let stepped = step_spring_joint_pure(
        SpringJointState {
            angle_mrad: i32::MAX,
            velocity_mrad: i32::MAX,
        },
        i32::MAX,
        tight,
        u16::MAX,
        0,
    );
    assert_eq!(stepped.angle_mrad, 500);
    assert_eq!(stepped.velocity_mrad, 0);

    let mid_step = step_spring_joint_pure(
        SpringJointState {
            angle_mrad: 0,
            velocity_mrad: i32::MAX,
        },
        500,
        tight,
        1_000,
        0,
    );
    assert!(
        mid_step.velocity_mrad >= -MAX_SPRING_VELOCITY_MRAD_PER_STEP
            && mid_step.velocity_mrad <= MAX_SPRING_VELOCITY_MRAD_PER_STEP
    );

    // Blend weights clamp cleanly into [0, 1] and non-finite weights fall back to 0.0.
    let clip_a = build_stage3d_beat_clip("nod");
    let clip_b = build_stage3d_beat_clip("wave");
    let tree_nan = BlendTreeNode::Lerp1D {
        a: Box::new(BlendTreeNode::ClipSample {
            clip: clip_a.clone(),
            time_secs: 0.3,
        }),
        b: Box::new(BlendTreeNode::ClipSample {
            clip: clip_b.clone(),
            time_secs: 0.3,
        }),
        alpha: f32::NAN,
    };
    let tree_inf = BlendTreeNode::Lerp1D {
        a: Box::new(BlendTreeNode::ClipSample {
            clip: clip_a.clone(),
            time_secs: 0.3,
        }),
        b: Box::new(BlendTreeNode::ClipSample {
            clip: clip_b.clone(),
            time_secs: 0.3,
        }),
        alpha: f32::INFINITY,
    };
    let tree_zero = BlendTreeNode::ClipSample {
        clip: clip_a,
        time_secs: 0.3,
    };
    let eval_nan = evaluate_blend_tree(&tree_nan);
    let eval_inf = evaluate_blend_tree(&tree_inf);
    let eval_zero = evaluate_blend_tree(&tree_zero);
    // Overlapping bones clamp NaN/+Inf alpha to 0.0 (matching clip_a);
    // non-overlapping bones from clip_b pass through via Lerp1D's union rule.
    assert_eq!(eval_nan, eval_inf);
    for (bone, pose) in &eval_zero.poses {
        assert_eq!(eval_nan.poses.get(bone), Some(pose));
        assert_eq!(eval_inf.poses.get(bone), Some(pose));
    }

    // UpperBodyMask leaves lower-body bones untouched.
    let base_hip = TransformPose::from_translation(Vec3::new(0.0, 1.0, 0.0));
    let overlay_hip = TransformPose::from_translation(Vec3::new(9.0, 9.0, 9.0));
    let masked = evaluate_blend_tree(&BlendTreeNode::UpperBodyMask {
        base: Box::new(BlendTreeNode::ClipSample {
            clip: AnimationClip {
                name: "base".to_owned(),
                duration_secs: 1.0,
                looping: false,
                tracks: vec![BoneTrack {
                    bone: HumanoidBone::Hips,
                    keyframes: vec![AnimationKeyframe {
                        time_secs: 0.0,
                        local_pose: base_hip,
                    }],
                }],
            },
            time_secs: 0.0,
        }),
        overlay: Box::new(BlendTreeNode::ClipSample {
            clip: AnimationClip {
                name: "overlay".to_owned(),
                duration_secs: 1.0,
                looping: false,
                tracks: vec![BoneTrack {
                    bone: HumanoidBone::Hips,
                    keyframes: vec![AnimationKeyframe {
                        time_secs: 0.0,
                        local_pose: overlay_hip,
                    }],
                }],
            },
            time_secs: 0.0,
        }),
        weight: 2.0,
    });
    assert_eq!(masked.get(HumanoidBone::Hips), base_hip);
}

#[test]
fn nan_inf_pose_rejection_and_safe_math_fallbacks() {
    // Non-finite/non-positive skeleton scales fall back to 1.0m.
    let ref_skel = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    for bad_scale in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -2.5] {
        assert_eq!(HumanoidSkeleton::standard_vrm_skeleton(bad_scale), ref_skel);
    }

    // Degenerate and non-finite math primitives fall back safely.
    assert_eq!(Vec3::new(f32::NAN, 1.0, 0.0).normalize(), Vec3::ZERO);
    assert_eq!(Vec3::new(f32::INFINITY, 0.0, 0.0).normalize(), Vec3::ZERO);
    assert_eq!(Vec3::ZERO.normalize(), Vec3::ZERO);
    assert_eq!(
        Quat::from_axis_angle(Vec3::UNIT_Y, f32::NAN),
        Quat::IDENTITY
    );
    assert_eq!(
        Quat::from_axis_angle(Vec3::new(f32::INFINITY, 0.0, 0.0), 1.0),
        Quat::IDENTITY
    );
    assert_eq!(Quat::new(0.0, 0.0, 0.0, 0.0).normalize(), Quat::IDENTITY);
    assert_eq!(
        Quat::new(f32::NAN, 0.0, 0.0, 1.0).normalize(),
        Quat::IDENTITY
    );

    // Non-finite rest pose rejected by validate().
    let mut bad_rest = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    bad_rest.bones[0].rest_local_pose.translation.y = f32::NAN;
    assert!(matches!(
        bad_rest.validate(),
        Err(RigAnimError::NonFiniteTransform(_))
    ));

    // Non-finite local pose override rejected by compute_world_poses().
    let mut locals = BTreeMap::new();
    locals.insert(
        HumanoidBone::Spine,
        TransformPose::from_translation(Vec3::new(0.0, f32::INFINITY, 0.0)),
    );
    assert!(matches!(
        ref_skel.compute_world_poses(&locals),
        Err(RigAnimError::NonFiniteTransform(_))
    ));

    // Retarget rejects invalid duration, keyframe time, and non-finite pose.
    let target = HumanoidSkeleton::standard_vrm_skeleton(1.8);
    let bad_dur = AnimationClip {
        name: "bad_dur".to_owned(),
        duration_secs: -1.0,
        looping: false,
        tracks: Vec::new(),
    };
    assert!(matches!(
        retarget_clip(&ref_skel, &target, &bad_dur, &RetargetConfig::default()),
        Err(RigAnimError::InvalidClipDuration(_))
    ));

    let bad_kf_time = AnimationClip {
        name: "bad_kf_time".to_owned(),
        duration_secs: 1.0,
        looping: false,
        tracks: vec![BoneTrack {
            bone: HumanoidBone::Spine,
            keyframes: vec![AnimationKeyframe {
                time_secs: f32::NAN,
                local_pose: TransformPose::IDENTITY,
            }],
        }],
    };
    assert!(matches!(
        retarget_clip(&ref_skel, &target, &bad_kf_time, &RetargetConfig::default()),
        Err(RigAnimError::InvalidKeyframeTime(_))
    ));

    let bad_kf_pose = AnimationClip {
        name: "bad_kf_pose".to_owned(),
        duration_secs: 1.0,
        looping: false,
        tracks: vec![BoneTrack {
            bone: HumanoidBone::Spine,
            keyframes: vec![AnimationKeyframe {
                time_secs: 0.0,
                local_pose: TransformPose::from_translation(Vec3::new(f32::NEG_INFINITY, 0.0, 0.0)),
            }],
        }],
    };
    assert!(matches!(
        retarget_clip(&ref_skel, &target, &bad_kf_pose, &RetargetConfig::default()),
        Err(RigAnimError::NonFiniteTransform(_))
    ));

    // Retarget rejects skeleton with zero hip height.
    let mut flat = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    flat.bones[0].rest_local_pose.translation.y = 0.0;
    let valid_clip = build_stage3d_beat_clip("nod");
    assert!(matches!(
        retarget_clip(&flat, &target, &valid_clip, &RetargetConfig::default()),
        Err(RigAnimError::InvalidProportions(_))
    ));
}

#[test]
fn deterministic_fk_retarget_blend_and_json_roundtrip() {
    let src = HumanoidSkeleton::standard_vrm_skeleton(1.55);
    let dst = HumanoidSkeleton::standard_vrm_skeleton(1.85);
    let clip = build_stage3d_beat_clip("nod");
    let cfg = RetargetConfig {
        extract_root_motion: true,
        clamp_floor_y: true,
    };

    let r1 = retarget_clip(&src, &dst, &clip, &cfg).expect("retarget 1");
    let r2 = retarget_clip(&src, &dst, &clip, &cfg).expect("retarget 2");
    assert_eq!(r1, r2);
    assert!(r1.max_quat_norm_err < 1.0e-5);

    // No standalone hash digest is exposed; verify determinism via byte-identical JSON.
    let j1 = serde_json::to_string(&r1).expect("serialize 1");
    let round: ef_rig_anim::RetargetedClipResult = serde_json::from_str(&j1).expect("deserialize");
    let j2 = serde_json::to_string(&round).expect("serialize 2");
    assert_eq!(j1, j2);

    let world = dst.compute_world_poses(&BTreeMap::new()).expect("fk world");
    let caps1 = extract_cloth_collider_capsules(&dst, &world);
    let caps2 = extract_cloth_collider_capsules(&dst, &world);
    assert_eq!(caps1, caps2);
    assert_eq!(caps1.len(), 8);
    assert!(caps1.iter().all(|c| c.radius.is_finite() && c.radius > 0.0));
}
