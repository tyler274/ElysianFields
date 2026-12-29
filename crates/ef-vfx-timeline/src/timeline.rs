//! Deterministic synchronized keyframe choreography engine binding 3D rig clips,
//! holographic VFX shader phases, camera beats, SFX cues, and voice-line triggers.

use ef_arena_table_ux::{AnimClipState, CameraFocusTarget, SfxCue};
use ef_bevy_table_3d::rig_clip_spec;
use ef_mtg_rules::ObjectId;
use ef_vfx_summon::SummonPhase;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default duration scale factor applied under [`AnimationPaceMode::FastTurbo`].
pub const FAST_TURBO_SCALE: f64 = 0.35;

/// Default music bus sidechain attenuation (dB) during voiced or high-impact cut-ins.
pub const DEFAULT_VOICE_DUCK_DB: f32 = -6.0;

/// Canonical shader identifier for the rotating Path summoning circle pass.
pub const SHADER_SUMMON_CIRCLE: &str = "summon_circle";

/// Canonical shader identifier for the holographic Fresnel/dissolve character avatar pass.
pub const SHADER_HOLOGRAM_AVATAR: &str = "hologram_avatar";

/// Canonical shader identifier for the weakness-break / phase-shift impact flash pass.
pub const SHADER_WEAKNESS_BREAK_FLASH: &str = "weakness_break_flash";

/// Canonical boss phase crossfade stinger identifier.
pub const BOSS_PHASE_TWO_STINGER_ID: &str = "boss-phase-2-shift";

/// User-selectable animation pacing profile trading spectacle for competitive turn speed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum AnimationPaceMode {
    /// Full theatrical presentation timing (`1.0x` duration).
    #[default]
    Cinematic,
    /// Accelerated snappy timing (`0.35x` duration) retaining every beat in order.
    FastTurbo,
    /// Zero blocking delay (`0 ms`) while applying final visual state plus a compact chime.
    InstantTacticalSkip,
}

impl AnimationPaceMode {
    /// All supported pace modes in canonical progression order.
    pub const ALL: [Self; 3] = [Self::Cinematic, Self::FastTurbo, Self::InstantTacticalSkip];

    /// Multiplicative duration factor applied to cinematic base timestamps.
    #[must_use]
    pub const fn duration_scale(self) -> f64 {
        match self {
            Self::Cinematic => 1.0,
            Self::FastTurbo => FAST_TURBO_SCALE,
            Self::InstantTacticalSkip => 0.0,
        }
    }

    /// Returns `true` when this mode blocks priority or turn progression during playback.
    #[must_use]
    pub const fn is_blocking(self) -> bool {
        !matches!(self, Self::InstantTacticalSkip)
    }

    /// Deterministically scales a cinematic millisecond duration for this pace mode.
    #[must_use]
    pub fn scale_duration_ms(self, cinematic_ms: u64) -> u64 {
        match self {
            Self::Cinematic => cinematic_ms,
            Self::InstantTacticalSkip => 0,
            Self::FastTurbo => {
                if cinematic_ms == 0 {
                    0
                } else {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        clippy::cast_precision_loss
                    )]
                    let scaled = ((cinematic_ms as f64) * FAST_TURBO_SCALE).round() as u64;
                    scaled.max(1)
                }
            }
        }
    }

    /// Stable machine-readable label for telemetry and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cinematic => "cinematic",
            Self::FastTurbo => "fast_turbo",
            Self::InstantTacticalSkip => "instant_tactical_skip",
        }
    }
}

/// High-impact gameplay events driven by synchronized multi-track choreography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoreographyKind {
    /// Dramatic cut-in when a mythic permanent enters the battlefield.
    MythicEtbCutIn,
    /// Full-height ultimate burst when a planeswalker activates its signature ability.
    PlaneswalkerUltimate,
    /// Signature entrance sequence for a player's commander from the command zone.
    CommanderSummon,
    /// Multi-track lighting, shatter, stinger, and roar transition for a boss entering phase two.
    BossPhaseTwoTransition,
    /// Coordinated burst celebrating a large token swarm entering or swinging in unison.
    TokenSwarmSurge,
}

impl ChoreographyKind {
    /// All five supported choreography kinds in deterministic showcase order.
    pub const ALL: [Self; 5] = [
        Self::MythicEtbCutIn,
        Self::PlaneswalkerUltimate,
        Self::CommanderSummon,
        Self::BossPhaseTwoTransition,
        Self::TokenSwarmSurge,
    ];

    /// Authored base duration in milliseconds under [`AnimationPaceMode::Cinematic`].
    #[must_use]
    pub const fn cinematic_duration_ms(self) -> u64 {
        match self {
            Self::MythicEtbCutIn => 2_800,
            Self::PlaneswalkerUltimate => 3_600,
            Self::CommanderSummon => 2_400,
            Self::BossPhaseTwoTransition => 4_200,
            Self::TokenSwarmSurge => 1_800,
        }
    }

