//! Deterministic rig-animation and VFX-summon binding contracts.

use ef_arena_table_ux::AnimClipState;
use ef_rig_anim::{
    AnimationClip, AnimationKeyframe, BoneTrack, HumanoidBone, PoseFrame, TransformPose, Vec3,
    sample_clip,
};
use ef_vfx_summon::{LinearColorRgba, SummonPhase};
use serde::{Deserialize, Serialize};

/// Canonical humanoid rig timing and secondary-physics profile for an [`AnimClipState`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigClipSpec {
    /// Logical clip identifier mapped onto humanoid rig tracks.
    pub clip_name: &'static str,
    /// Clip duration in seconds.
    pub duration_secs: f32,
    /// Whether playback wraps seamlessly upon reaching `duration_secs`.
    pub looping: bool,
    /// Primary humanoid bone driven for tabletop gesture emphasis.
    pub root_bone: HumanoidBone,
    /// Default vertical lift amplitude in meters during the clip.
    pub lift_amplitude: f32,
}

/// Maps an [`AnimClipState`] onto its deterministic [`RigClipSpec`].
#[must_use]
pub const fn rig_clip_spec(clip: AnimClipState) -> RigClipSpec {
    match clip {
        AnimClipState::SummonEntry => RigClipSpec {
            clip_name: "table_summon_entry",
            duration_secs: 0.90,
            looping: false,
            root_bone: HumanoidBone::Hips,
            lift_amplitude: 0.45,
        },
        AnimClipState::Idle => RigClipSpec {
            clip_name: "table_idle",
            duration_secs: 2.00,
            looping: true,
            root_bone: HumanoidBone::Chest,
            lift_amplitude: 0.04,
        },
        AnimClipState::CastChannel => RigClipSpec {
            clip_name: "table_cast_channel",
            duration_secs: 1.20,
            looping: true,
            root_bone: HumanoidBone::RightUpperArm,
            lift_amplitude: 0.10,
        },
        AnimClipState::AttackStrike => RigClipSpec {
            clip_name: "table_attack_strike",
            duration_secs: 0.55,
            looping: false,
            root_bone: HumanoidBone::Spine,
            lift_amplitude: 0.22,
        },
        AnimClipState::BlockBrace => RigClipSpec {
            clip_name: "table_block_brace",
            duration_secs: 0.65,
            looping: true,
            root_bone: HumanoidBone::LeftUpperArm,
            lift_amplitude: 0.08,
        },
        AnimClipState::TakeHit => RigClipSpec {
            clip_name: "table_take_hit",
            duration_secs: 0.40,
            looping: false,
            root_bone: HumanoidBone::Chest,
            lift_amplitude: 0.12,
        },
        AnimClipState::UltimateBurst => RigClipSpec {
            clip_name: "table_ultimate_burst",
            duration_secs: 1.40,
            looping: false,
            root_bone: HumanoidBone::Hips,
            lift_amplitude: 0.55,
        },
        AnimClipState::DestructionDissolve => RigClipSpec {
            clip_name: "table_destruction_dissolve",
            duration_secs: 0.60,
            looping: false,
            root_bone: HumanoidBone::Hips,
            lift_amplitude: 0.0,
        },
    }
}

/// Samples a deterministic procedural [`PoseFrame`] via `ef-rig-anim` for the given clip and time.
#[must_use]
pub fn sample_table_rig_pose(clip: AnimClipState, time_secs: f32) -> PoseFrame {
    let spec = rig_clip_spec(clip);
    let mid_time = spec.duration_secs * 0.5;
    let peak = TransformPose {
        translation: Vec3::new(0.0, spec.lift_amplitude, 0.0),
        ..TransformPose::IDENTITY
    };
    let anim = AnimationClip {
        name: spec.clip_name.to_owned(),
        duration_secs: spec.duration_secs,
        looping: spec.looping,
        tracks: vec![BoneTrack {
            bone: spec.root_bone,
            keyframes: vec![
                AnimationKeyframe {
                    time_secs: 0.0,
                    local_pose: TransformPose::IDENTITY,
                },
                AnimationKeyframe {
                    time_secs: mid_time,
                    local_pose: peak,
                },
                AnimationKeyframe {
                    time_secs: spec.duration_secs,
                    local_pose: if spec.looping {
                        TransformPose::IDENTITY
                    } else {
                        peak
                    },
                },
            ],
        }],
    };
    sample_clip(&anim, time_secs)
}

/// Descriptor summarizing how a card's `path_aura_id` binds into `ef-vfx-summon`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VfxAuraBinding {
    /// Canonical Path aura tag inherited from `Card3dEntity`.
    pub path_aura_id: String,
    /// Suggested initial summon sequence phase when spawning this aura.
    pub initial_phase: SummonPhase,
    /// Neutral HDR-safe linear accent preview validated via `LinearColorRgba::is_hdr_safe`.
    pub preview_tint: LinearColorRgba,
}

/// Builds a validated [`VfxAuraBinding`] from an aura tag and active animation clip.
#[must_use]
pub fn build_vfx_aura_binding(
    path_aura_id: impl Into<String>,
    clip: AnimClipState,
) -> VfxAuraBinding {
    let initial_phase = match clip {
        AnimClipState::SummonEntry => SummonPhase::CircleIgnite,
        AnimClipState::UltimateBurst => SummonPhase::BossRoar,
        AnimClipState::DestructionDissolve => SummonPhase::TabletopReturn,
        AnimClipState::Idle
        | AnimClipState::CastChannel
        | AnimClipState::AttackStrike
        | AnimClipState::BlockBrace
        | AnimClipState::TakeHit => SummonPhase::HologramRise,
    };
    VfxAuraBinding {
        path_aura_id: path_aura_id.into(),
        initial_phase,
        preview_tint: LinearColorRgba::new(1.0, 1.0, 1.0, 1.0),
    }
}
