//! Clip sampling, quaternion blend tree evaluation, cloth-collider capsule export,
//! and Stage3D beat gesture clip builder.

use std::collections::{BTreeMap, BTreeSet};

use ef_cloth_hair_sim::BodyCapsule;
use ef_stage3d_core::{BeatEntry, Mood, Pace, map_beat_to_vrm_pose};
use serde::{Deserialize, Serialize};

use crate::math::{Quat, TransformPose, Vec3, clamp01};
use crate::retarget::{AnimationClip, AnimationKeyframe, BoneTrack, sample_track_at};
use crate::skeleton::{HumanoidBone, HumanoidSkeleton};

/// Evaluated per-bone local transform frame produced by sampling or blending.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PoseFrame {
    pub poses: BTreeMap<HumanoidBone, TransformPose>,
}

impl PoseFrame {
    /// Creates an empty pose frame.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            poses: BTreeMap::new(),
        }
    }

    /// Creates a pose frame initialized to the skeleton's rest local transforms.
    #[must_use]
    pub fn from_rest(skeleton: &HumanoidSkeleton) -> Self {
        Self {
            poses: skeleton.rest_local_map(),
        }
    }

    /// Returns the pose for `bone`, falling back to [`TransformPose::IDENTITY`].
    #[must_use]
    pub fn get(&self, bone: HumanoidBone) -> TransformPose {
        self.poses
            .get(&bone)
            .copied()
            .unwrap_or(TransformPose::IDENTITY)
    }
}

/// Samples `clip` at `time_secs` using linear translation/scale and quaternion slerp.
#[must_use]
pub fn sample_clip(clip: &AnimationClip, time_secs: f32) -> PoseFrame {
    let t = normalize_sample_time(time_secs, clip.duration_secs, clip.looping);
    let mut poses = BTreeMap::new();

    for track in &clip.tracks {
        if track.keyframes.is_empty() {
            continue;
        }
        let sorted = if is_sorted_by_time(&track.keyframes) {
            None
        } else {
            let mut copy = track.keyframes.clone();
            copy.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
            Some(copy)
        };
        let slice = sorted.as_deref().unwrap_or(&track.keyframes);
        if let Some(pose) = sample_track_at(slice, t) {
            poses.insert(track.bone, pose);
        }
    }

    PoseFrame { poses }
}

/// Composable pose blend tree node evaluated deterministically to a [`PoseFrame`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlendTreeNode {
    /// Leaf node sampling an [`AnimationClip`] at `time_secs`.
    ClipSample { clip: AnimationClip, time_secs: f32 },
    /// Full-body linear/slerp interpolation between `a` and `b` using clamped `alpha`.
    Lerp1D {
        a: Box<BlendTreeNode>,
        b: Box<BlendTreeNode>,
        alpha: f32,
    },
    /// Layered blend replacing only upper-body bones (`spine`, `chest`, `neck`, `head`, arms).
    UpperBodyMask {
        base: Box<BlendTreeNode>,
        overlay: Box<BlendTreeNode>,
        weight: f32,
    },
}

/// Hard recursion ceiling enforced when evaluating nested [`BlendTreeNode`] trees.
pub const MAX_BLEND_TREE_DEPTH: usize = 32;

/// Evaluates a [`BlendTreeNode`] hierarchy into a single deterministic [`PoseFrame`].
#[must_use]
pub fn evaluate_blend_tree(node: &BlendTreeNode) -> PoseFrame {
    evaluate_blend_tree_bounded(node, 0)
}