    /// Stable machine-readable label for telemetry, digests, and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MythicEtbCutIn => "mythic_etb_cut_in",
            Self::PlaneswalkerUltimate => "planeswalker_ultimate",
            Self::CommanderSummon => "commander_summon",
            Self::BossPhaseTwoTransition => "boss_phase_two_transition",
            Self::TokenSwarmSurge => "token_swarm_surge",
        }
    }

    /// Compact non-blocking audio chime emitted under [`AnimationPaceMode::InstantTacticalSkip`].
    #[must_use]
    pub const fn compact_skip_sfx(self) -> SfxCue {
        match self {
            Self::MythicEtbCutIn => SfxCue::MythicEtbCutIn,
            Self::PlaneswalkerUltimate => SfxCue::TriggerChime,
            Self::CommanderSummon => SfxCue::CommanderVoiceLine,
            Self::BossPhaseTwoTransition => SfxCue::PhaseShift,
            Self::TokenSwarmSurge => SfxCue::SwarmSplitClick,
        }
    }

    /// Resting rig animation clip applied once the choreography settles.
    #[must_use]
    pub const fn final_rig_clip(self) -> AnimClipState {
        match self {
            Self::BossPhaseTwoTransition => AnimClipState::CastChannel,
            Self::MythicEtbCutIn
            | Self::PlaneswalkerUltimate
            | Self::CommanderSummon
            | Self::TokenSwarmSurge => AnimClipState::Idle,
        }
    }

    /// Resting camera focus restored once the choreography settles.
    #[must_use]
    pub const fn final_camera_focus(self) -> CameraFocusTarget {
        match self {
            Self::BossPhaseTwoTransition => CameraFocusTarget::CombatLane,
            Self::MythicEtbCutIn
            | Self::PlaneswalkerUltimate
            | Self::CommanderSummon
            | Self::TokenSwarmSurge => CameraFocusTarget::Overview,
        }
    }
}

/// Typed payload emitted on one synchronized choreography track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "track_type", rename_all = "snake_case")]
pub enum KeyframeTrack {
    /// Drives a humanoid 3D rig clip transition via [`AnimClipState`].
    RigClip {
        /// Gameplay animation clip state.
        clip: AnimClipState,
        /// Canonical clip name from `ef-bevy-table-3d::rig_clip_spec`.
        rig_clip_name: String,
        /// Target object identifier owning the 3D rig.
        target_object_id: u64,
    },
    /// Drives a WGSL holographic or flash shader phase tied to [`SummonPhase`].
    VfxShader {
        /// Active summon lifecycle phase.
        phase: SummonPhase,
        /// Canonical shader asset key from `ef-vfx-summon`.
        shader_id: String,
        /// Normalized shader intensity in `0.0..=1.0`.
        intensity: f32,
        /// Target object identifier hosting the VFX emitter.
        target_object_id: u64,
    },
    /// Retargets the tabletop camera rig and optionally triggers a damped impact shake.
    CameraBeat {
        /// Target framing anchor reused from `ef-arena-table-ux`.
        focus: CameraFocusTarget,
        /// Normalized screen-shake impulse intensity (`0.0..=1.0`).
        shake_intensity: f32,
    },
    /// Fires a discrete SFX cue with optional music ducking and transition stinger.
    AudioSfx {
        /// Discrete UI/tabletop sound cue reused from `ef-arena-table-ux`.
        cue: SfxCue,
        /// Sidechain music attenuation in decibels (`<= 0.0`).
        duck_music_db: f32,
        /// Optional one-shot stinger identifier overlaid on the transition.
        stinger_id: Option<String>,
    },
    /// Triggers a synchronized voice line cue joined by `cue_id`.
    VoiceLineCue {
        /// Immutable audio cue join key matching the voice bundle manifest.
        cue_id: String,
        /// Logical speaker role tag (e.g., `"commander"`, `"boss"`, `"planeswalker"`).
        speaker_role: String,
        /// Sidechain music attenuation in decibels (`<= 0.0`).
        duck_music_db: f32,
        /// Optional OmniVoice non-verbal performance token (cleanly stripped on fallback engines).
        non_verbal_tag: Option<String>,
    },
}

impl KeyframeTrack {
    const fn sort_rank(&self) -> u8 {
        match self {
            Self::CameraBeat { .. } => 0,
            Self::VfxShader { .. } => 1,
            Self::RigClip { .. } => 2,
            Self::AudioSfx { .. } => 3,
            Self::VoiceLineCue { .. } => 4,
        }
    }
}

/// Single timestamped event belonging to a compiled choreography timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoreographyKeyframe {
    /// Scaled playback timestamp in milliseconds from sequence start.
    pub time_ms: u64,
    /// Domain-typed track payload triggered at `time_ms`.
    pub track: KeyframeTrack,
    /// Human-readable beat label for debugging, subtitles, and telemetry.
    pub label: String,
}

/// Immutable, sorted, digest-sealed choreography timeline ready for deterministic playback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledChoreography {
    /// Choreography scenario kind compiled into this timeline.
    pub kind: ChoreographyKind,
    /// Primary tabletop object identifier driving camera focus and rig binding.
    pub object_id: u64,
    /// Pace mode applied when compiling timestamps and blocking duration.
    pub pace_mode: AnimationPaceMode,
    /// Total duration of the compiled timeline in milliseconds.
    pub total_duration_ms: u64,
    /// Duration in milliseconds that blocks turn/priority progression (`0` for skip mode).
    pub blocking_duration_ms: u64,
    /// Chronologically sorted keyframes emitted by [`ChoreographyPlayer`].
    pub keyframes: Vec<ChoreographyKeyframe>,
    /// Deterministic 64-bit FNV-1a digest covering header metadata and every keyframe.
    pub digest: u64,
}

