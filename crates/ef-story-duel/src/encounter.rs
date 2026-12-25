//! Encounter definitions, Stage3D cue hooks, seat specifications, and spoiler validation.

use std::collections::BTreeMap;

use ef_mtg_rules::{
    CardDef, CardDefId, ColorIdentity, CommanderLegality, FormatRules, ObjectId, PlayerId,
};
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, SoundCueType, SoundEvent, Stage3dAct,
    Stage3dValidationError, StageZone, VocalFx, VoiceBaseline, check_spoiler_firewall,
};
use serde::{Deserialize, Serialize};

use crate::bot::BotPersona;

/// High-level mode classifying an encounter entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncounterMode {
    /// Narrative duel against a scripted AI opponent.
    SinglePlayerStory,
    /// Multi-seat Commander pod running full APNAP turn rotation.
    MultiplayerCommanderPod {
        /// Expected number of seated players.
        seat_count: u8,
    },
    /// Guided tutorial duel with gentle onboarding cues.
    GuidedTutorial,
}

/// Recommended onboarding guidance tier hint paired with an encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceTierHint {
    /// Full step-by-step highlights, explanations, and safe pacing.
    HandHeld,
    /// Contextual reminders triggered only when helpful.
    ContextualHints,
    /// Minimal UI with on-demand coaching hints.
    CoachOnDemand,
    /// Streamlined interface for experienced players.
    Experienced,
}

/// Player-assist defaults recommended for an encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StoryAssistProfile {
    /// Whether safe checkpoint rewind is enabled for misclicks.
    pub safe_rewind_enabled: bool,
    /// Recommended starting guidance tier for new players.
    pub recommended_guidance_tier: GuidanceTierHint,
}

/// Single seated player or bot deck configuration within an encounter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSeatSpec {
    /// Unique rules player ID assigned to this seat.
    pub seat_id: PlayerId,
    /// Reader-facing seat display name.
    pub display_name: String,
    /// Commander card display name.
    pub commander_name: String,
    /// Commander color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Concise archetype label for deck preview UI.
    pub deck_archetype: String,
    /// Optional bot persona driving automated turns for this seat.
    pub bot_persona: Option<BotPersona>,
}

impl DeckSeatSpec {
    /// Builds a minimal commander [`CardDef`] representing this seat's leader.
    #[must_use]
    pub fn to_commander_card_def(&self, card_def_id: impl Into<String>) -> CardDef {
        CardDef {
            id: CardDefId::new(card_def_id),
            name: self.commander_name.clone(),
            color_identity: self.color_identity,
            is_legendary: true,
            is_basic_land: false,
            can_be_commander: true,
            commander_legality: CommanderLegality::Single,
            power_toughness: None,
        }
    }
}

/// Deterministic trigger condition for a Stage3D narrative/audio cue hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoryBeatTrigger {
    /// Fires when the duel begins before Turn 1 steps execute.
    OnDuelStart,
    /// Fires once the turn counter reaches the specified 1-based turn number.
    OnTurnNumber(u32),
    /// Fires when `player`'s life total drops to or below `life`.
    OnPlayerLifeAtOrBelow {
        /// Monitored player seat.
        player: PlayerId,
        /// Inclusive life threshold.
        life: i32,
    },
    /// Fires when the specified commander object is cast for the first time.
    OnCommanderFirstCast(ObjectId),
    /// Fires when an encounter transitions into the given boss phase.
    OnBossPhaseShift {
        /// 1-based boss phase index.
        phase: u8,
    },
    /// Fires when the lead seat wins the encounter.
    OnDuelVictory,
    /// Fires when the lead seat loses or is eliminated.
    OnDuelDefeat,
}

/// Stage3D audio, music, and caption cue hook bound to a [`StoryBeatTrigger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage3dCueHook {
    /// Condition determining when this cue fires.
    pub trigger: StoryBeatTrigger,
    /// Stage3D volume identifier (for example, `book-01`).
    pub volume_id: String,
    /// Stage3D act number within the volume.
    pub act_number: u32,
    /// Unique cue identifier emitted into simulation reports.
    pub audio_cue_id: String,
    /// Optional music track identifier to start or cross-fade.
    pub music_track_id: Option<String>,
    /// Optional boss phase marker for Stage3D sound events.
    pub boss_phase: Option<u8>,
    /// Short spoiler-safe subtitle preview for the cue.
    pub caption_preview: String,
}

impl Stage3dCueHook {
    /// Converts this cue hook into a [`SoundEvent`] for Stage3D timeline interchange.
    #[must_use]
    pub fn to_sound_event(&self) -> SoundEvent {
        let cue_type = if self.boss_phase.is_some() {
            SoundCueType::BossPhase
        } else if self.music_track_id.is_some() {
            SoundCueType::Music
        } else {
            SoundCueType::Sfx
        };

        SoundEvent {
            audio_cue_id: Some(self.audio_cue_id.clone()),
            chapter_id: None,
            scene_id: None,
            cue_type,
            track_id: self.music_track_id.clone(),
            phase: self.boss_phase.map(u32::from),
            detail: Some(self.caption_preview.clone()),
        }
    }
}