fn evaluate_blend_tree_bounded(node: &BlendTreeNode, depth: usize) -> PoseFrame {
    if depth >= MAX_BLEND_TREE_DEPTH {
        return PoseFrame::new();
    }
    match node {
        BlendTreeNode::ClipSample { clip, time_secs } => sample_clip(clip, *time_secs),
        BlendTreeNode::Lerp1D { a, b, alpha } => {
            let fa = evaluate_blend_tree_bounded(a, depth + 1);
            let fb = evaluate_blend_tree_bounded(b, depth + 1);
            let t = clamp01(*alpha);
            let mut keys = BTreeSet::new();
            keys.extend(fa.poses.keys().copied());
            keys.extend(fb.poses.keys().copied());

            let mut poses = BTreeMap::new();
            for bone in keys {
                let pose = match (fa.poses.get(&bone).copied(), fb.poses.get(&bone).copied()) {
                    (Some(pa), Some(pb)) => pa.lerp(pb, t),
                    (Some(pa), None) => pa,
                    (None, Some(pb)) => pb,
                    (None, None) => continue,
                };
                poses.insert(bone, pose);
            }
            PoseFrame { poses }
        }
        BlendTreeNode::UpperBodyMask {
            base,
            overlay,
            weight,
        } => {
            let f_base = evaluate_blend_tree_bounded(base, depth + 1);
            let f_overlay = evaluate_blend_tree_bounded(overlay, depth + 1);
            let w = clamp01(*weight);

            let mut poses = f_base.poses;
            for (bone, overlay_pose) in f_overlay.poses {
                if !bone.is_upper_body() {
                    continue;
                }
                let blended = match poses.get(&bone).copied() {
                    Some(base_pose) => base_pose.lerp(overlay_pose, w),
                    None => overlay_pose,
                };
                poses.insert(bone, blended);
            }
            PoseFrame { poses }
        }
    }
}

/// Bone-bound body capsule exported for `ef-cloth-hair-sim` SDF collision checks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BodyColliderCapsule {
    pub bone: HumanoidBone,
    pub start: Vec3,
    pub end: Vec3,
    pub radius: f32,
}

impl BodyColliderCapsule {
    /// Converts this bone capsule directly into an [`ef_cloth_hair_sim::BodyCapsule`].
    #[must_use]
    pub const fn to_sim_capsule(self) -> BodyCapsule {
        BodyCapsule {
            center_a: self.start.to_array(),
            center_b: self.end.to_array(),
            radius: self.radius,
        }
    }
}

/// Extracts hips, torso, head, and upper/lower leg collider capsules from FK world poses.
#[must_use]
pub fn extract_cloth_collider_capsules(
    skeleton: &HumanoidSkeleton,
    world_poses: &BTreeMap<HumanoidBone, TransformPose>,
) -> Vec<BodyColliderCapsule> {
    let raw_height = skeleton.proportions().total_height;
    let unit = if raw_height.is_finite() {
        raw_height.max(0.1)
    } else {
        1.0
    };
    let mut capsules = Vec::with_capacity(8);

    let push_segment = |out: &mut Vec<BodyColliderCapsule>,
                        bone: HumanoidBone,
                        to_bone: HumanoidBone,
                        radius_factor: f32| {
        if let (Some(a), Some(b)) = (world_poses.get(&bone), world_poses.get(&to_bone)) {
            out.push(BodyColliderCapsule {
                bone,
                start: a.translation,
                end: b.translation,
                radius: (radius_factor * unit).max(0.005),
            });
        }
    };

    push_segment(
        &mut capsules,
        HumanoidBone::Hips,
        HumanoidBone::Spine,
        0.085,
    );
    push_segment(
        &mut capsules,
        HumanoidBone::Spine,
        HumanoidBone::Chest,
        0.090,
    );
    push_segment(
        &mut capsules,
        HumanoidBone::Chest,
        HumanoidBone::Neck,
        0.080,
    );

    if let Some(head) = world_poses.get(&HumanoidBone::Head) {
        let crown =
            head.translation
                .add(head.rotation.rotate_vec3(Vec3::new(0.0, 0.105 * unit, 0.0)));
        capsules.push(BodyColliderCapsule {
            bone: HumanoidBone::Head,
            start: head.translation,
            end: crown,
            radius: (0.062 * unit).max(0.005),
        });
    }

    push_segment(
        &mut capsules,
        HumanoidBone::LeftUpperLeg,
        HumanoidBone::LeftLowerLeg,
        0.052,
    );
    push_segment(
        &mut capsules,
        HumanoidBone::LeftLowerLeg,
        HumanoidBone::LeftFoot,
        0.038,
    );
    push_segment(
        &mut capsules,
        HumanoidBone::RightUpperLeg,
        HumanoidBone::RightLowerLeg,
        0.052,
    );
    push_segment(
        &mut capsules,
        HumanoidBone::RightLowerLeg,
        HumanoidBone::RightFoot,
        0.038,
    );

    capsules
}