/// Validation errors returned by [`validate_choreography`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TimelineError {
    /// Keyframe timestamps are not monotonically non-decreasing.
    #[error("keyframes are out of chronological order at index {index}: {prev_ms}ms > {curr_ms}ms")]
    OutOfOrder {
        /// Index of the offending keyframe.
        index: usize,
        /// Timestamp of the preceding keyframe.
        prev_ms: u64,
        /// Timestamp of the offending keyframe.
        curr_ms: u64,
    },
    /// Keyframe timestamp exceeds `total_duration_ms`.
    #[error("keyframe {index} at {time_ms}ms exceeds total_duration_ms ({total_duration_ms}ms)")]
    TimestampPastEnd {
        /// Index of the offending keyframe.
        index: usize,
        /// Keyframe timestamp.
        time_ms: u64,
        /// Timeline total duration.
        total_duration_ms: u64,
    },
    /// `InstantTacticalSkip` timelines must never block turn progression.
    #[error("instant_tactical_skip timeline has non-zero blocking_duration_ms: {0}")]
    SkipModeBlocks(u64),
    /// Timeline `total_duration_ms` exceeds the hard ceiling.
    #[error("total_duration_ms ({duration_ms}ms) exceeds maximum ({max_ms}ms)")]
    DurationTooLong {
        /// Stored timeline total duration.
        duration_ms: u64,
        /// Hard maximum permitted duration.
        max_ms: u64,
    },
    /// Timeline `blocking_duration_ms` exceeds `total_duration_ms`.
    #[error(
        "blocking_duration_ms ({blocking_duration_ms}ms) exceeds total_duration_ms ({total_duration_ms}ms)"
    )]
    BlockingPastEnd {
        /// Stored blocking duration.
        blocking_duration_ms: u64,
        /// Stored total duration.
        total_duration_ms: u64,
    },
    /// A floating-point track parameter is non-finite (`NaN` or `inf`).
    #[error("non-finite float parameter '{field}' in keyframe {index}")]
    NonFiniteParameter {
        /// Index of the offending keyframe.
        index: usize,
        /// Field name containing the invalid value.
        field: &'static str,
    },
    /// A finite floating-point track parameter falls outside its documented domain.
    #[error("float parameter '{field}' out of range in keyframe {index}")]
    ParameterOutOfRange {
        /// Index of the offending keyframe.
        index: usize,
        /// Field name containing the invalid value.
        field: &'static str,
    },
    /// Recomputed digest differs from the stored `digest` field.
    #[error("digest mismatch: expected {expected:#018x}, computed {computed:#018x}")]
    DigestMismatch {
        /// Stored digest.
        expected: u64,
        /// Recomputed digest.
        computed: u64,
    },
}

/// Summary record for a single compiled choreography in [`ChoreographySuiteReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoreographySummary {
    /// Compiled scenario kind.
    pub kind: ChoreographyKind,
    /// Pace mode applied.
    pub pace_mode: AnimationPaceMode,
    /// Primary object ID used for the showcase compile.
    pub object_id: u64,
    /// Total duration in milliseconds.
    pub total_duration_ms: u64,
    /// Blocking duration in milliseconds.
    pub blocking_duration_ms: u64,
    /// Number of keyframes in the timeline.
    pub keyframe_count: usize,
    /// Deterministic 64-bit timeline digest.
    pub digest: u64,
}

/// Aggregate verification report emitted by [`crate::compile_vfx_choreography_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoreographySuiteReport {
    /// Total compiled `(kind, pace_mode)` timelines in the showcase suite.
    pub total_entries: usize,
    /// Sum of keyframes across every compiled timeline.
    pub total_keyframes: usize,
    /// `true` iff every timeline passed chronological ordering validation.
    pub all_sorted_chronologically: bool,
    /// `true` iff every [`AnimationPaceMode::InstantTacticalSkip`] entry has `0 ms` blocking duration.
    pub all_skip_modes_non_blocking: bool,
    /// Deterministic XOR-folded suite fingerprint combining entry digests.
    pub suite_digest: u64,
    /// Per-entry compiled summaries in deterministic order.
    pub entries: Vec<ChoreographySummary>,
}

/// Stateful single-fire player stepping through a [`CompiledChoreography`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoreographyPlayer {
    choreography: CompiledChoreography,
    elapsed_ms: u64,
    next_index: usize,
}

impl ChoreographyPlayer {
    /// Creates a new player positioned at `elapsed_ms = 0` with zero emitted keyframes.
    #[must_use]
    pub const fn new(choreography: CompiledChoreography) -> Self {
        Self {
            choreography,
            elapsed_ms: 0,
            next_index: 0,
        }
    }

    /// Advances playback by `dt_ms` and returns every newly due keyframe strictly once
    /// in chronological order.
    pub fn step_ms(&mut self, dt_ms: u64) -> Vec<ChoreographyKeyframe> {
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        let mut emitted = Vec::new();
        while let Some(kf) = self.choreography.keyframes.get(self.next_index) {
            if kf.time_ms <= self.elapsed_ms {
                emitted.push(kf.clone());
                self.next_index = self.next_index.saturating_add(1);
            } else {
                break;
            }
        }
        emitted
    }

    /// Fast-forwards directly to completion and emits any remaining unplayed keyframes.
    pub fn flush_remaining(&mut self) -> Vec<ChoreographyKeyframe> {
        let delta = self
            .choreography
            .total_duration_ms
            .saturating_sub(self.elapsed_ms);
        self.step_ms(delta)
    }

