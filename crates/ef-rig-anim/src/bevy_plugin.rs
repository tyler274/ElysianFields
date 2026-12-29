//! Opt-in Bevy `0.20.1` plugin wiring [`HumanoidSkeleton`], [`BlendTreeNode`],
//! and [`retarget_clip`] into `bevy_animation` [`AnimationPlayer`] drivers and
//! `bevy_gltf` [`GltfAssetLabel`] scene references.

use std::collections::BTreeMap;

use bevy::animation::AnimationPlayer;
use bevy::app::{App, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gltf::GltfAssetLabel;
use bevy::math::{Quat as BevyQuat, Vec3 as BevyVec3};
use bevy::time::Time;
use bevy::transform::components::Transform;

use crate::blend_tree::{
    BlendTreeNode, BodyColliderCapsule, PoseFrame, build_stage3d_beat_clip, evaluate_blend_tree,
    extract_cloth_collider_capsules, sample_clip,
};
use crate::math::{Quat, TransformPose, Vec3};
use crate::retarget::{AnimationClip, RetargetConfig, retarget_clip};
use crate::skeleton::{HumanoidBone, HumanoidSkeleton};

const DEFAULT_HEADLESS_DT_SECS: f32 = 1.0 / 60.0;

/// Ordered [`Update`] sets registered by [`RigAnimBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RigAnimSystemSet {
    /// Drain clip registration, retargeting, and Stage3D gesture messages.
    ApplyRequests,
    /// Advance clip timers and evaluate blend trees into [`PoseFrame`] snapshots.
    EvaluateBlendTrees,
    /// Sync `bevy_animation` attachment flags, [`Transform`], and bone snapshots.
    SyncGltfDrivers,
}

/// ECS resource owning validated humanoid clips and default skeleton metadata.
#[derive(Resource, Debug, Clone)]
pub struct RigAnimRegistry {
    /// Default 19-bone humanoid VRM skeleton.
    pub default_skeleton: HumanoidSkeleton,
    /// Registered animation clips keyed by clip name.
    pub clips: BTreeMap<String, AnimationClip>,
    /// Most recent retarget or registration error message, if any.
    pub last_error: Option<String>,
    /// Total pose evaluations completed across all rigs.
    pub evaluated_frames: u64,
}

impl Default for RigAnimRegistry {
    fn default() -> Self {
        let mut clips = BTreeMap::new();
        let idle = build_stage3d_beat_clip("idle");
        clips.insert(idle.name.clone(), idle);
        Self {
            default_skeleton: HumanoidSkeleton::standard_vrm_skeleton(1.65),
            clips,
            last_error: None,
            evaluated_frames: 0,
        }
    }
}

/// ECS message inserting or replacing a clip in [`RigAnimRegistry`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct RegisterRigClipMessage(pub AnimationClip);

/// ECS message retargeting an [`AnimationClip`] from a source skeleton to a target skeleton.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct RetargetRigClipMessage {
    /// Source clip to retarget.
    pub clip: AnimationClip,
    /// Source humanoid skeleton proportions.
    pub source_skeleton: HumanoidSkeleton,
    /// Target humanoid skeleton proportions.
    pub target_skeleton: HumanoidSkeleton,
    /// Root-motion and floor-clamp configuration.
    pub config: RetargetConfig,
}

/// ECS message switching an actor rig to a Stage3D gesture clip built via
/// [`build_stage3d_beat_clip`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TriggerRigGestureMessage {
    /// Target actor identifier.
    pub actor_id: String,
    /// Stage3D gesture name (e.g., `"bow"`, `"wave"`, `"point"`).
    pub gesture: String,
}