/// Builds a deterministic upper-body gesture clip for a Stage3D performance cue name.
#[must_use]
pub fn build_stage3d_beat_clip(gesture: &str) -> AnimationClip {
    let key = gesture.trim().to_ascii_lowercase().replace(['-', ' '], "_");

    match key.as_str() {
        "nod" | "agree" => AnimationClip {
            name: "stage3d_nod".to_owned(),
            duration_secs: 0.9,
            looping: false,
            tracks: vec![
                rot_track(
                    HumanoidBone::Neck,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.35, Quat::from_euler_xyz(0.14, 0.0, 0.0)),
                        (0.9, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.35, Quat::from_euler_xyz(0.28, 0.0, 0.0)),
                        (0.65, Quat::from_euler_xyz(0.10, 0.0, 0.0)),
                        (0.9, Quat::IDENTITY),
                    ],
                ),
            ],
        },
        "shake_head" | "disagree" | "deny" => AnimationClip {
            name: "stage3d_shake_head".to_owned(),
            duration_secs: 1.0,
            looping: false,
            tracks: vec![rot_track(
                HumanoidBone::Head,
                &[
                    (0.0, Quat::IDENTITY),
                    (0.25, Quat::from_euler_xyz(0.0, 0.34, 0.0)),
                    (0.55, Quat::from_euler_xyz(0.0, -0.34, 0.0)),
                    (0.80, Quat::from_euler_xyz(0.0, 0.16, 0.0)),
                    (1.0, Quat::IDENTITY),
                ],
            )],
        },
        "wave" | "greet" => AnimationClip {
            name: "stage3d_wave".to_owned(),
            duration_secs: 1.4,
            looping: true,
            tracks: vec![
                rot_track(
                    HumanoidBone::RightUpperArm,
                    &[
                        (0.0, Quat::from_euler_xyz(0.0, 0.0, -0.95)),
                        (0.7, Quat::from_euler_xyz(0.0, 0.0, -1.05)),
                        (1.4, Quat::from_euler_xyz(0.0, 0.0, -0.95)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightLowerArm,
                    &[
                        (0.0, Quat::from_euler_xyz(0.0, 0.0, -1.25)),
                        (0.35, Quat::from_euler_xyz(0.0, 0.0, -1.65)),
                        (0.70, Quat::from_euler_xyz(0.0, 0.0, -1.15)),
                        (1.05, Quat::from_euler_xyz(0.0, 0.0, -1.65)),
                        (1.4, Quat::from_euler_xyz(0.0, 0.0, -1.25)),
                    ],
                ),
            ],
        },
        "point" | "accuse" => AnimationClip {
            name: "stage3d_point".to_owned(),
            duration_secs: 1.0,
            looping: false,
            tracks: vec![
                rot_track(
                    HumanoidBone::Chest,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.3, Quat::from_euler_xyz(0.0, 0.18, 0.0)),
                        (1.0, Quat::from_euler_xyz(0.0, 0.12, 0.0)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightUpperArm,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.3, Quat::from_euler_xyz(-1.35, 0.0, 0.0)),
                        (1.0, Quat::from_euler_xyz(-1.35, 0.0, 0.0)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightLowerArm,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.3, Quat::from_euler_xyz(-0.08, 0.0, 0.0)),
                        (1.0, Quat::from_euler_xyz(-0.08, 0.0, 0.0)),
                    ],
                ),
            ],
        },
        "bow" => AnimationClip {
            name: "stage3d_bow".to_owned(),
            duration_secs: 1.4,
            looping: false,
            tracks: vec![
                rot_track(
                    HumanoidBone::Spine,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.5, Quat::from_euler_xyz(0.36, 0.0, 0.0)),
                        (0.9, Quat::from_euler_xyz(0.36, 0.0, 0.0)),
                        (1.4, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Chest,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.5, Quat::from_euler_xyz(0.24, 0.0, 0.0)),
                        (0.9, Quat::from_euler_xyz(0.24, 0.0, 0.0)),
                        (1.4, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.5, Quat::from_euler_xyz(0.18, 0.0, 0.0)),
                        (1.4, Quat::IDENTITY),
                    ],
                ),
            ],
        },
        "shrug" => AnimationClip {
            name: "stage3d_shrug".to_owned(),
            duration_secs: 1.0,
            looping: false,
            tracks: vec![
                rot_track(
                    HumanoidBone::LeftShoulder,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.35, Quat::from_euler_xyz(0.0, 0.0, 0.25)),
                        (1.0, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightShoulder,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.35, Quat::from_euler_xyz(0.0, 0.0, -0.25)),
                        (1.0, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.35, Quat::from_euler_xyz(0.0, 0.0, 0.14)),
                        (1.0, Quat::IDENTITY),
                    ],
                ),
            ],
        },
        "think" | "ponder" => AnimationClip {
            name: "stage3d_think".to_owned(),
            duration_secs: 1.6,
            looping: true,
            tracks: vec![
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::from_euler_xyz(0.08, -0.06, -0.10)),
                        (0.8, Quat::from_euler_xyz(0.12, 0.05, -0.14)),
                        (1.6, Quat::from_euler_xyz(0.08, -0.06, -0.10)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightUpperArm,
                    &[
                        (0.0, Quat::from_euler_xyz(-0.95, 0.15, 0.25)),
                        (1.6, Quat::from_euler_xyz(-0.95, 0.15, 0.25)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightLowerArm,
                    &[
                        (0.0, Quat::from_euler_xyz(-1.75, 0.0, 0.0)),
                        (1.6, Quat::from_euler_xyz(-1.75, 0.0, 0.0)),
                    ],
                ),
            ],
        },
        "gasp" | "recoil" | "surprised" => AnimationClip {
            name: "stage3d_gasp".to_owned(),
            duration_secs: 0.85,
            looping: false,
            tracks: vec![
                rot_track(
                    HumanoidBone::Chest,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.2, Quat::from_euler_xyz(-0.22, 0.0, 0.0)),
                        (0.85, Quat::from_euler_xyz(-0.08, 0.0, 0.0)),
                    ],
                ),
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::IDENTITY),
                        (0.2, Quat::from_euler_xyz(-0.16, 0.0, 0.0)),
                        (0.85, Quat::IDENTITY),
                    ],
                ),
            ],
        },
        "cheer" | "celebrate" | "joy" => AnimationClip {
            name: "stage3d_cheer".to_owned(),
            duration_secs: 1.2,
            looping: true,
            tracks: vec![
                rot_track(
                    HumanoidBone::LeftUpperArm,
                    &[
                        (0.0, Quat::from_euler_xyz(0.0, 0.0, 1.35)),
                        (0.6, Quat::from_euler_xyz(0.0, 0.0, 1.55)),
                        (1.2, Quat::from_euler_xyz(0.0, 0.0, 1.35)),
                    ],
                ),
                rot_track(
                    HumanoidBone::RightUpperArm,
                    &[
                        (0.0, Quat::from_euler_xyz(0.0, 0.0, -1.35)),
                        (0.6, Quat::from_euler_xyz(0.0, 0.0, -1.55)),
                        (1.2, Quat::from_euler_xyz(0.0, 0.0, -1.35)),
                    ],
                ),
            ],
        },
        _ => AnimationClip {
            name: "stage3d_idle".to_owned(),
            duration_secs: 2.0,
            looping: true,
            tracks: vec![
                rot_track(
                    HumanoidBone::Spine,
                    &[
                        (0.0, Quat::IDENTITY),
                        (1.0, Quat::from_euler_xyz(0.03, 0.0, 0.0)),
                        (2.0, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Chest,
                    &[
                        (0.0, Quat::IDENTITY),
                        (1.0, Quat::from_euler_xyz(0.025, 0.0, 0.0)),
                        (2.0, Quat::IDENTITY),
                    ],
                ),
                rot_track(
                    HumanoidBone::Head,
                    &[
                        (0.0, Quat::IDENTITY),
                        (1.0, Quat::from_euler_xyz(-0.02, 0.0, 0.0)),
                        (2.0, Quat::IDENTITY),
                    ],
                ),
            ],
        },
    }
}