    /// Current elapsed playback cursor in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Returns `true` when all keyframes have fired and blocking duration has elapsed.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.next_index >= self.choreography.keyframes.len()
            && self.elapsed_ms >= self.choreography.blocking_duration_ms
    }

    /// Normalized playback progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.choreography.total_duration_ms == 0 {
            return 1.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let ratio = (self.elapsed_ms as f64) / (self.choreography.total_duration_ms as f64);
        #[allow(clippy::cast_possible_truncation)]
        {
            ratio.clamp(0.0, 1.0) as f32
        }
    }

    /// Number of keyframes already emitted by this player.
    #[must_use]
    pub const fn emitted_count(&self) -> usize {
        self.next_index
    }

    /// Number of keyframes still pending emission.
    #[must_use]
    pub const fn remaining_count(&self) -> usize {
        self.choreography
            .keyframes
            .len()
            .saturating_sub(self.next_index)
    }

    /// Immutable reference to the underlying compiled choreography.
    #[must_use]
    pub const fn choreography(&self) -> &CompiledChoreography {
        &self.choreography
    }
}

/// Compiles a deterministic multi-track choreography for `kind`, `object_id`, and `pace_mode`.
#[must_use]
pub fn compile_choreography(
    kind: ChoreographyKind,
    object_id: u64,
    pace_mode: AnimationPaceMode,
) -> CompiledChoreography {
    let base_duration = kind.cinematic_duration_ms();
    let (total_duration_ms, blocking_duration_ms, mut keyframes) = match pace_mode {
        AnimationPaceMode::InstantTacticalSkip => (0, 0, build_skip_keyframes(kind, object_id)),
        AnimationPaceMode::Cinematic | AnimationPaceMode::FastTurbo => {
            let scaled_total = pace_mode.scale_duration_ms(base_duration);
            let raw = build_cinematic_keyframes(kind, object_id);
            let scaled = raw
                .into_iter()
                .map(|mut kf| {
                    kf.time_ms = pace_mode.scale_duration_ms(kf.time_ms).min(scaled_total);
                    kf
                })
                .collect();
            (scaled_total, scaled_total, scaled)
        }
    };

    keyframes.sort_by(|a, b| {
        a.time_ms
            .cmp(&b.time_ms)
            .then_with(|| a.track.sort_rank().cmp(&b.track.sort_rank()))
            .then_with(|| a.label.cmp(&b.label))
    });

    let digest = compute_digest(
        kind,
        object_id,
        pace_mode,
        total_duration_ms,
        blocking_duration_ms,
        &keyframes,
    );

    CompiledChoreography {
        kind,
        object_id,
        pace_mode,
        total_duration_ms,
        blocking_duration_ms,
        keyframes,
        digest,
    }
}

/// Validates ordering, bounds, skip-mode non-blocking guarantee, float finiteness, and digest.
///
/// # Errors
/// Returns [`TimelineError`] describing the first violated invariant.
pub fn validate_choreography(choreo: &CompiledChoreography) -> Result<(), TimelineError> {
    if choreo.pace_mode == AnimationPaceMode::InstantTacticalSkip
        && choreo.blocking_duration_ms != 0
    {
        return Err(TimelineError::SkipModeBlocks(choreo.blocking_duration_ms));
    }
    if choreo.total_duration_ms > crate::vfx_keyframe_and_duration_bounds::MAX_VFX_DURATION_MS {
        return Err(TimelineError::DurationTooLong {
            duration_ms: choreo.total_duration_ms,
            max_ms: crate::vfx_keyframe_and_duration_bounds::MAX_VFX_DURATION_MS,
        });
    }
    if choreo.blocking_duration_ms > choreo.total_duration_ms {
        return Err(TimelineError::BlockingPastEnd {
            blocking_duration_ms: choreo.blocking_duration_ms,
            total_duration_ms: choreo.total_duration_ms,
        });
    }

    let mut prev_ms = 0_u64;
    for (index, kf) in choreo.keyframes.iter().enumerate() {
        if index > 0 && kf.time_ms < prev_ms {
            return Err(TimelineError::OutOfOrder {
                index,
                prev_ms,
                curr_ms: kf.time_ms,
            });
        }
        if kf.time_ms > choreo.total_duration_ms {
            return Err(TimelineError::TimestampPastEnd {
                index,
                time_ms: kf.time_ms,
                total_duration_ms: choreo.total_duration_ms,
            });
        }
        match &kf.track {
            KeyframeTrack::VfxShader { intensity, .. } => {
                if !intensity.is_finite() {
                    return Err(TimelineError::NonFiniteParameter {
                        index,
                        field: "intensity",
                    });
                }
                if !(0.0..=1.0).contains(intensity) {
                    return Err(TimelineError::ParameterOutOfRange {
                        index,
                        field: "intensity",
                    });
                }
            }
            KeyframeTrack::CameraBeat {
                shake_intensity, ..
            } => {
                if !shake_intensity.is_finite() {
                    return Err(TimelineError::NonFiniteParameter {
                        index,
                        field: "shake_intensity",
                    });
                }
                if !(0.0..=1.0).contains(shake_intensity) {
                    return Err(TimelineError::ParameterOutOfRange {
                        index,
                        field: "shake_intensity",
                    });
                }
            }
            KeyframeTrack::AudioSfx { duck_music_db, .. }
            | KeyframeTrack::VoiceLineCue { duck_music_db, .. } => {
                if !duck_music_db.is_finite() {
                    return Err(TimelineError::NonFiniteParameter {
                        index,
                        field: "duck_music_db",
                    });
                }
                if *duck_music_db > 0.0 {
                    return Err(TimelineError::ParameterOutOfRange {
                        index,
                        field: "duck_music_db",
                    });
                }
            }
            _ => {}
        }
        prev_ms = kf.time_ms;
    }

    let computed = compute_digest(
        choreo.kind,
        choreo.object_id,
        choreo.pace_mode,
        choreo.total_duration_ms,
        choreo.blocking_duration_ms,
        &choreo.keyframes,
    );
    if computed != choreo.digest {
        return Err(TimelineError::DigestMismatch {
            expected: choreo.digest,
            computed,
        });
    }

    Ok(())
}

