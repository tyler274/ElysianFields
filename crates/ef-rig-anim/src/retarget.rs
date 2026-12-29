//! Proportion-scaled humanoid motion retargeter and deterministic root-motion extractor.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::RigAnimError;
use crate::math::{TransformPose, Vec3};
use crate::skeleton::{HumanoidBone, HumanoidSkeleton};

const MIN_HIP_HEIGHT: f32 = 1.0e-5;
const MIN_DT: f32 = 1.0e-6;

/// Single local-pose keyframe sample at `time_secs`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnimationKeyframe {
    pub time_secs: f32,
    pub local_pose: TransformPose,
}

/// Ordered keyframe curve targeting one [`HumanoidBone`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneTrack {
    pub bone: HumanoidBone,
    pub keyframes: Vec<AnimationKeyframe>,
}

/// Named animation clip containing per-bone local transform tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: String,
    pub duration_secs: f32,
    pub looping: bool,
    pub tracks: Vec<BoneTrack>,
}

/// Extracted deterministic root motion summary derived from the scaled `Hips` track.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct RootMotionDelta {
    pub total_translation: Vec3,
    pub yaw_radians: f32,
    pub max_speed_mps: f32,
}

/// Configuration options controlling retargeting post-processing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RetargetConfig {
    pub extract_root_motion: bool,
    pub clamp_floor_y: bool,
}

/// Output of [`retarget_clip`] including proportion ratio and unit-quaternion drift telemetry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetargetedClipResult {
    pub clip: AnimationClip,
    pub hip_scale_ratio: f32,
    pub root_motion: RootMotionDelta,
    pub max_quat_norm_err: f32,
}

/// Retargets `clip` from `source` proportions onto `target` proportions.
///
/// Scales `Hips` translation by `target.hip_height / source.hip_height`, re-anchors
/// non-root bone translations onto `target`'s rest offsets (preventing limb stretching),
/// normalizes every quaternion while recording `max_quat_norm_err`, and extracts a
/// deterministic [`RootMotionDelta`].
pub fn retarget_clip(
    source: &HumanoidSkeleton,
    target: &HumanoidSkeleton,
    clip: &AnimationClip,
    cfg: &RetargetConfig,
) -> Result<RetargetedClipResult, RigAnimError> {
    source.validate()?;
    target.validate()?;

    if !clip.duration_secs.is_finite() || clip.duration_secs < 0.0 {
        return Err(RigAnimError::InvalidClipDuration(format!(
            "clip '{}' duration_secs={} must be finite and >= 0",
            clip.name, clip.duration_secs
        )));
    }

    let source_props = source.proportions();
    let target_props = target.proportions();
    if !source_props.hip_height.is_finite() || source_props.hip_height <= MIN_HIP_HEIGHT {
        return Err(RigAnimError::InvalidProportions(
            "source skeleton hip_height must be finite and positive",
        ));
    }
    if !target_props.hip_height.is_finite() || target_props.hip_height <= MIN_HIP_HEIGHT {
        return Err(RigAnimError::InvalidProportions(
            "target skeleton hip_height must be finite and positive",
        ));
    }

    let hip_scale_ratio = target_props.hip_height / source_props.hip_height;
    let source_rest = source.rest_local_map();
    let target_rest = target.rest_local_map();

    let mut out_tracks = Vec::with_capacity(clip.tracks.len());
    let mut root_motion = RootMotionDelta::default();
    let mut max_quat_norm_err = 0.0_f32;
    let mut hips_track_index: Option<usize> = None;

    for track in &clip.tracks {
        let mut sorted = track.keyframes.clone();
        for (idx, kf) in sorted.iter().enumerate() {
            if !kf.time_secs.is_finite() || kf.time_secs < 0.0 {
                return Err(RigAnimError::InvalidKeyframeTime(format!(
                    "clip '{}' bone {:?} keyframe {idx} time_secs={} is invalid",
                    clip.name, track.bone, kf.time_secs
                )));
            }
            if !kf.local_pose.is_finite() {
                return Err(RigAnimError::NonFiniteTransform(format!(
                    "clip '{}' bone {:?} keyframe {idx}",
                    clip.name, track.bone
                )));
            }
        }
        sorted.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));

        let src_rest = source_rest
            .get(&track.bone)
            .copied()
            .unwrap_or(TransformPose::IDENTITY);
        let tgt_rest = target_rest
            .get(&track.bone)
            .copied()
            .unwrap_or(TransformPose::IDENTITY);

        let mut retargeted_kfs = Vec::with_capacity(sorted.len());

        if track.bone == HumanoidBone::Hips {
            let scaled_hips: Vec<AnimationKeyframe> = sorted
                .iter()
                .map(|kf| {
                    let q = kf.local_pose.rotation.normalize();
                    max_quat_norm_err = max_quat_norm_err.max((q.norm() - 1.0).abs());
                    AnimationKeyframe {
                        time_secs: kf.time_secs,
                        local_pose: TransformPose::new(
                            kf.local_pose.translation.scale(hip_scale_ratio),
                            q,
                            kf.local_pose.scale,
                        ),
                    }
                })
                .collect();

            root_motion = compute_root_motion(&scaled_hips);

            let first_t = scaled_hips
                .first()
                .map_or(Vec3::ZERO, |kf| kf.local_pose.translation);
            for kf in scaled_hips {
                let translation = if cfg.extract_root_motion {
                    Vec3::new(first_t.x, kf.local_pose.translation.y, first_t.z)
                } else {
                    kf.local_pose.translation
                };
                retargeted_kfs.push(AnimationKeyframe {
                    time_secs: kf.time_secs,
                    local_pose: TransformPose::new(
                        translation,
                        kf.local_pose.rotation,
                        kf.local_pose.scale,
                    ),
                });
            }
            hips_track_index = Some(out_tracks.len());
        } else {
            for kf in sorted {
                let q = kf.local_pose.rotation.normalize();
                max_quat_norm_err = max_quat_norm_err.max((q.norm() - 1.0).abs());
                let delta_t = kf
                    .local_pose
                    .translation
                    .sub(src_rest.translation)
                    .scale(hip_scale_ratio);
                let new_t = tgt_rest.translation.add(delta_t);
                retargeted_kfs.push(AnimationKeyframe {
                    time_secs: kf.time_secs,
                    local_pose: TransformPose::new(new_t, q, kf.local_pose.scale),
                });
            }
        }

        out_tracks.push(BoneTrack {
            bone: track.bone,
            keyframes: retargeted_kfs,
        });
    }

    if cfg.clamp_floor_y
        && let Some(hips_idx) = hips_track_index
    {
        clamp_hips_to_floor(target, &mut out_tracks, hips_idx)?;
    }

    Ok(RetargetedClipResult {
        clip: AnimationClip {
            name: clip.name.clone(),
            duration_secs: clip.duration_secs,
            looping: clip.looping,
            tracks: out_tracks,
        },
        hip_scale_ratio,
        root_motion,
        max_quat_norm_err,
    })
}

