//! Core holographic summon tiers, workspace-compatible cue hook types, and
//! deterministic board-state snapshots.

use serde::{Deserialize, Serialize};

use crate::hash::{
    FNV_OFFSET_BASIS, fnv_bool, fnv_f32, fnv_i32, fnv_opt_str, fnv_str, fnv_u8, fnv_u32, fnv_u64,
    fnv_vec3,
};

/// Default duration scale factor applied under [`PaceMode::FastTurbo`] (matches `ef-vfx-timeline`).
pub const FAST_TURBO_SCALE: f64 = 0.35;

/// Default music bus sidechain attenuation in dB during voiced or mythic cues (matches `ef-vfx-timeline`).
pub const DEFAULT_VOICE_DUCK_DB: f32 = -6.0;

/// Canonical shader identifier for the rotating Path summoning circle pass.
pub const SHADER_SUMMON_CIRCLE: &str = "summon_circle";

/// Canonical shader identifier for the holographic Fresnel/dissolve character avatar pass.
pub const SHADER_HOLOGRAM_AVATAR: &str = "hologram_avatar";

/// Canonical shader identifier for the weakness-break / phase-shift impact flash pass.
pub const SHADER_WEAKNESS_BREAK_FLASH: &str = "weakness_break_flash";

/// Canonical shader identifier for the cosmic Aeon Epiphany veil pass.
pub const SHADER_AEON_EPIPHANY_VEIL: &str = "aeon_epiphany_veil";

/// Canonical boss phase crossfade stinger identifier (matches `ef-vfx-timeline`).
pub const BOSS_PHASE_TWO_STINGER_ID: &str = "boss-phase-2-shift";

/// Canonical Aeon Epiphany stinger identifier.
pub const AEON_EPIPHANY_STINGER_ID: &str = "aeon-epiphany-ascend";

/// Summon spectacle tiers scaling duration, camera motion, hitstop, and particle budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonTier {
    /// Crisp tabletop creature entrance for everyday spells and tokens.
    Standard,
    /// Featured entrance for commanders and signature mythic permanents.
    Signature,
    /// Full-height planeswalker or burst ultimate spectacle.
    Ultimate,
    /// Multi-form boss phase transition with shatter flash, stinger, and rematerialization.
    BossPhase2,
    /// Zenith cosmic epiphany presentation for Aeon-tier climactic summons.
    AeonEpiphany,
}

