//! Summon entry/idle/attack/dismiss choreography bridging `ef-vfx-timeline`,
//! `ef-vfx-summon::SummonPhase`, and Stage3D actor slots.

use ef_vfx_summon::SummonPhase;
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKeyframe, ChoreographyKind, ChoreographyPlayer,
    CompiledChoreography, KeyframeTrack, compile_choreography, validate_choreography,
};
use ef_vrm_stage::SpeakingState;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};
use crate::rig::{StageSlot, enforce_skip_pace};

/// Canonical high-level lifecycle beat for a summoned VRM character on the tabletop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonBeatKind {
    /// Card zooms in and holographic VRM avatar manifests onto the tabletop slot.
    Entry,
    /// Performer settles into looped idle stance with secondary cloth/hair motion.
    Idle,
    /// Signature attack, cast, or ultimate gesture beat.
    Attack,
    /// Avatar dissolves or retreats off the tabletop back to card anchor.
    Dismiss,
}

impl SummonBeatKind {
    /// All four summon lifecycle beats in canonical execution order.
    pub const ALL: [Self; 4] = [Self::Entry, Self::Idle, Self::Attack, Self::Dismiss];

    /// Stable machine-readable label for diagnostics and manifests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Entry => "entry",
            Self::Idle => "idle",
            Self::Attack => "attack",
            Self::Dismiss => "dismiss",
        }
    }
}

/// Synchronized beat binding one lifecycle stage to a Stage3D slot, speaking state,
/// and VFX summon phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummonBeatDescriptor {
    /// Lifecycle stage (`entry`, `idle`, `attack`, `dismiss`).
    pub beat: SummonBeatKind,
    /// Scheduled start offset in milliseconds from sequence start.
    pub start_ms: u64,
    /// Duration of this beat in milliseconds (`0` under `InstantTacticalSkip`).
    pub duration_ms: u64,
    /// Target Stage3D actor slot during this beat.
    pub stage_slot: StageSlot,
    /// Vocal speaking state assigned to the VRM actor during this beat.
    pub speaking_state: SpeakingState,
    /// Corresponding `ef-vfx-summon` holographic lifecycle phase.
    pub vfx_phase: SummonPhase,
}

/// Emitted choreography event pairing a compiled `ef-vfx-timeline` keyframe
/// with its resolved high-level summon beat and Stage3D actor slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonTimelineEvent {
    /// Lifecycle beat active when this event fires.
    pub beat: SummonBeatKind,
    /// Stage3D actor slot receiving the event.
    pub stage_slot: StageSlot,
    /// Actor speaking state at this event.
    pub speaking_state: SpeakingState,
    /// Underlying synchronized keyframe from `ef-vfx-timeline`.
    pub keyframe: ChoreographyKeyframe,
}

/// Digest-sealed summon choreography plan combining lifecycle beats and the
/// compiled `ef-vfx-timeline` sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonChoreographyPlan {
    /// Target Stage3D actor identifier.
    pub actor_id: String,
    /// Target tabletop card object identifier.
    pub object_id: u64,
    /// Primary Stage3D actor slot hosting the summon.
    pub primary_slot: StageSlot,
    /// Underlying choreography scenario kind.
    pub choreography_kind: ChoreographyKind,
    /// Applied animation pacing profile.
    pub pace_mode: AnimationPaceMode,
    /// Total duration of the compiled plan in milliseconds.
    pub total_duration_ms: u64,
    /// Priority-blocking duration in milliseconds (`0` for `InstantTacticalSkip`).
    pub blocking_duration_ms: u64,
    /// Ordered `entry -> idle -> attack -> dismiss` lifecycle beats.
    pub beats: Vec<SummonBeatDescriptor>,
    /// Underlying validated `ef-vfx-timeline` sequence.
    pub compiled_timeline: CompiledChoreography,
    /// Deterministic 64-bit FNV-1a integrity digest.
    pub digest: u64,
}

/// Compiles a deterministic `entry -> idle -> attack -> dismiss` choreography plan
/// backed by `ef-vfx-timeline::compile_choreography`.
pub fn build_summon_choreography_plan(
    actor_id: impl Into<String>,
    object_id: u64,
    primary_slot: StageSlot,
    choreography_kind: ChoreographyKind,
    pace_mode: AnimationPaceMode,
) -> Result<SummonChoreographyPlan> {
    let actor_id = actor_id.into();
    if actor_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier { field: "actor_id" });
    }

    let compiled_timeline = compile_choreography(choreography_kind, object_id, pace_mode);
    validate_choreography(&compiled_timeline)
        .map_err(|e| VrmSummonError::Timeline(e.to_string()))?;
    enforce_skip_pace(&compiled_timeline)?;

    let total_duration_ms = compiled_timeline.total_duration_ms;
    let blocking_duration_ms = compiled_timeline.blocking_duration_ms;

    let beats = build_lifecycle_beats(primary_slot, total_duration_ms, pace_mode);

    let mut plan = SummonChoreographyPlan {
        actor_id,
        object_id,
        primary_slot,
        choreography_kind,
        pace_mode,
        total_duration_ms,
        blocking_duration_ms,
        beats,
        compiled_timeline,
        digest: 0,
    };
    plan.digest = compute_plan_digest(&plan);
    Ok(plan)
}