/// Typed Stage3D adapter building a body clip modulated by [`ef_stage3d_core::BeatEntry`]
/// mood, pace, non-verbal tags, and mapped VRM head posture hints.
#[must_use]
pub fn build_stage3d_beat_clip_from_entry(beat: &BeatEntry) -> AnimationClip {
    let gesture = infer_gesture_from_beat(beat);
    let mut clip = build_stage3d_beat_clip(gesture);

    let target_duration = match beat.pace {
        Pace::Slow => 1.6,
        Pace::Normal => 1.0,
        Pace::Fast => 0.65,
    };
    if clip.duration_secs > 1.0e-6 {
        let time_scale = target_duration / clip.duration_secs;
        for track in &mut clip.tracks {
            for kf in &mut track.keyframes {
                kf.time_secs *= time_scale;
            }
        }
        clip.duration_secs = target_duration;
    }

    let vrm_pose = map_beat_to_vrm_pose(beat);
    let head_offset = Quat::from_euler_xyz(
        vrm_pose.head_nod_deg.to_radians(),
        0.0,
        vrm_pose.head_tilt_deg.to_radians(),
    );

    if let Some(head_track) = clip
        .tracks
        .iter_mut()
        .find(|t| t.bone == HumanoidBone::Head)
    {
        for kf in &mut head_track.keyframes {
            kf.local_pose.rotation = kf.local_pose.rotation.mul(head_offset).normalize();
        }
    } else {
        clip.tracks.push(rot_track(
            HumanoidBone::Head,
            &[(0.0, head_offset), (clip.duration_secs, head_offset)],
        ));
    }

    clip
}