/// Builds a compact zero-blocking keyframe bundle preserving instant final state and audio chime.
fn build_skip_keyframes(kind: ChoreographyKind, object_id: u64) -> Vec<ChoreographyKeyframe> {
    let final_clip = kind.final_rig_clip();
    vec![
        camera_beat(
            0,
            kind.final_camera_focus(),
            0.0,
            "skip_instant_camera_settle",
        ),
        vfx_shader(
            0,
            SummonPhase::Completed,
            SHADER_HOLOGRAM_AVATAR,
            0.0,
            object_id,
            "skip_instant_vfx_complete",
        ),
        rig_clip(0, final_clip, object_id, "skip_instant_rig_final_state"),
        audio_sfx(
            0,
            kind.compact_skip_sfx(),
            0.0,
            None,
            "skip_compact_audio_chime",
        ),
    ]
}

fn build_cinematic_keyframes(kind: ChoreographyKind, object_id: u64) -> Vec<ChoreographyKeyframe> {
    let focus_card = CameraFocusTarget::InspectCard(ObjectId(object_id));
    match kind {
        ChoreographyKind::MythicEtbCutIn => vec![
            camera_beat(0, focus_card, 0.15, "camera_card_zoom"),
            vfx_shader(
                0,
                SummonPhase::CardZoom,
                SHADER_SUMMON_CIRCLE,
                0.35,
                object_id,
                "vfx_card_zoom_glow",
            ),
            rig_clip(0, AnimClipState::SummonEntry, object_id, "rig_summon_entry"),
            audio_sfx(
                120,
                SfxCue::MythicEtbCutIn,
                DEFAULT_VOICE_DUCK_DB,
                Some("mythic-etb-stinger".to_owned()),
                "sfx_mythic_cut_in",
            ),
            vfx_shader(
                450,
                SummonPhase::CircleIgnite,
                SHADER_SUMMON_CIRCLE,
                0.85,
                object_id,
                "vfx_circle_ignite",
            ),
            voice_cue(
                600,
                format!("vo-mythic-etb-{object_id}"),
                "mythic_champion",
                DEFAULT_VOICE_DUCK_DB,
                Some("[surprise-ah]".to_owned()),
                "vo_mythic_entry_line",
            ),
            vfx_shader(
                950,
                SummonPhase::HologramRise,
                SHADER_HOLOGRAM_AVATAR,
                1.0,
                object_id,
                "vfx_hologram_rise",
            ),
            camera_beat(1_650, focus_card, 0.45, "camera_impact_push"),
            audio_sfx(
                1_650,
                SfxCue::CreatureHeavyThud,
                DEFAULT_VOICE_DUCK_DB,
                None,
                "sfx_landing_thud",
            ),
            vfx_shader(
                1_750,
                SummonPhase::BossRoar,
                SHADER_HOLOGRAM_AVATAR,
                0.95,
                object_id,
                "vfx_manifest_peak",
            ),
            vfx_shader(
                2_250,
                SummonPhase::TabletopReturn,
                SHADER_HOLOGRAM_AVATAR,
                0.40,
                object_id,
                "vfx_settle_aura",
            ),
            camera_beat(
                2_300,
                CameraFocusTarget::Overview,
                0.0,
                "camera_return_overview",
            ),
            rig_clip(2_800, AnimClipState::Idle, object_id, "rig_settle_idle"),
            vfx_shader(
                2_800,
                SummonPhase::Completed,
                SHADER_HOLOGRAM_AVATAR,
                0.0,
                object_id,
                "vfx_sequence_complete",
            ),
        ],
        ChoreographyKind::PlaneswalkerUltimate => vec![
            camera_beat(
                0,
                CameraFocusTarget::StackCenter,
                0.10,
                "camera_stack_anticipation",
            ),
            rig_clip(
                0,
                AnimClipState::CastChannel,
                object_id,
                "rig_ultimate_channel",
            ),
            audio_sfx(
                100,
                SfxCue::TriggerChime,
                DEFAULT_VOICE_DUCK_DB,
                None,
                "sfx_ultimate_charge_chime",
            ),
            vfx_shader(
                350,
                SummonPhase::CircleIgnite,
                SHADER_SUMMON_CIRCLE,
                0.90,
                object_id,
                "vfx_sigil_charge_ring",
            ),
            camera_beat(800, focus_card, 0.35, "camera_ultimate_closeup"),
            voice_cue(
                850,
                format!("vo-pw-ult-{object_id}"),
                "planeswalker",
                DEFAULT_VOICE_DUCK_DB,
                Some("[confirmation-en]".to_owned()),
                "vo_ultimate_declaration",
            ),
            vfx_shader(
                1_300,
                SummonPhase::HologramRise,
                SHADER_HOLOGRAM_AVATAR,
                1.0,
                object_id,
                "vfx_ultimate_projection",
            ),
            rig_clip(
                1_800,
                AnimClipState::UltimateBurst,
                object_id,
                "rig_ultimate_burst",
            ),
            camera_beat(1_950, focus_card, 0.65, "camera_ultimate_impact_shake"),
            vfx_shader(
                1_950,
                SummonPhase::BossRoar,
                SHADER_WEAKNESS_BREAK_FLASH,
                1.0,
                object_id,
                "vfx_ultimate_flash_burst",
            ),
            audio_sfx(
                1_950,
                SfxCue::MythicEtbCutIn,
                DEFAULT_VOICE_DUCK_DB,
                Some("planeswalker-ult-stinger".to_owned()),
                "sfx_ultimate_detonation",
            ),
            vfx_shader(
                2_900,
                SummonPhase::TabletopReturn,
                SHADER_HOLOGRAM_AVATAR,
                0.35,
                object_id,
                "vfx_ultimate_fade",
            ),
            camera_beat(
                3_000,
                CameraFocusTarget::Overview,
                0.0,
                "camera_return_overview",
            ),
            rig_clip(3_600, AnimClipState::Idle, object_id, "rig_settle_idle"),
            vfx_shader(
                3_600,
                SummonPhase::Completed,
                SHADER_HOLOGRAM_AVATAR,
                0.0,
                object_id,
                "vfx_sequence_complete",
            ),
        ],
        ChoreographyKind::CommanderSummon => vec![
            camera_beat(0, focus_card, 0.10, "camera_command_zone_zoom"),
            vfx_shader(
                0,
                SummonPhase::CardZoom,
                SHADER_SUMMON_CIRCLE,
                0.45,
                object_id,
                "vfx_command_sigil_open",
            ),
            rig_clip(
                150,
                AnimClipState::SummonEntry,
                object_id,
                "rig_commander_entry",
            ),
            audio_sfx(
                200,
                SfxCue::CommanderVoiceLine,
                DEFAULT_VOICE_DUCK_DB,
                None,
                "sfx_commander_beacon",
            ),
            vfx_shader(
                500,
                SummonPhase::CircleIgnite,
                SHADER_SUMMON_CIRCLE,
                0.90,
                object_id,
                "vfx_commander_circle_ignite",
            ),
            voice_cue(
                650,
                format!("vo-commander-summon-{object_id}"),
                "commander",
                DEFAULT_VOICE_DUCK_DB,
                Some("[surprise-wa]".to_owned()),
                "vo_commander_entrance",
            ),
            vfx_shader(
                1_100,
                SummonPhase::HologramRise,
                SHADER_HOLOGRAM_AVATAR,
                0.95,
                object_id,
                "vfx_commander_manifest",
            ),
            audio_sfx(
                1_450,
                SfxCue::CreatureHeavyThud,
                DEFAULT_VOICE_DUCK_DB,
                None,
                "sfx_commander_touchdown",
            ),
            camera_beat(1_450, focus_card, 0.30, "camera_commander_salute"),
            vfx_shader(
                1_950,
                SummonPhase::TabletopReturn,
                SHADER_HOLOGRAM_AVATAR,
                0.30,
                object_id,
                "vfx_commander_settle",
            ),
            camera_beat(
                2_000,
                CameraFocusTarget::Overview,
                0.0,
                "camera_return_overview",
            ),
            rig_clip(2_400, AnimClipState::Idle, object_id, "rig_settle_idle"),
            vfx_shader(
                2_400,
                SummonPhase::Completed,
                SHADER_HOLOGRAM_AVATAR,
                0.0,
                object_id,
                "vfx_sequence_complete",
            ),
        ],
        ChoreographyKind::BossPhaseTwoTransition => vec![
            camera_beat(
                0,
                CameraFocusTarget::CombatLane,
                0.30,
                "camera_boss_phase_hold",
            ),
            rig_clip(0, AnimClipState::TakeHit, object_id, "rig_phase_one_break"),
            vfx_shader(
                0,
                SummonPhase::CardZoom,
                SHADER_WEAKNESS_BREAK_FLASH,
                0.95,
                object_id,
                "vfx_toughness_shatter",
            ),
            audio_sfx(
                150,
                SfxCue::PhaseShift,
                DEFAULT_VOICE_DUCK_DB,
                Some(BOSS_PHASE_TWO_STINGER_ID.to_owned()),
                "sfx_phase_two_crossfade_stinger",
            ),
            camera_beat(750, focus_card, 0.55, "camera_boss_transform_push"),
            vfx_shader(
                850,
                SummonPhase::CircleIgnite,
                SHADER_SUMMON_CIRCLE,
                1.0,
                object_id,
                "vfx_phase_two_arena_sigil",
            ),
            voice_cue(
                1_200,
                format!("vo-boss-phase2-{object_id}"),
                "boss",
                DEFAULT_VOICE_DUCK_DB,
                Some("[dissatisfaction-hnn]".to_owned()),
                "vo_boss_phase_two_taunt",
            ),
            vfx_shader(
                1_800,
                SummonPhase::HologramRise,
                SHADER_HOLOGRAM_AVATAR,
                1.0,
                object_id,
                "vfx_phase_two_rematerialize",
            ),
            rig_clip(
                2_350,
                AnimClipState::UltimateBurst,
                object_id,
                "rig_boss_roar_burst",
            ),
            camera_beat(2_400, focus_card, 0.85, "camera_boss_roar_shake"),
            vfx_shader(
                2_400,
                SummonPhase::BossRoar,
                SHADER_WEAKNESS_BREAK_FLASH,
                1.0,
                object_id,
                "vfx_boss_roar_shockwave",
            ),
            audio_sfx(
                2_400,
                SfxCue::MythicEtbCutIn,
                DEFAULT_VOICE_DUCK_DB,
                None,
                "sfx_boss_roar_impact",
            ),
            vfx_shader(
                3_450,
                SummonPhase::TabletopReturn,
                SHADER_HOLOGRAM_AVATAR,
                0.50,
                object_id,
                "vfx_phase_two_lighting_settle",
            ),
            camera_beat(
                3_600,
                CameraFocusTarget::CombatLane,
                0.0,
                "camera_return_combat_lane",
            ),
            rig_clip(
                4_200,
                AnimClipState::CastChannel,
                object_id,
                "rig_phase_two_stance",
            ),
            vfx_shader(
                4_200,
                SummonPhase::Completed,
                SHADER_HOLOGRAM_AVATAR,
                0.0,
                object_id,
                "vfx_sequence_complete",
            ),
        ],
        ChoreographyKind::TokenSwarmSurge => vec![
            camera_beat(
                0,
                CameraFocusTarget::CombatLane,
                0.15,
                "camera_swarm_lane_frame",
            ),
            audio_sfx(
                0,
                SfxCue::SwarmSplitClick,
                0.0,
                None,
                "sfx_swarm_split_click",
            ),
            vfx_shader(
                150,
                SummonPhase::CircleIgnite,
                SHADER_SUMMON_CIRCLE,
                0.70,
                object_id,
                "vfx_swarm_cluster_ignite",
            ),
            rig_clip(
                300,
                AnimClipState::AttackStrike,
                object_id,
                "rig_swarm_champion_lunge",
            ),
            vfx_shader(
                650,
                SummonPhase::HologramRise,
                SHADER_HOLOGRAM_AVATAR,
                0.80,
                object_id,
                "vfx_swarm_echo_burst",
            ),
            camera_beat(
                900,
                CameraFocusTarget::CombatLane,
                0.35,
                "camera_swarm_impact",
            ),
            audio_sfx(
                900,
                SfxCue::CreatureHeavyThud,
                0.0,
                None,
                "sfx_swarm_surge_thud",
            ),
            vfx_shader(
                1_350,
                SummonPhase::TabletopReturn,
                SHADER_HOLOGRAM_AVATAR,
                0.25,
                object_id,
                "vfx_swarm_fade",
            ),
            camera_beat(
                1_450,
                CameraFocusTarget::Overview,
                0.0,
                "camera_return_overview",
            ),
            rig_clip(1_800, AnimClipState::Idle, object_id, "rig_settle_idle"),
            vfx_shader(
                1_800,
                SummonPhase::Completed,
                SHADER_HOLOGRAM_AVATAR,
                0.0,
                object_id,
                "vfx_sequence_complete",
            ),
        ],
    }
}