impl SummonTier {
    /// All five summon tiers in escalating spectacle order.
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::Signature,
        Self::Ultimate,
        Self::BossPhase2,
        Self::AeonEpiphany,
    ];

    /// Stable snake-case tier identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Signature => "signature",
            Self::Ultimate => "ultimate",
            Self::BossPhase2 => "boss_phase_2",
            Self::AeonEpiphany => "aeon_epiphany",
        }
    }

    /// Authored base duration in milliseconds under [`PaceMode::Cinematic`].
    #[must_use]
    pub const fn cinematic_duration_ms(self) -> u64 {
        match self {
            Self::Standard => 1_200,
            Self::Signature => 2_400,
            Self::Ultimate => 3_600,
            Self::BossPhase2 => 4_500,
            Self::AeonEpiphany => 5_200,
        }
    }

    /// Sequence-wide hitstop ceiling in milliseconds.
    #[must_use]
    pub const fn total_hitstop_budget_ms(self) -> u32 {
        match self {
            Self::Standard => 40,
            Self::Signature => 80,
            Self::Ultimate => 140,
            Self::BossPhase2 => 200,
            Self::AeonEpiphany => 260,
        }
    }

    /// Sequence-wide peak particle count budget across the summon.
    #[must_use]
    pub const fn peak_particle_budget(self) -> u32 {
        match self {
            Self::Standard => 600,
            Self::Signature => 1_800,
            Self::Ultimate => 4_200,
            Self::BossPhase2 => 6_400,
            Self::AeonEpiphany => 9_000,
        }
    }

    /// Compatible `ef-vfx-timeline::ChoreographyKind` label for downstream bridge mapping.
    #[must_use]
    pub const fn compatible_choreography_kind(self) -> &'static str {
        match self {
            Self::Standard => "token_swarm_surge",
            Self::Signature => "commander_summon",
            Self::Ultimate => "planeswalker_ultimate",
            Self::BossPhase2 => "boss_phase_two_transition",
            Self::AeonEpiphany => "planeswalker_ultimate",
        }
    }

    /// Compact non-blocking SFX cue emitted under [`PaceMode::InstantTacticalSkip`].
    #[must_use]
    pub const fn compact_skip_sfx(self) -> SfxCueHook {
        match self {
            Self::Standard => SfxCueHook::CreatureHeavyThud,
            Self::Signature => SfxCueHook::CommanderVoiceLine,
            Self::Ultimate => SfxCueHook::TriggerChime,
            Self::BossPhase2 => SfxCueHook::PhaseShift,
            Self::AeonEpiphany => SfxCueHook::MythicEtbCutIn,
        }
    }

    /// Resting rig animation clip once the summon settles on the tabletop.
    #[must_use]
    pub const fn final_rig_clip(self) -> AnimClipHook {
        match self {
            Self::BossPhase2 | Self::AeonEpiphany => AnimClipHook::CastChannel,
            Self::Standard | Self::Signature | Self::Ultimate => AnimClipHook::Idle,
        }
    }

    /// Resting music state expected once the summon completes.
    #[must_use]
    pub const fn final_music_state(self) -> MusicStateHook {
        match self {
            Self::Standard | Self::Signature => MusicStateHook::CombatEscalation,
            Self::Ultimate => MusicStateHook::StackTension,
            Self::BossPhase2 => MusicStateHook::BossPhaseTwoTransition,
            Self::AeonEpiphany => MusicStateHook::BossPhaseTwoTransition,
        }
    }

    /// Default resting camera focus anchor once the summon completes.
    #[must_use]
    pub const fn final_camera_focus(self) -> CameraFocusHook {
        match self {
            Self::BossPhase2 | Self::AeonEpiphany => CameraFocusHook::CombatLane,
            Self::Standard | Self::Signature | Self::Ultimate => CameraFocusHook::Overview,
        }
    }

    /// Deterministic ordinal discriminant for digest hashing.
    #[must_use]
    pub const fn discriminant(self) -> u8 {
        match self {
            Self::Standard => 0,
            Self::Signature => 1,
            Self::Ultimate => 2,
            Self::BossPhase2 => 3,
            Self::AeonEpiphany => 4,
        }
    }
}

/// Animation pacing profile matching `ef-vfx-timeline::AnimationPaceMode`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum PaceMode {
    /// Full theatrical presentation (`1.0x` duration).
    #[default]
    Cinematic,
    /// Snappy accelerated timing (`0.35x` duration) retaining every beat in order.
    FastTurbo,
    /// Guaranteed `0 ms` non-blocking skip landing in bit-exact final board state.
    InstantTacticalSkip,
}

impl PaceMode {
    /// All supported pace modes in canonical progression order.
    pub const ALL: [Self; 3] = [Self::Cinematic, Self::FastTurbo, Self::InstantTacticalSkip];

    /// Multiplicative duration factor applied to cinematic timestamps.
    #[must_use]
    pub const fn duration_scale(self) -> f64 {
        match self {
            Self::Cinematic => 1.0,
            Self::FastTurbo => FAST_TURBO_SCALE,
            Self::InstantTacticalSkip => 0.0,
        }
    }

    /// Returns `true` when playback blocks priority or turn progression.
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

    /// Stable snake-case label matching `ef-vfx-timeline`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cinematic => "cinematic",
            Self::FastTurbo => "fast_turbo",
            Self::InstantTacticalSkip => "instant_tactical_skip",
        }
    }
}