fn compute_root_motion(scaled_hips: &[AnimationKeyframe]) -> RootMotionDelta {
    if scaled_hips.len() < 2 {
        return RootMotionDelta::default();
    }

    let first = &scaled_hips[0];
    let last = &scaled_hips[scaled_hips.len() - 1];
    let total_translation = last
        .local_pose
        .translation
        .sub(first.local_pose.translation);
    let yaw_radians = wrap_angle_pi(
        last.local_pose.rotation.yaw_radians() - first.local_pose.rotation.yaw_radians(),
    );

    let mut max_speed_mps = 0.0_f32;
    for pair in scaled_hips.windows(2) {
        let dt = pair[1].time_secs - pair[0].time_secs;
        if dt.is_finite() && dt > MIN_DT {
            let dist = pair[1]
                .local_pose
                .translation
                .sub(pair[0].local_pose.translation)
                .length();
            let speed = dist / dt;
            if speed.is_finite() {
                max_speed_mps = max_speed_mps.max(speed);
            }
        }
    }

    RootMotionDelta {
        total_translation,
        yaw_radians,
        max_speed_mps,
    }
}

fn clamp_hips_to_floor(
    target: &HumanoidSkeleton,
    tracks: &mut [BoneTrack],
    hips_idx: usize,
) -> Result<(), RigAnimError> {
    let sample_times: Vec<f32> = tracks[hips_idx]
        .keyframes
        .iter()
        .map(|kf| kf.time_secs)
        .collect();

    for (kf_idx, &t) in sample_times.iter().enumerate() {
        let mut locals: BTreeMap<HumanoidBone, TransformPose> = BTreeMap::new();
        for track in tracks.iter() {
            if let Some(pose) = sample_track_at(&track.keyframes, t) {
                locals.insert(track.bone, pose);
            }
        }
        let world = target.compute_world_poses(&locals)?;
        let mut min_y = f32::INFINITY;
        for foot in [HumanoidBone::LeftFoot, HumanoidBone::RightFoot] {
            if let Some(pose) = world.get(&foot) {
                min_y = min_y.min(pose.translation.y);
            }
        }
        if min_y.is_finite() && min_y < 0.0 {
            tracks[hips_idx].keyframes[kf_idx].local_pose.translation.y += -min_y;
        }
    }
    Ok(())
}

pub(crate) fn sample_track_at(
    keyframes: &[AnimationKeyframe],
    time_secs: f32,
) -> Option<TransformPose> {
    if keyframes.is_empty() {
        return None;
    }
    if !time_secs.is_finite() || keyframes.len() == 1 || time_secs <= keyframes[0].time_secs {
        return Some(keyframes[0].local_pose);
    }
    let last = keyframes[keyframes.len() - 1];
    if time_secs >= last.time_secs {
        return Some(last.local_pose);
    }

    for pair in keyframes.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if time_secs >= a.time_secs && time_secs <= b.time_secs {
            let span = b.time_secs - a.time_secs;
            let alpha = if span > MIN_DT {
                (time_secs - a.time_secs) / span
            } else {
                0.0
            };
            return Some(a.local_pose.lerp(b.local_pose, alpha));
        }
    }
    Some(last.local_pose)
}

fn wrap_angle_pi(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let wrapped = (angle + PI).rem_euclid(TAU) - PI;
    if wrapped.is_finite() { wrapped } else { 0.0 }
}