fn infer_gesture_from_beat(beat: &BeatEntry) -> &'static str {
    for raw_tag in &beat.nv_tags {
        let tag = raw_tag
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();
        if tag.contains("gasp") || tag.contains("shock") || tag.contains("startl") {
            return "gasp";
        }
        if tag.contains("wave") || tag.contains("greet") {
            return "wave";
        }
        if tag.contains("nod") {
            return "nod";
        }
        if tag.contains("shrug") {
            return "shrug";
        }
        if tag.contains("laugh") || tag.contains("cheer") {
            return "cheer";
        }
    }

    match beat.mood {
        Mood::Neutral => "idle",
        Mood::Relief => "nod",
        Mood::Suspicion => "think",
        Mood::Joy => "cheer",
        Mood::Fear => "gasp",
        Mood::Anger => "point",
        Mood::Sadness => "bow",
    }
}

fn rot_track(bone: HumanoidBone, keys: &[(f32, Quat)]) -> BoneTrack {
    BoneTrack {
        bone,
        keyframes: keys
            .iter()
            .map(|&(time_secs, rotation)| AnimationKeyframe {
                time_secs,
                local_pose: TransformPose::from_rotation(rotation.normalize()),
            })
            .collect(),
    }
}

fn normalize_sample_time(time_secs: f32, duration_secs: f32, looping: bool) -> f32 {
    if !time_secs.is_finite() || !duration_secs.is_finite() || duration_secs <= 0.0 {
        return 0.0;
    }
    if looping {
        time_secs.rem_euclid(duration_secs)
    } else {
        time_secs.clamp(0.0, duration_secs)
    }
}

fn is_sorted_by_time(keyframes: &[AnimationKeyframe]) -> bool {
    keyframes
        .windows(2)
        .all(|pair| pair[0].time_secs <= pair[1].time_secs)
}