/// Ordered holographic summon lifecycle phases matching `ef-vfx-summon::SummonPhase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonPhase {
    /// Camera drops from overview onto the played card.
    CardZoom,
    /// Arcane summoning circle ignites and expands.
    CircleIgnite,
    /// Holographic entity dissolves upward out of the circle.
    HologramRise,
    /// Dramatic close push-in as the entity manifests or transforms.
    BossRoar,
    /// Camera eases back out to tabletop tactical overview.
    TabletopReturn,
    /// Sequence finished and settled.
    Completed,
}

impl SummonPhase {
    /// All six summon lifecycle phases in canonical order.
    pub const ALL: [Self; 6] = [
        Self::CardZoom,
        Self::CircleIgnite,
        Self::HologramRise,
        Self::BossRoar,
        Self::TabletopReturn,
        Self::Completed,
    ];

    /// Stable snake-case phase label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CardZoom => "card_zoom",
            Self::CircleIgnite => "circle_ignite",
            Self::HologramRise => "hologram_rise",
            Self::BossRoar => "boss_roar",
            Self::TabletopReturn => "tabletop_return",
            Self::Completed => "completed",
        }
    }

    /// Deterministic ordinal discriminant for hashing.
    #[must_use]
    pub const fn discriminant(self) -> u8 {
        match self {
            Self::CardZoom => 0,
            Self::CircleIgnite => 1,
            Self::HologramRise => 2,
            Self::BossRoar => 3,
            Self::TabletopReturn => 4,
            Self::Completed => 5,
        }
    }
}

/// Serde-compatible SFX cue hook matching `ef-arena-table-ux::SfxCue`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxCueHook {
    /// Crisp crystalline tap sound for mana sources.
    ManaClink,
    /// Grounded thud when a heavy creature enters or strikes.
    CreatureHeavyThud,
    /// Dramatic cut-in stinger for mythic ETB moments.
    MythicEtbCutIn,
    /// Light harmonic chime when a trigger queues onto the stack.
    TriggerChime,
    /// Subtle sweep when advancing steps or phases.
    PhaseShift,
    /// Voiced commander entrance or combat bark.
    CommanderVoiceLine,
    /// Tactile click when splitting a token cluster.
    SwarmSplitClick,
    /// Airy filter whoosh when toggling 3D/tactical clarity mode.
    ClarityToggleWhoosh,
}

impl SfxCueHook {
    /// Deterministic ordinal discriminant for hashing.
    #[must_use]
    pub const fn discriminant(self) -> u8 {
        match self {
            Self::ManaClink => 0,
            Self::CreatureHeavyThud => 1,
            Self::MythicEtbCutIn => 2,
            Self::TriggerChime => 3,
            Self::PhaseShift => 4,
            Self::CommanderVoiceLine => 5,
            Self::SwarmSplitClick => 6,
            Self::ClarityToggleWhoosh => 7,
        }
    }
}

/// Serde-compatible rig animation clip matching `ef-arena-table-ux::AnimClipState`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum AnimClipHook {
    /// Dramatic entrance burst when entering the battlefield.
    SummonEntry,
    /// Subtle breathing or hover idle loop.
    #[default]
    Idle,
    /// Casting or activating an ability channel pose.
    CastChannel,
    /// Forward lunge during attack declaration or combat damage.
    AttackStrike,
    /// Defensive stance when blocking an attacker.
    BlockBrace,
    /// Recoil reaction after taking marked damage.
    TakeHit,
    /// High-impact mythic or commander ultimate burst.
    UltimateBurst,
    /// Dissolve fade when destroyed, sacrificed, or exiled.
    DestructionDissolve,
}

impl AnimClipHook {
    /// Canonical clip name matching `ef-bevy-table-3d::rig_clip_spec`.
    #[must_use]
    pub const fn clip_name(self) -> &'static str {
        match self {
            Self::SummonEntry => "summon_entry",
            Self::Idle => "idle",
            Self::CastChannel => "cast_channel",
            Self::AttackStrike => "attack_strike",
            Self::BlockBrace => "block_brace",
            Self::TakeHit => "take_hit",
            Self::UltimateBurst => "ultimate_burst",
            Self::DestructionDissolve => "destruction_dissolve",
        }
    }
}

