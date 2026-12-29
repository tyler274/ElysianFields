//! Pure-Rust 19-bone humanoid VRM/glTF skeleton FK solver, proportion-scaled
//! motion retargeter, root-motion extractor, quaternion blend tree, cloth-collider
//! capsule exporter, and Stage3D beat clip builder.

#![forbid(unsafe_code)]

use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod blend_tree;
pub mod math;
pub mod retarget;
pub mod skeleton;
pub mod skeleton_joint_and_spring_clamp_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    HumanoidBoneSnapshot, HumanoidRigComponent, RegisterRigClipMessage, RetargetRigClipMessage,
    RigAnimBevyPlugin, RigAnimRegistry, RigAnimSystemSet, TriggerRigGestureMessage,
    default_gltf_scene_label, rig_pose_to_transform, rig_quat_to_bevy, rig_vec3_to_bevy,
};

pub use blend_tree::{
    BlendTreeNode, BodyColliderCapsule, PoseFrame, build_stage3d_beat_clip,
    build_stage3d_beat_clip_from_entry, evaluate_blend_tree, extract_cloth_collider_capsules,
    sample_clip,
};
pub use math::{Quat, TransformPose, Vec3};
pub use retarget::{
    AnimationClip, AnimationKeyframe, BoneTrack, RetargetConfig, RetargetedClipResult,
    RootMotionDelta, retarget_clip,
};
pub use skeleton::{BoneDef, HumanoidBone, HumanoidSkeleton, SkeletonProportions};
pub use skeleton_joint_and_spring_clamp_bounds::{
    JointAngleLimits, MAX_BONE_CHAIN_DEPTH, MAX_JOINT_MRAD, MAX_SPRING_VELOCITY_MRAD_PER_STEP,
    MIN_JOINT_MRAD, RIG_BPS_SCALE, RigAnimBoundsError, SpringJointState, clamp_global_mrad_pure,
    clamp_joint_angle_mrad_pure, clamp_spring_bps_pure, step_spring_joint_pure,
    validate_bone_chain_depth_pure,
};

/// Typed errors emitted by skeleton validation, FK solving, and clip retargeting.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RigAnimError {
    #[error("skeleton must contain at least one bone")]
    EmptySkeleton,
    #[error("duplicate humanoid bone slot {0:?}")]
    DuplicateBone(HumanoidBone),
    #[error("bone {bone:?} references unknown parent {parent:?}")]
    UnknownParent {
        bone: HumanoidBone,
        parent: HumanoidBone,
    },
    #[error("cycle detected in skeleton hierarchy involving bone {0:?}")]
    CycleDetected(HumanoidBone),
    #[error("non-finite transform encountered in {0}")]
    NonFiniteTransform(String),
    #[error("invalid skeleton proportions: {0}")]
    InvalidProportions(&'static str),
    #[error("invalid clip duration: {0}")]
    InvalidClipDuration(String),
    #[error("invalid keyframe timestamp: {0}")]
    InvalidKeyframeTime(String),
}