fn rig_clip(
    time_ms: u64,
    clip: AnimClipState,
    target_object_id: u64,
    label: &str,
) -> ChoreographyKeyframe {
    ChoreographyKeyframe {
        time_ms,
        track: KeyframeTrack::RigClip {
            clip,
            rig_clip_name: rig_clip_spec(clip).clip_name.to_owned(),
            target_object_id,
        },
        label: label.to_owned(),
    }
}

fn vfx_shader(
    time_ms: u64,
    phase: SummonPhase,
    shader_id: &str,
    intensity: f32,
    target_object_id: u64,
    label: &str,
) -> ChoreographyKeyframe {
    ChoreographyKeyframe {
        time_ms,
        track: KeyframeTrack::VfxShader {
            phase,
            shader_id: shader_id.to_owned(),
            intensity,
            target_object_id,
        },
        label: label.to_owned(),
    }
}

fn camera_beat(
    time_ms: u64,
    focus: CameraFocusTarget,
    shake_intensity: f32,
    label: &str,
) -> ChoreographyKeyframe {
    ChoreographyKeyframe {
        time_ms,
        track: KeyframeTrack::CameraBeat {
            focus,
            shake_intensity,
        },
        label: label.to_owned(),
    }
}

fn audio_sfx(
    time_ms: u64,
    cue: SfxCue,
    duck_music_db: f32,
    stinger_id: Option<String>,
    label: &str,
) -> ChoreographyKeyframe {
    ChoreographyKeyframe {
        time_ms,
        track: KeyframeTrack::AudioSfx {
            cue,
            duck_music_db,
            stinger_id,
        },
        label: label.to_owned(),
    }
}