/// Serde-compatible Stage3D actor slot matching `ef-vrm-summon-rig-bridge::StageSlot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageSlotHook {
    /// Elevated narrator balcony position (`[0.0, 4.2, 6.5]`).
    OffstageNarrator,
    /// Center tabletop showcase slot (`[0.0, 0.0, 0.0]`).
    Center,
    /// Left flank summon slot (`[-3.5, 0.0, 0.5]`).
    StageLeft,
    /// Right flank summon slot (`[3.5, 0.0, 0.5]`).
    StageRight,
    /// Backline boss/commander slot (`[0.0, 0.2, -3.2]`).
    Upstage,
}

impl StageSlotHook {
    /// All canonical slots in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::OffstageNarrator,
        Self::Center,
        Self::StageLeft,
        Self::StageRight,
        Self::Upstage,
    ];

    /// World-space anchor matching `ef-vrm-summon-rig-bridge`.
    #[must_use]
    pub const fn anchor_position(self) -> [f32; 3] {
        match self {
            Self::OffstageNarrator => [0.0, 4.2, 6.5],
            Self::Center => [0.0, 0.0, 0.0],
            Self::StageLeft => [-3.5, 0.0, 0.5],
            Self::StageRight => [3.5, 0.0, 0.5],
            Self::Upstage => [0.0, 0.2, -3.2],
        }
    }

    /// Stable snake-case label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OffstageNarrator => "offstage_narrator",
            Self::Center => "center",
            Self::StageLeft => "stage_left",
            Self::StageRight => "stage_right",
            Self::Upstage => "upstage",
        }
    }
}

/// Serde-compatible speaking state matching `ef-vrm-stage::SpeakingState`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum SpeakingStateHook {
    /// Quiet / ambient stance.
    #[default]
    Idle,
    /// Active voiced line delivery.
    Speaking,
}

impl SpeakingStateHook {
    /// Deterministic ordinal discriminant.
    #[must_use]
    pub const fn discriminant(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Speaking => 1,
        }
    }
}

/// Serde-compatible adaptive music state matching `ef-audio-director::MusicState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicStateHook {
    /// Quiet overworld exploration bed.
    ExplorationAmbient,
    /// Pre-match deck/commander setup pulse.
    MatchSetup,
    /// Opening turns before major escalation.
    DuelCalm,
    /// Active creature combat and rising board tension.
    CombatEscalation,
    /// High-stakes response stack tension layer.
    StackTension,
    /// Boss encounter first phase theme.
    BossPhaseOne,
    /// Boss phase two awakening with mandatory stinger transition.
    BossPhaseTwoTransition,
    /// Post-match victory fanfare.
    VictoryFanfare,
    /// Post-match defeat elegy.
    DefeatElegy,
}

impl MusicStateHook {
    /// Stable snake-case label matching `ef-audio-director`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExplorationAmbient => "exploration_ambient",
            Self::MatchSetup => "match_setup",
            Self::DuelCalm => "duel_calm",
            Self::CombatEscalation => "combat_escalation",
            Self::StackTension => "stack_tension",
            Self::BossPhaseOne => "boss_phase_one",
            Self::BossPhaseTwoTransition => "boss_phase_two_transition",
            Self::VictoryFanfare => "victory_fanfare",
            Self::DefeatElegy => "defeat_elegy",
        }
    }

    /// Deterministic ordinal discriminant.
    #[must_use]
    pub const fn discriminant(self) -> u8 {
        match self {
            Self::ExplorationAmbient => 0,
            Self::MatchSetup => 1,
            Self::DuelCalm => 2,
            Self::CombatEscalation => 3,
            Self::StackTension => 4,
            Self::BossPhaseOne => 5,
            Self::BossPhaseTwoTransition => 6,
            Self::VictoryFanfare => 7,
            Self::DefeatElegy => 8,
        }
    }
}