/// Validates a [`SummonChoreographyPlan`] including skip-mode zero-blocking rules,
/// monotonic beat timestamps, underlying `ef-vfx-timeline` integrity, and FNV-1a digest.
pub fn validate_summon_choreography_plan(plan: &SummonChoreographyPlan) -> Result<()> {
    if plan.actor_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier { field: "actor_id" });
    }
    validate_choreography(&plan.compiled_timeline)
        .map_err(|e| VrmSummonError::Timeline(e.to_string()))?;
    enforce_skip_pace(&plan.compiled_timeline)?;

    if matches!(plan.pace_mode, AnimationPaceMode::InstantTacticalSkip)
        && (plan.blocking_duration_ms != 0 || plan.total_duration_ms != 0)
    {
        return Err(VrmSummonError::SkipAnimationBlocks {
            actual_ms: plan.blocking_duration_ms.max(plan.total_duration_ms),
        });
    }
    if plan.beats.len() != SummonBeatKind::ALL.len() {
        return Err(VrmSummonError::InvalidChoreographyPlan(format!(
            "expected {} lifecycle beats, found {}",
            SummonBeatKind::ALL.len(),
            plan.beats.len()
        )));
    }
    for (idx, (beat_desc, expected_kind)) in plan.beats.iter().zip(SummonBeatKind::ALL).enumerate()
    {
        if beat_desc.beat != expected_kind {
            return Err(VrmSummonError::InvalidChoreographyPlan(format!(
                "beat {idx} expected {:?}, found {:?}",
                expected_kind, beat_desc.beat
            )));
        }
        let end_ms = beat_desc.start_ms.saturating_add(beat_desc.duration_ms);
        if end_ms > plan.total_duration_ms {
            return Err(VrmSummonError::InvalidChoreographyPlan(format!(
                "beat {:?} ends at {end_ms} ms > total_duration_ms {} ms",
                beat_desc.beat, plan.total_duration_ms
            )));
        }
    }

    let expected = compute_plan_digest(plan);
    if plan.digest != expected {
        return Err(VrmSummonError::DigestMismatch {
            expected: plan.digest,
            computed: expected,
        });
    }

    Ok(())
}

/// Drives `plan` to completion through `ef_vfx_timeline::ChoreographyPlayer`
/// using fixed `step_ms` increments and returns every resolved [`SummonTimelineEvent`].
pub fn step_summon_choreography(
    plan: &SummonChoreographyPlan,
    step_ms: u64,
) -> Result<Vec<SummonTimelineEvent>> {
    validate_summon_choreography_plan(plan)?;
    let step = step_ms.max(1);
    let mut player = ChoreographyPlayer::new(plan.compiled_timeline.clone());
    let mut raw = Vec::new();
    raw.extend(player.step_ms(0));
    for _ in 0..10_000 {
        if player.is_finished() {
            break;
        }
        raw.extend(player.step_ms(step));
    }
    if !player.is_finished() {
        raw.extend(player.flush_remaining());
    }

    let events = raw
        .into_iter()
        .map(|kf| {
            let (beat, slot, speaking) = classify_keyframe(plan, &kf);
            SummonTimelineEvent {
                beat,
                stage_slot: slot,
                speaking_state: speaking,
                keyframe: kf,
            }
        })
        .collect();
    Ok(events)
}