fn voice_cue(
    time_ms: u64,
    cue_id: String,
    speaker_role: &str,
    duck_music_db: f32,
    non_verbal_tag: Option<String>,
    label: &str,
) -> ChoreographyKeyframe {
    ChoreographyKeyframe {
        time_ms,
        track: KeyframeTrack::VoiceLineCue {
            cue_id,
            speaker_role: speaker_role.to_owned(),
            duck_music_db,
            non_verbal_tag,
        },
        label: label.to_owned(),
    }
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv_update(state: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *state ^= u64::from(byte);
        *state = state.wrapping_mul(FNV_PRIME);
    }
}

fn fnv_str(state: &mut u64, value: &str) {
    fnv_update(state, &(value.len() as u64).to_le_bytes());
    fnv_update(state, value.as_bytes());
}

fn fnv_f32(state: &mut u64, value: f32) {
    let normalized = if value == 0.0 { 0.0_f32 } else { value };
    fnv_update(state, &normalized.to_bits().to_le_bytes());
}

fn fnv_opt_str(state: &mut u64, value: Option<&str>) {
    match value {
        Some(s) => {
            fnv_update(state, &[1]);
            fnv_str(state, s);
        }
        None => fnv_update(state, &[0]),
    }
}

fn compute_digest(
    kind: ChoreographyKind,
    object_id: u64,
    pace_mode: AnimationPaceMode,
    total_duration_ms: u64,
    blocking_duration_ms: u64,
    keyframes: &[ChoreographyKeyframe],
) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv_str(&mut hash, kind.label());
    fnv_update(&mut hash, &object_id.to_le_bytes());
    fnv_str(&mut hash, pace_mode.label());
    fnv_update(&mut hash, &total_duration_ms.to_le_bytes());
    fnv_update(&mut hash, &blocking_duration_ms.to_le_bytes());
    fnv_update(&mut hash, &(keyframes.len() as u64).to_le_bytes());

    for kf in keyframes {
        fnv_update(&mut hash, &kf.time_ms.to_le_bytes());
        fnv_str(&mut hash, &kf.label);
        fnv_update(&mut hash, &[kf.track.sort_rank()]);
        match &kf.track {
            KeyframeTrack::RigClip {
                clip,
                rig_clip_name,
                target_object_id,
            } => {
                fnv_str(&mut hash, rig_clip_spec(*clip).clip_name);
                fnv_str(&mut hash, rig_clip_name);
                fnv_update(&mut hash, &target_object_id.to_le_bytes());
            }
            KeyframeTrack::VfxShader {
                phase,
                shader_id,
                intensity,
                target_object_id,
            } => {
                fnv_update(&mut hash, &[*phase as u8]);
                fnv_str(&mut hash, shader_id);
                fnv_f32(&mut hash, *intensity);
                fnv_update(&mut hash, &target_object_id.to_le_bytes());
            }
            KeyframeTrack::CameraBeat {
                focus,
                shake_intensity,
            } => {
                match focus {
                    CameraFocusTarget::Overview => fnv_update(&mut hash, &[0]),
                    CameraFocusTarget::ActiveSeat(player_id) => {
                        fnv_update(&mut hash, &[1]);
                        fnv_update(&mut hash, &player_id.0.to_le_bytes());
                    }
                    CameraFocusTarget::CombatLane => fnv_update(&mut hash, &[2]),
                    CameraFocusTarget::StackCenter => fnv_update(&mut hash, &[3]),
                    CameraFocusTarget::InspectCard(card_id) => {
                        fnv_update(&mut hash, &[4]);
                        fnv_update(&mut hash, &card_id.0.to_le_bytes());
                    }
                }
                fnv_f32(&mut hash, *shake_intensity);
            }
            KeyframeTrack::AudioSfx {
                cue,
                duck_music_db,
                stinger_id,
            } => {
                fnv_update(&mut hash, &[sfx_cue_discriminant(*cue)]);
                fnv_f32(&mut hash, *duck_music_db);
                fnv_opt_str(&mut hash, stinger_id.as_deref());
            }
            KeyframeTrack::VoiceLineCue {
                cue_id,
                speaker_role,
                duck_music_db,
                non_verbal_tag,
            } => {
                fnv_str(&mut hash, cue_id);
                fnv_str(&mut hash, speaker_role);
                fnv_f32(&mut hash, *duck_music_db);
                fnv_opt_str(&mut hash, non_verbal_tag.as_deref());
            }
        }
    }

    hash
}