/// Serde-compatible camera focus target matching `ef-arena-table-ux::CameraFocusTarget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraFocusHook {
    /// Full-table tactical overview.
    Overview,
    /// Framed tightly on the active seat index (`0..4`).
    ActiveSeat(u64),
    /// Framed on the central combat lane.
    CombatLane,
    /// Framed on the center LIFO stack.
    StackCenter,
    /// Close-up inspection of a specific permanent object ID.
    InspectCard(u64),
}

impl CameraFocusHook {
    pub(crate) fn hash_into(&self, state: &mut u64) {
        match *self {
            Self::Overview => fnv_u8(state, 0),
            Self::ActiveSeat(seat) => {
                fnv_u8(state, 1);
                fnv_u64(state, seat);
            }
            Self::CombatLane => fnv_u8(state, 2),
            Self::StackCenter => fnv_u8(state, 3),
            Self::InspectCard(card_id) => {
                fnv_u8(state, 4);
                fnv_u64(state, card_id);
            }
        }
    }
}

/// Synchronized choreography track payload compatible with `ef-vfx-timeline`,
/// `ef-audio-director`, and `ef-vrm-summon-rig-bridge`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "track_type", rename_all = "snake_case")]
pub enum CueTrack {
    /// Drives a humanoid 3D rig clip transition.
    RigClip {
        /// Gameplay animation clip state.
        clip: AnimClipHook,
        /// Canonical clip name matching `ef-bevy-table-3d::rig_clip_spec`.
        rig_clip_name: String,
        /// Target object identifier owning the 3D rig.
        target_object_id: u64,
    },
    /// Drives a WGSL holographic or flash shader phase.
    VfxShader {
        /// Active summon lifecycle phase.
        phase: SummonPhase,
        /// Canonical shader asset key.
        shader_id: String,
        /// Normalized shader intensity in `0.0..=1.0`.
        intensity: f32,
        /// Target object identifier hosting the VFX emitter.
        target_object_id: u64,
    },
    /// Retargets the tabletop camera rig with optional damped impact shake.
    CameraBeat {
        /// Framing anchor.
        focus: CameraFocusHook,
        /// Normalized screen-shake impulse intensity (`0.0..=1.0`).
        shake_intensity: f32,
    },
    /// Fires a discrete SFX cue with optional music ducking and transition stinger.
    AudioSfx {
        /// Discrete tabletop sound cue.
        cue: SfxCueHook,
        /// Sidechain music attenuation in decibels (`<= 0.0`).
        duck_music_db: f32,
        /// Optional one-shot stinger identifier.
        stinger_id: Option<String>,
    },
    /// Triggers a synchronized voice line cue joined by `cue_id`.
    VoiceLineCue {
        /// Immutable audio cue join key.
        cue_id: String,
        /// Logical speaker role tag.
        speaker_role: String,
        /// Sidechain music attenuation in decibels (`<= 0.0`).
        duck_music_db: f32,
        /// Optional non-verbal performance token.
        non_verbal_tag: Option<String>,
    },
    /// Requests a beat-synced transition in `ef-audio-director`.
    MusicTransition {
        /// Target adaptive music state.
        target_state: MusicStateHook,
        /// Whether to align the crossfade on the next bar downbeat.
        beat_sync: bool,
        /// Optional mandatory transition stinger identifier.
        stinger_id: Option<String>,
    },
    /// Updates Stage3D actor slot and speaking state via `ef-vrm-summon-rig-bridge`.
    StageRigCue {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Target stage slot.
        slot: StageSlotHook,
        /// Actor speaking state.
        speaking_state: SpeakingStateHook,
        /// Scale multiplier applied to the holographic avatar.
        scale: f32,
    },
    /// Emits a deterministic frame-freeze hitstop pulse.
    HitstopPulse {
        /// Active summon phase.
        phase: SummonPhase,
        /// Freeze duration in milliseconds.
        duration_ms: u32,
        /// Impact intensity in `0.0..=1.0`.
        intensity: f32,
    },
    /// Spawns a bounded particle burst for the active summon phase.
    ParticleBurst {
        /// Active summon phase.
        phase: SummonPhase,
        /// Requested particle count.
        count: u32,
        /// Semantic emitter key (e.g. `"sigil_sparks"`, `"shatter_shards"`).
        emitter_id: String,
    },
}