/// ECS component binding a [`HumanoidSkeleton`] and optional [`BlendTreeNode`] to
/// Bevy `0.20.1` `bevy_gltf` / `bevy_animation` rig entities.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct HumanoidRigComponent {
    /// Stable actor identifier matching Stage3D rosters.
    pub actor_id: String,
    /// Validated 19-bone humanoid skeleton definition.
    pub skeleton: HumanoidSkeleton,
    /// Optional blend tree overriding single-clip playback.
    pub blend_tree: Option<BlendTreeNode>,
    /// Active clip name inside [`RigAnimRegistry`].
    pub active_clip_name: String,
    /// Current playback cursor in seconds.
    pub time_secs: f32,
    /// Playback speed multiplier (`>= 0.0`).
    pub playback_speed: f32,
    /// Most recently evaluated per-bone local pose frame.
    pub last_pose: PoseFrame,
    /// Cloth-collider capsules exported from the current pose.
    pub cloth_capsules: Vec<BodyColliderCapsule>,
    /// glTF scene asset label formatted from [`GltfAssetLabel::Scene`].
    pub gltf_scene_label: String,
    /// True when a Bevy [`AnimationPlayer`] component is present on this entity.
    pub animation_player_attached: bool,
}

impl HumanoidRigComponent {
    /// Creates a new humanoid rig component initialized to `skeleton` rest pose.
    #[must_use]
    pub fn new(actor_id: impl Into<String>, skeleton: HumanoidSkeleton) -> Self {
        let last_pose = PoseFrame::from_rest(&skeleton);
        Self {
            actor_id: actor_id.into(),
            skeleton,
            blend_tree: None,
            active_clip_name: "idle".to_owned(),
            time_secs: 0.0,
            playback_speed: 1.0,
            last_pose,
            cloth_capsules: Vec::new(),
            gltf_scene_label: default_gltf_scene_label(),
            animation_player_attached: false,
        }
    }
}

/// Summary component exposing skeleton proportions for UI/debug tooling.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct HumanoidBoneSnapshot {
    /// Total bone definitions present on the skeleton.
    pub bone_count: usize,
    /// Rest hip height in meters.
    pub hip_height: f32,
    /// Rest shoulder width in meters.
    pub shoulder_width: f32,
    /// Rest total height in meters.
    pub total_height: f32,
}

/// Returns the canonical Bevy `bevy_gltf` primary scene label (`"Scene0"`).
#[must_use]
pub fn default_gltf_scene_label() -> String {
    format!("{}", GltfAssetLabel::Scene(0))
}

/// Converts a pure-Rust [`Vec3`] to a Bevy math [`BevyVec3`].
#[must_use]
pub const fn rig_vec3_to_bevy(v: Vec3) -> BevyVec3 {
    BevyVec3::new(v.x, v.y, v.z)
}

/// Converts a pure-Rust [`Quat`] to a Bevy math [`BevyQuat`].
#[must_use]
pub const fn rig_quat_to_bevy(q: Quat) -> BevyQuat {
    BevyQuat::from_xyzw(q.x, q.y, q.z, q.w)
}

/// Converts a pure-Rust [`TransformPose`] into a Bevy [`Transform`].
#[must_use]
pub const fn rig_pose_to_transform(p: TransformPose) -> Transform {
    Transform {
        translation: rig_vec3_to_bevy(p.translation),
        rotation: rig_quat_to_bevy(p.rotation),
        scale: rig_vec3_to_bevy(p.scale),
    }
}

/// Opt-in Bevy `0.20.1` plugin integrating [`HumanoidSkeleton`] FK/blend trees with
/// `bevy_animation` and `bevy_gltf`.
#[derive(Debug, Default)]
pub struct RigAnimBevyPlugin;

impl Plugin for RigAnimBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RigAnimRegistry>()
            .add_message::<RegisterRigClipMessage>()
            .add_message::<RetargetRigClipMessage>()
            .add_message::<TriggerRigGestureMessage>()
            .configure_sets(
                Update,
                (
                    RigAnimSystemSet::ApplyRequests,
                    RigAnimSystemSet::EvaluateBlendTrees,
                    RigAnimSystemSet::SyncGltfDrivers,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    apply_rig_anim_messages.in_set(RigAnimSystemSet::ApplyRequests),
                    evaluate_humanoid_rig_system.in_set(RigAnimSystemSet::EvaluateBlendTrees),
                    sync_gltf_rig_drivers.in_set(RigAnimSystemSet::SyncGltfDrivers),
                ),
            );
    }
}

