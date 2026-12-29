//! G140 audit regression tests for `ef-rig-anim`.
//!
//! Covers bounded blend-tree recursion depth, finite cloth-collider capsule
//! radii on degenerate skeletons, constant-time root-motion yaw wrapping and
//! finite speed guards, and pure-ASCII / spoiler-safe bone identifiers.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_rig_anim::{
    AnimationClip, AnimationKeyframe, BlendTreeNode, BoneDef, BoneTrack, HumanoidBone,
    HumanoidSkeleton, Quat, RetargetConfig, TransformPose, Vec3, blend_tree::MAX_BLEND_TREE_DEPTH,
    build_stage3d_beat_clip, evaluate_blend_tree, extract_cloth_collider_capsules, retarget_clip,
};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

#[test]
fn blend_tree_enforces_max_recursion_depth() {
    let mut node = BlendTreeNode::ClipSample {
        clip: build_stage3d_beat_clip("idle"),
        time_secs: 0.25,
    };
    for _ in 0..=MAX_BLEND_TREE_DEPTH + 4 {
        node = BlendTreeNode::Lerp1D {
            a: Box::new(node),
            b: Box::new(BlendTreeNode::ClipSample {
                clip: build_stage3d_beat_clip("nod"),
                time_secs: 0.1,
            }),
            alpha: 0.5,
        };
    }
    let frame = evaluate_blend_tree(&node);
    // Leaves strictly past MAX_BLEND_TREE_DEPTH return empty PoseFrame safely.
    assert!(frame.poses.values().all(|p| p.is_finite()));
}

#[test]
fn retarget_root_motion_speed_and_yaw_stay_finite_on_extreme_translation() {
    let src = HumanoidSkeleton::standard_vrm_skeleton(1.65);
    let tgt = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    let clip = AnimationClip {
        name: "extreme".to_owned(),
        duration_secs: 1.0,
        looping: false,
        tracks: vec![BoneTrack {
            bone: HumanoidBone::Hips,
            keyframes: vec![
                AnimationKeyframe {
                    time_secs: 0.0,
                    local_pose: TransformPose::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE),
                },
                AnimationKeyframe {
                    time_secs: 1.0e-5,
                    local_pose: TransformPose::new(
                        Vec3::new(1.0e35, 0.0, 0.0),
                        Quat::from_axis_angle(Vec3::UNIT_Y, 1.2),
                        Vec3::ONE,
                    ),
                },
            ],
        }],
    };
    let res = retarget_clip(&src, &tgt, &clip, &RetargetConfig::default()).expect("retarget ok");
    assert!(res.root_motion.max_speed_mps.is_finite());
    assert!(res.root_motion.yaw_radians.is_finite());
}

#[test]
fn cloth_collider_capsules_stay_finite_on_nan_skeleton_height() {
    let skel = HumanoidSkeleton {
        name: "degenerate".to_owned(),
        bones: vec![BoneDef {
            slot: HumanoidBone::Head,
            parent: None,
            rest_local_pose: TransformPose::new(
                Vec3::new(0.0, f32::NAN, 0.0),
                Quat::IDENTITY,
                Vec3::ONE,
            ),
        }],
    };
    let mut world = BTreeMap::new();
    world.insert(
        HumanoidBone::Head,
        TransformPose::new(Vec3::new(0.0, 1.5, 0.0), Quat::IDENTITY, Vec3::ONE),
    );
    let caps = extract_cloth_collider_capsules(&skel, &world);
    assert_eq!(caps.len(), 1);
    assert!(caps[0].radius.is_finite());
    assert!(caps[0].end.is_finite());
}

#[test]
fn bone_names_and_clips_are_ascii_and_spoiler_free() {
    let forbidden = gated_token();
    for bone in HumanoidBone::ALL {
        let name = bone.as_str();
        assert!(name.is_ascii());
        assert!(!name.to_ascii_lowercase().contains(&forbidden));
    }
    for gesture in [
        "nod", "wave", "bow", "shrug", "think", "gasp", "cheer", "idle",
    ] {
        let clip = build_stage3d_beat_clip(gesture);
        assert!(clip.name.is_ascii());
        assert!(!clip.name.to_ascii_lowercase().contains(&forbidden));
    }
}
