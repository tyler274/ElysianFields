//! Strongly-typed Stage3D v1.0 interchange schema definitions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Target distribution tier governing voice-asset licensing checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionProfile {
    NonCommercial,
    Commercial,
}

/// Logical stage blocking zone for a performer or narrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageZone {
    OffstageNarrator,
    Center,
    StageLeft,
    StageRight,
    Upstage,
}

/// Camera framing preset for a performance beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraShot {
    NarratorOverlook,
    WideEstablish,
    MediumTwoShot,
    CloseupDialogue,
    DramaticPush,
}

/// Vocal processing preset applied during audio playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VocalFx {
    None,
    AeonResonance,
    StellaronWhisper,
    RadioComm,
    DreamscapeEcho,
    SamArmor,
    ScepterTelemetry,
}

/// Canonical emotional mood label for a beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Neutral,
    Relief,
    Suspicion,
    Joy,
    Fear,
    Anger,
    Sadness,
}

/// Delivery cadence preset for a beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    Slow,
    Normal,
    Fast,
}

/// Structural classification of a single beat in an act script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeatKind {
    Narration,
    Dialogue,
    Attribution,
    Epigraph,
    StageDirection,
}

/// Baseline vocal delivery register for a cast member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceBaseline {
    Neutral,
    Bright,
    Low,
    Brisk,
    Measured,
}

/// Sound-event cue category used in act timelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundCueType {
    Sfx,
    Amb,
    Music,
    BossPhase,
}

/// Root document for a single compiled Stage3D v1.0 act.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dAct {
    pub schema_version: String,
    pub volume_id: String,
    pub book_title: String,
    pub act_number: u32,
    pub act_title: String,
    pub narrator_persona: String,
    pub narrator_voice_id: String,
    pub distribution_profile: DistributionProfile,
    pub cast: Vec<CastEntry>,
    pub scenes: Vec<SceneEntry>,
    pub beats: Vec<BeatEntry>,
    #[serde(default)]
    pub sound_events: Vec<SoundEvent>,
}

/// Cast roster entry binding a speaker ID to voice and avatar assets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastEntry {
    pub id: String,
    pub voice_id: String,
    #[serde(default)]
    pub voicebox_zip: Option<String>,
    #[serde(default)]
    pub avatar_path: Option<String>,
    pub baseline: VoiceBaseline,
    pub style: String,
    pub non_commercial_only: bool,
    pub default_stage_zone: StageZone,
}

/// Scene metadata entry referenced by beats within the act.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneEntry {
    pub scene_id: String,
    pub chapter_id: String,
    pub title: String,
    pub pov: String,
    pub location: String,
    pub lighting_mood: String,
    #[serde(default)]
    pub participants: Vec<String>,
}

/// Single timed performance beat with staging, vocal, and facial hints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeatEntry {
    pub audio_cue_id: String,
    pub chapter_id: String,
    pub scene_id: String,
    pub speaker: String,
    pub is_frame_narrator: bool,
    pub kind: BeatKind,
    pub stage_zone: StageZone,
    pub stereo_pan: f32,
    pub camera_shot: CameraShot,
    pub lighting_mood: String,
    pub mood: Mood,
    pub intensity: u8,
    pub pace: Pace,
    pub pause_ms: u32,
    #[serde(default)]
    pub nv_tags: Vec<String>,
    pub facial_expression: String,
    #[serde(default)]
    pub blendshape_hint: BTreeMap<String, f32>,
    pub vocal_fx: VocalFx,
    pub text: String,
    #[serde(default)]
    pub omnivoice_performance_text: Option<String>,
    #[serde(default)]
    pub qwen_performance_text: Option<String>,
    #[serde(default)]
    pub qwen_instruct: Option<String>,
}

/// Sound-design cue embedded alongside act dialogue beats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundEvent {
    #[serde(default)]
    pub audio_cue_id: Option<String>,
    #[serde(default)]
    pub chapter_id: Option<String>,
    #[serde(default)]
    pub scene_id: Option<String>,
    pub cue_type: SoundCueType,
    #[serde(default)]
    pub track_id: Option<String>,
    #[serde(default)]
    pub phase: Option<u32>,
    #[serde(default)]
    pub detail: Option<String>,
}