impl CueTrack {
    pub(crate) const fn sort_rank(&self) -> u8 {
        match self {
            Self::CameraBeat { .. } => 0,
            Self::MusicTransition { .. } => 1,
            Self::StageRigCue { .. } => 2,
            Self::VfxShader { .. } => 3,
            Self::RigClip { .. } => 4,
            Self::HitstopPulse { .. } => 5,
            Self::ParticleBurst { .. } => 6,
            Self::AudioSfx { .. } => 7,
            Self::VoiceLineCue { .. } => 8,
        }
    }

    pub(crate) fn hash_into(&self, state: &mut u64) {
        fnv_u8(state, self.sort_rank());
        match self {
            Self::RigClip {
                clip,
                rig_clip_name,
                target_object_id,
            } => {
                fnv_str(state, clip.clip_name());
                fnv_str(state, rig_clip_name);
                fnv_u64(state, *target_object_id);
            }
            Self::VfxShader {
                phase,
                shader_id,
                intensity,
                target_object_id,
            } => {
                fnv_u8(state, phase.discriminant());
                fnv_str(state, shader_id);
                fnv_f32(state, *intensity);
                fnv_u64(state, *target_object_id);
            }
            Self::CameraBeat {
                focus,
                shake_intensity,
            } => {
                focus.hash_into(state);
                fnv_f32(state, *shake_intensity);
            }
            Self::AudioSfx {
                cue,
                duck_music_db,
                stinger_id,
            } => {
                fnv_u8(state, cue.discriminant());
                fnv_f32(state, *duck_music_db);
                fnv_opt_str(state, stinger_id.as_deref());
            }
            Self::VoiceLineCue {
                cue_id,
                speaker_role,
                duck_music_db,
                non_verbal_tag,
            } => {
                fnv_str(state, cue_id);
                fnv_str(state, speaker_role);
                fnv_f32(state, *duck_music_db);
                fnv_opt_str(state, non_verbal_tag.as_deref());
            }
            Self::MusicTransition {
                target_state,
                beat_sync,
                stinger_id,
            } => {
                fnv_u8(state, target_state.discriminant());
                fnv_bool(state, *beat_sync);
                fnv_opt_str(state, stinger_id.as_deref());
            }
            Self::StageRigCue {
                actor_id,
                slot,
                speaking_state,
                scale,
            } => {
                fnv_str(state, actor_id);
                fnv_str(state, slot.label());
                fnv_u8(state, speaking_state.discriminant());
                fnv_f32(state, *scale);
            }
            Self::HitstopPulse {
                phase,
                duration_ms,
                intensity,
            } => {
                fnv_u8(state, phase.discriminant());
                fnv_u32(state, *duration_ms);
                fnv_f32(state, *intensity);
            }
            Self::ParticleBurst {
                phase,
                count,
                emitter_id,
            } => {
                fnv_u8(state, phase.discriminant());
                fnv_u32(state, *count);
                fnv_str(state, emitter_id);
            }
        }
    }
}

/// Single timestamped choreography cue belonging to a compiled holographic summon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CueKeyframe {
    /// Scaled timestamp in milliseconds from sequence start.
    pub time_ms: u64,
    /// Domain-typed track event triggered at `time_ms`.
    pub track: CueTrack,
    /// Human-readable beat label for diagnostics and telemetry.
    pub label: String,
}