const fn sfx_cue_discriminant(cue: SfxCue) -> u8 {
    match cue {
        SfxCue::ManaClink => 0,
        SfxCue::CreatureHeavyThud => 1,
        SfxCue::MythicEtbCutIn => 2,
        SfxCue::TriggerChime => 3,
        SfxCue::PhaseShift => 4,
        SfxCue::CommanderVoiceLine => 5,
        SfxCue::SwarmSplitClick => 6,
        SfxCue::ClarityToggleWhoosh => 7,
    }
}

/// Compiles all `5 x 3 = 15` showcase choreographies and returns an aggregate verification report.
#[must_use]
pub fn compile_vfx_choreography_showcase() -> ChoreographySuiteReport {
    let mut entries =
        Vec::with_capacity(ChoreographyKind::ALL.len() * AnimationPaceMode::ALL.len());
    let mut total_keyframes = 0_usize;
    let mut all_sorted_chronologically = true;
    let mut all_skip_modes_non_blocking = true;
    let mut suite_digest = FNV_OFFSET_BASIS;

    for (idx, &kind) in ChoreographyKind::ALL.iter().enumerate() {
        let object_id = 1_001_u64.saturating_add(idx as u64);
        for &pace_mode in &AnimationPaceMode::ALL {
            let compiled = compile_choreography(kind, object_id, pace_mode);
            let is_valid = validate_choreography(&compiled).is_ok();
            let is_sorted = compiled
                .keyframes
                .windows(2)
                .all(|pair| pair[0].time_ms <= pair[1].time_ms);
            if !is_sorted || !is_valid {
                all_sorted_chronologically = false;
            }
            if pace_mode == AnimationPaceMode::InstantTacticalSkip
                && compiled.blocking_duration_ms != 0
            {
                all_skip_modes_non_blocking = false;
            }
            total_keyframes = total_keyframes.saturating_add(compiled.keyframes.len());
            fnv_update(&mut suite_digest, &compiled.digest.to_le_bytes());
            entries.push(ChoreographySummary {
                kind,
                pace_mode,
                object_id,
                total_duration_ms: compiled.total_duration_ms,
                blocking_duration_ms: compiled.blocking_duration_ms,
                keyframe_count: compiled.keyframes.len(),
                digest: compiled.digest,
            });
        }
    }

    ChoreographySuiteReport {
        total_entries: entries.len(),
        total_keyframes,
        all_sorted_chronologically,
        all_skip_modes_non_blocking,
        suite_digest,
        entries,
    }
}