fn build_lifecycle_beats(
    primary_slot: StageSlot,
    total_duration_ms: u64,
    pace_mode: AnimationPaceMode,
) -> Vec<SummonBeatDescriptor> {
    if matches!(pace_mode, AnimationPaceMode::InstantTacticalSkip) || total_duration_ms == 0 {
        return vec![
            SummonBeatDescriptor {
                beat: SummonBeatKind::Entry,
                start_ms: 0,
                duration_ms: 0,
                stage_slot: primary_slot,
                speaking_state: SpeakingState::Idle,
                vfx_phase: SummonPhase::Completed,
            },
            SummonBeatDescriptor {
                beat: SummonBeatKind::Idle,
                start_ms: 0,
                duration_ms: 0,
                stage_slot: primary_slot,
                speaking_state: SpeakingState::Idle,
                vfx_phase: SummonPhase::Completed,
            },
            SummonBeatDescriptor {
                beat: SummonBeatKind::Attack,
                start_ms: 0,
                duration_ms: 0,
                stage_slot: primary_slot,
                speaking_state: SpeakingState::Speaking,
                vfx_phase: SummonPhase::Completed,
            },
            SummonBeatDescriptor {
                beat: SummonBeatKind::Dismiss,
                start_ms: 0,
                duration_ms: 0,
                stage_slot: primary_slot,
                speaking_state: SpeakingState::Idle,
                vfx_phase: SummonPhase::Completed,
            },
        ];
    }

    // Partition duration deterministically: 30% entry, 20% idle, 30% attack, 20% dismiss.
    let total_128 = u128::from(total_duration_ms);
    let entry_ms = u64::try_from((total_128 * 30) / 100).unwrap_or(u64::MAX);
    let idle_ms = u64::try_from((total_128 * 20) / 100).unwrap_or(u64::MAX);
    let attack_ms = u64::try_from((total_128 * 30) / 100).unwrap_or(u64::MAX);
    let dismiss_ms = total_duration_ms
        .saturating_sub(entry_ms)
        .saturating_sub(idle_ms)
        .saturating_sub(attack_ms);

    let s_idle = entry_ms;
    let s_attack = s_idle.saturating_add(idle_ms);
    let s_dismiss = s_attack.saturating_add(attack_ms);

    vec![
        SummonBeatDescriptor {
            beat: SummonBeatKind::Entry,
            start_ms: 0,
            duration_ms: entry_ms,
            stage_slot: primary_slot,
            speaking_state: SpeakingState::Idle,
            vfx_phase: SummonPhase::HologramRise,
        },
        SummonBeatDescriptor {
            beat: SummonBeatKind::Idle,
            start_ms: s_idle,
            duration_ms: idle_ms,
            stage_slot: primary_slot,
            speaking_state: SpeakingState::Idle,
            vfx_phase: SummonPhase::CircleIgnite,
        },
        SummonBeatDescriptor {
            beat: SummonBeatKind::Attack,
            start_ms: s_attack,
            duration_ms: attack_ms,
            stage_slot: StageSlot::Center,
            speaking_state: SpeakingState::Speaking,
            vfx_phase: SummonPhase::BossRoar,
        },
        SummonBeatDescriptor {
            beat: SummonBeatKind::Dismiss,
            start_ms: s_dismiss,
            duration_ms: dismiss_ms,
            stage_slot: primary_slot,
            speaking_state: SpeakingState::Idle,
            vfx_phase: SummonPhase::TabletopReturn,
        },
    ]
}

fn classify_keyframe(
    plan: &SummonChoreographyPlan,
    kf: &ChoreographyKeyframe,
) -> (SummonBeatKind, StageSlot, SpeakingState) {
    let is_voice = matches!(kf.track, KeyframeTrack::VoiceLineCue { .. });
    if matches!(plan.pace_mode, AnimationPaceMode::InstantTacticalSkip) {
        let speaking = if is_voice {
            SpeakingState::Speaking
        } else {
            SpeakingState::Idle
        };
        return (SummonBeatKind::Dismiss, plan.primary_slot, speaking);
    }

    for desc in &plan.beats {
        let end = desc.start_ms.saturating_add(desc.duration_ms);
        if kf.time_ms <= end {
            let speaking = if is_voice {
                SpeakingState::Speaking
            } else {
                desc.speaking_state
            };
            return (desc.beat, desc.stage_slot, speaking);
        }
    }
    (
        SummonBeatKind::Dismiss,
        plan.primary_slot,
        SpeakingState::Idle,
    )
}

pub(crate) fn compute_plan_digest(plan: &SummonChoreographyPlan) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    hash_bytes(&mut h, plan.actor_id.as_bytes());
    hash_u64(&mut h, plan.object_id);
    hash_bytes(&mut h, plan.primary_slot.label().as_bytes());
    hash_bytes(&mut h, plan.choreography_kind.label().as_bytes());
    hash_bytes(&mut h, plan.pace_mode.label().as_bytes());
    hash_u64(&mut h, plan.total_duration_ms);
    hash_u64(&mut h, plan.blocking_duration_ms);
    hash_u64(&mut h, plan.compiled_timeline.digest);
    for beat in &plan.beats {
        hash_bytes(&mut h, beat.beat.label().as_bytes());
        hash_u64(&mut h, beat.start_ms);
        hash_u64(&mut h, beat.duration_ms);
        hash_bytes(&mut h, beat.stage_slot.label().as_bytes());
    }
    h
}

#[inline]
pub(crate) fn hash_bytes(state: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(0x0100_0000_01b3);
    }
}

#[inline]
pub(crate) fn hash_u64(state: &mut u64, val: u64) {
    hash_bytes(state, &val.to_le_bytes());
}