/// Tabletop placement record for a single card permanent in a [`BoardSnapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardTransform {
    /// Permanent object identifier.
    pub object_id: u64,
    /// Owning seat index (`0..4`).
    pub owner_seat: u8,
    /// World-space tabletop anchor `[x, y, z]`.
    pub position: [f32; 3],
    /// Whether the permanent is tapped.
    pub tapped: bool,
    /// Active form identifier (mutated by Boss Phase 2 transformations).
    pub form_id: String,
}

/// Deterministic tabletop board state snapshot used to verify bit-exact `0 ms` skip parity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardSnapshot {
    /// Authoritative game turn number.
    pub turn_number: u32,
    /// Active game step/phase label.
    pub phase_label: String,
    /// Primary summoned card object ID.
    pub active_card_id: u64,
    /// Active visual form identifier for the summoned entity.
    pub active_form_id: String,
    /// Tabletop Stage3D slot occupied by the summon.
    pub summoned_slot: StageSlotHook,
    /// True once the holographic entity is fully materialized on the board.
    pub hologram_materialized: bool,
    /// Resting adaptive music state.
    pub music_state: MusicStateHook,
    /// Resting rig animation clip.
    pub rig_clip: AnimClipHook,
    /// Resting speaking state.
    pub speaking_state: SpeakingStateHook,
    /// Resting camera focus target.
    pub camera_focus: CameraFocusHook,
    /// Four-player life totals.
    pub life_totals: [i32; 4],
    /// Counters tracked on the summoned permanent.
    pub counters: u32,
    /// Deterministic transforms of tabletop permanents (sorted by `object_id` when hashing).
    pub card_positions: Vec<CardTransform>,
}

impl BoardSnapshot {
    /// Creates a clean baseline tabletop snapshot for `active_card_id` at `summoned_slot`.
    #[must_use]
    pub fn baseline(active_card_id: u64, summoned_slot: StageSlotHook, form_id: &str) -> Self {
        Self {
            turn_number: 1,
            phase_label: "main_1".to_owned(),
            active_card_id,
            active_form_id: form_id.to_owned(),
            summoned_slot,
            hologram_materialized: false,
            music_state: MusicStateHook::DuelCalm,
            rig_clip: AnimClipHook::Idle,
            speaking_state: SpeakingStateHook::Idle,
            camera_focus: CameraFocusHook::Overview,
            life_totals: [40, 40, 40, 40],
            counters: 0,
            card_positions: vec![CardTransform {
                object_id: active_card_id,
                owner_seat: 0,
                position: summoned_slot.anchor_position(),
                tapped: false,
                form_id: form_id.to_owned(),
            }],
        }
    }

    /// Computes a deterministic bit-exact 64-bit FNV-1a digest over the entire board state.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut h = FNV_OFFSET_BASIS;
        fnv_u32(&mut h, self.turn_number);
        fnv_str(&mut h, &self.phase_label);
        fnv_u64(&mut h, self.active_card_id);
        fnv_str(&mut h, &self.active_form_id);
        fnv_str(&mut h, self.summoned_slot.label());
        fnv_bool(&mut h, self.hologram_materialized);
        fnv_u8(&mut h, self.music_state.discriminant());
        fnv_str(&mut h, self.rig_clip.clip_name());
        fnv_u8(&mut h, self.speaking_state.discriminant());
        self.camera_focus.hash_into(&mut h);
        for life in self.life_totals {
            fnv_i32(&mut h, life);
        }
        fnv_u32(&mut h, self.counters);
        fnv_u64(&mut h, self.card_positions.len() as u64);
        let mut sorted: Vec<&CardTransform> = self.card_positions.iter().collect();
        sorted.sort_by_key(|c| c.object_id);
        for card in sorted {
            fnv_u64(&mut h, card.object_id);
            fnv_u8(&mut h, card.owner_seat);
            fnv_vec3(&mut h, card.position);
            fnv_bool(&mut h, card.tapped);
            fnv_str(&mut h, &card.form_id);
        }
        h
    }
}