/// Complete specification of a playable story encounter or Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryEncounterSpec {
    /// Stable unique encounter identifier.
    pub encounter_id: String,
    /// Reader-facing title for selection menus.
    pub title: String,
    /// Encounter mode (tutorial, story duel, or multiplayer pod).
    pub mode: EncounterMode,
    /// Rules format governing starting life and Commander rules.
    pub format: FormatRules,
    /// Seated participants in deterministic turn order.
    pub seats: Vec<DeckSeatSpec>,
    /// Primary Stage3D volume identifier paired with this encounter.
    pub stage3d_volume_id: String,
    /// Primary Stage3D act number paired with this encounter.
    pub stage3d_act_number: u32,
    /// Ordered narrative/audio cue hooks evaluated during play.
    pub cue_hooks: Vec<Stage3dCueHook>,
    /// Default onboarding and safe-rewind settings.
    pub assist: StoryAssistProfile,
}

impl StoryEncounterSpec {
    /// Validates reader-facing encounter fields against `ef-stage3d-core`'s early-volume
    /// spoiler firewall.
    pub fn validate_spoiler_firewall(&self) -> Result<(), Vec<Stage3dValidationError>> {
        let mut errors = Vec::new();
        let primary_act = self.build_firewall_projection(&self.stage3d_volume_id);
        if let Err(primary_errors) = check_spoiler_firewall(&primary_act) {
            errors.extend(primary_errors);
        }

        for hook in &self.cue_hooks {
            if hook.volume_id != self.stage3d_volume_id {
                let hook_act = Stage3dAct {
                    schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
                    volume_id: hook.volume_id.clone(),
                    book_title: self.title.clone(),
                    act_number: hook.act_number,
                    act_title: self.encounter_id.clone(),
                    narrator_persona: "narrator".to_owned(),
                    narrator_voice_id: "narrator-default".to_owned(),
                    distribution_profile: DistributionProfile::NonCommercial,
                    cast: Vec::new(),
                    scenes: Vec::new(),
                    beats: vec![BeatEntry {
                        audio_cue_id: hook.audio_cue_id.clone(),
                        chapter_id: self.encounter_id.clone(),
                        scene_id: self.encounter_id.clone(),
                        speaker: "narrator".to_owned(),
                        is_frame_narrator: true,
                        kind: BeatKind::StageDirection,
                        stage_zone: StageZone::OffstageNarrator,
                        stereo_pan: 0.0,
                        camera_shot: CameraShot::NarratorOverlook,
                        lighting_mood: "neutral".to_owned(),
                        mood: Mood::Neutral,
                        intensity: 0,
                        pace: Pace::Normal,
                        pause_ms: 0,
                        nv_tags: Vec::new(),
                        facial_expression: "neutral".to_owned(),
                        blendshape_hint: BTreeMap::new(),
                        vocal_fx: VocalFx::None,
                        text: hook.caption_preview.clone(),
                        omnivoice_performance_text: None,
                        qwen_performance_text: None,
                        qwen_instruct: None,
                    }],
                    sound_events: vec![hook.to_sound_event()],
                };
                if let Err(hook_errors) = check_spoiler_firewall(&hook_act) {
                    errors.extend(hook_errors);
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn build_firewall_projection(&self, volume_id: &str) -> Stage3dAct {
        let cast = self
            .seats
            .iter()
            .map(|seat| CastEntry {
                id: seat.seat_id.to_string(),
                voice_id: "narrator-default".to_owned(),
                voicebox_zip: None,
                avatar_path: None,
                baseline: VoiceBaseline::Neutral,
                style: seat.deck_archetype.clone(),
                non_commercial_only: false,
                default_stage_zone: StageZone::Center,
            })
            .collect();

        let scenes = self
            .seats
            .iter()
            .map(|seat| SceneEntry {
                scene_id: format!("seat-{}", seat.seat_id.0),
                chapter_id: self.encounter_id.clone(),
                title: format!("{} — {}", seat.display_name, seat.commander_name),
                pov: seat.display_name.clone(),
                location: self.encounter_id.clone(),
                lighting_mood: "neutral".to_owned(),
                participants: vec![seat.seat_id.to_string()],
            })
            .collect();

        let beats = self
            .cue_hooks
            .iter()
            .map(|hook| BeatEntry {
                audio_cue_id: hook.audio_cue_id.clone(),
                chapter_id: self.encounter_id.clone(),
                scene_id: format!("seat-{}", self.seats.first().map_or(0, |s| s.seat_id.0)),
                speaker: "narrator".to_owned(),
                is_frame_narrator: true,
                kind: BeatKind::StageDirection,
                stage_zone: StageZone::OffstageNarrator,
                stereo_pan: 0.0,
                camera_shot: CameraShot::NarratorOverlook,
                lighting_mood: "neutral".to_owned(),
                mood: Mood::Neutral,
                intensity: 0,
                pace: Pace::Normal,
                pause_ms: 0,
                nv_tags: Vec::new(),
                facial_expression: "neutral".to_owned(),
                blendshape_hint: BTreeMap::new(),
                vocal_fx: VocalFx::None,
                text: hook.caption_preview.clone(),
                omnivoice_performance_text: None,
                qwen_performance_text: None,
                qwen_instruct: None,
            })
            .collect();

        let sound_events = self
            .cue_hooks
            .iter()
            .map(Stage3dCueHook::to_sound_event)
            .collect();

        Stage3dAct {
            schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
            volume_id: volume_id.to_owned(),
            book_title: self.title.clone(),
            act_number: self.stage3d_act_number,
            act_title: self.encounter_id.clone(),
            narrator_persona: "narrator".to_owned(),
            narrator_voice_id: "narrator-default".to_owned(),
            distribution_profile: DistributionProfile::NonCommercial,
            cast,
            scenes,
            beats,
            sound_events,
        }
    }
}