fn apply_rig_anim_messages(
    mut registry: ResMut<RigAnimRegistry>,
    mut register_reader: MessageReader<RegisterRigClipMessage>,
    mut retarget_reader: MessageReader<RetargetRigClipMessage>,
    mut gesture_reader: MessageReader<TriggerRigGestureMessage>,
    mut rigs: Query<&mut HumanoidRigComponent>,
) {
    for msg in register_reader.read() {
        registry.clips.insert(msg.0.name.clone(), msg.0.clone());
        registry.last_error = None;
    }

    for msg in retarget_reader.read() {
        match retarget_clip(
            &msg.source_skeleton,
            &msg.target_skeleton,
            &msg.clip,
            &msg.config,
        ) {
            Ok(result) => {
                registry.clips.insert(result.clip.name.clone(), result.clip);
                registry.last_error = None;
            }
            Err(err) => {
                registry.last_error = Some(err.to_string());
            }
        }
    }

    for msg in gesture_reader.read() {
        let clip = build_stage3d_beat_clip(&msg.gesture);
        let clip_name = clip.name.clone();
        registry.clips.insert(clip_name.clone(), clip);
        for mut rig in &mut rigs {
            if rig.actor_id == msg.actor_id {
                rig.active_clip_name = clip_name.clone();
                rig.time_secs = 0.0;
                rig.blend_tree = None;
            }
        }
    }
}

fn evaluate_humanoid_rig_system(
    time: Option<Res<Time>>,
    mut registry: ResMut<RigAnimRegistry>,
    mut rigs: Query<&mut HumanoidRigComponent>,
) {
    let dt_secs = time.map_or(DEFAULT_HEADLESS_DT_SECS, |t| {
        let secs = t.delta_secs();
        if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            DEFAULT_HEADLESS_DT_SECS
        }
    });

    for mut rig in &mut rigs {
        let speed = if rig.playback_speed.is_finite() {
            rig.playback_speed.max(0.0)
        } else {
            0.0
        };
        let next_time = if rig.time_secs.is_finite() {
            rig.time_secs + dt_secs * speed
        } else {
            0.0
        };
        rig.time_secs = if next_time.is_finite() {
            next_time
        } else {
            0.0
        };
        let pose = if let Some(node) = &rig.blend_tree {
            evaluate_blend_tree(node)
        } else if let Some(clip) = registry.clips.get(&rig.active_clip_name) {
            sample_clip(clip, rig.time_secs)
        } else {
            PoseFrame::from_rest(&rig.skeleton)
        };

        if let Ok(world_poses) = rig.skeleton.compute_world_poses(&pose.poses) {
            rig.cloth_capsules = extract_cloth_collider_capsules(&rig.skeleton, &world_poses);
        }
        rig.last_pose = pose;
        registry.evaluated_frames = registry.evaluated_frames.saturating_add(1);
    }
}

type GltfRigDriverItem<'a> = (
    &'a mut HumanoidRigComponent,
    Option<&'a mut Transform>,
    Option<&'a mut HumanoidBoneSnapshot>,
    Option<&'a AnimationPlayer>,
);

fn sync_gltf_rig_drivers(mut rigs: Query<GltfRigDriverItem<'_>>) {
    for (mut rig, transform, snapshot, player) in &mut rigs {
        rig.animation_player_attached = player.is_some();

        if let Some(mut tf) = transform {
            let hips = rig.last_pose.get(HumanoidBone::Hips);
            *tf = rig_pose_to_transform(hips);
        }

        if let Some(mut snap) = snapshot {
            let props = rig.skeleton.proportions();
            *snap = HumanoidBoneSnapshot {
                bone_count: rig.skeleton.bones.len(),
                hip_height: props.hip_height,
                shoulder_width: props.shoulder_width,
                total_height: props.total_height,
            };
        }
    }
}
