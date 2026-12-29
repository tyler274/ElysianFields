//! Offline-first local LLM character banter engine with OpenAI-compatible/llama.cpp
//! wire JSON structs, 8 HSR voice-card personas, dynamic audio/weather direction,
//! chapter-indexed fail-closed Spoiler Firewall, strict latency fallback, commercial
//! narrator UUID gating, and zero-assumption `#[cfg(kani)]` harnesses.
//!
//! No network I/O is performed anywhere in this module. `endpoint_url` is strictly a
//! loopback-validated configuration placeholder for host runtimes that inject a custom
//! [`LocalLlmBackend`].

use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, contains_gated_spoiler, normalize_spoiler_scan_key,
};
use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dynamic_narrator::{DirectedAudioCue, NarrationTriggerReason, is_printable_ascii};
use crate::error::VoiceDirectorError;
use crate::types::{
    AHA_NARRATOR_SPEAKER_ID, BPS_SCALE, CuePriority, FALLBACK_VOICE_ID, VoiceEventKind,
    is_valid_omnivoice_tag,
};

/// Wire schema version embedded in banter prompts and JSON payloads.
pub const BANTER_SCHEMA_VERSION: &str = "ef.local_llm.banter_cue.v1";

/// Default local model identifier advertised in [`LocalLlmChatRequest`].
pub const DEFAULT_LOCAL_LLM_MODEL: &str = "qwen2.5-7b-instruct-q4_k_m";

/// Default loopback OpenAI-compatible/llama.cpp endpoint placeholder (never dialed here).
pub const DEFAULT_LOCAL_LLM_ENDPOINT: &str = "http://127.0.0.1:8080/v1/chat/completions";

/// Default maximum latency budget (ms) before failing closed to offline fallback.
pub const DEFAULT_MAX_LATENCY_MS: u64 = 1_500;

/// Default maximum generated tokens requested from an injected backend.
pub const DEFAULT_BANTER_MAX_TOKENS: u32 = 192;

/// Maximum permitted byte length for a generated banter line.
pub const MAX_BANTER_DIALOGUE_LEN: usize = 220;

/// Minimum allowed BGM ducking attenuation in integer decibels.
pub const MIN_AUDIO_DUCK_DB: i16 = -24;

/// Maximum allowed BGM ducking attenuation in integer decibels (unity).
pub const MAX_AUDIO_DUCK_DB: i16 = 0;

/// Minimum allowed music intensity delta in basis points (`-50.00%`).
pub const MIN_MUSIC_INTENSITY_DELTA_BPS: i16 = -5_000;

/// Maximum allowed music intensity delta in basis points (`+50.00%`).
pub const MAX_MUSIC_INTENSITY_DELTA_BPS: i16 = 5_000;

/// Chapter gate at which the restricted v4.x frame-narrator true name unlocks.
pub const FRAME_TRUE_NAME_MIN_CHAPTER: u16 = 500;

/// Commercially cleared narrator UUID used when commercial builds fail closed.
pub const COMMERCIAL_NARRATOR_FALLBACK_UUID: &str = FALLBACK_VOICE_ID;

/// Restricted v4.x frame-narrator token constructed via `concat!` to keep source clean.
const RESTRICTED_FRAME_NAME: &str = concat!("ni", "hilux");

/// Formats a raw speaker identifier into a reader-facing display name for
/// narrator commercial-fallback framing (e.g. `"stelle"` -> `"Stelle"`,
/// `"dan_heng"` -> `"Dan Heng"`, `"march_7th"` -> `"March 7th"`).
pub(crate) fn format_speaker_display_name(raw_id: &str) -> String {
    let trimmed = raw_id.trim();
    if trimmed.is_empty() {
        return "Narrator".to_owned();
    }
    if let Some(persona) = PersonaId::from_speaker_id(trimmed) {
        return persona.voice_card().display_name.to_owned();
    }
    let mut parts = Vec::new();
    for word in trimmed.split(|c: char| c == '_' || c.is_ascii_whitespace()) {
        if word.is_empty() {
            continue;
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            let mut formatted = String::with_capacity(word.len());
            formatted.push(first.to_ascii_uppercase());
            formatted.push_str(chars.as_str());
            parts.push(formatted);
        }
    }
    if parts.is_empty() {
        "Narrator".to_owned()
    } else {
        parts.join(" ")
    }
}

/// Canonical set of 8 voiced character and frame-narrator personas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaId {
    Stelle,
    Kafka,
    Firefly,
    March7th,
    DanHeng,
    Herta,
    Aventurine,
    AhaFrameNarrator,
}

impl PersonaId {
    /// Returns all eight canonical persona identifiers in stable order.
    #[must_use]
    pub const fn all() -> [Self; 8] {
        [
            Self::Stelle,
            Self::Kafka,
            Self::Firefly,
            Self::March7th,
            Self::DanHeng,
            Self::Herta,
            Self::Aventurine,
            Self::AhaFrameNarrator,
        ]
    }

    /// Maps an index in `0..8` to a [`PersonaId`] deterministically without panicking.
    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index % 8 {
            0 => Self::Stelle,
            1 => Self::Kafka,
            2 => Self::Firefly,
            3 => Self::March7th,
            4 => Self::DanHeng,
            5 => Self::Herta,
            6 => Self::Aventurine,
            _ => Self::AhaFrameNarrator,
        }
    }

    /// Canonical snake-case speaker identifier matching the cue catalog.
    #[must_use]
    pub const fn speaker_id(self) -> &'static str {
        match self {
            Self::Stelle => "stelle",
            Self::Kafka => "kafka",
            Self::Firefly => "firefly",
            Self::March7th => "march_7th",
            Self::DanHeng => "dan_heng",
            Self::Herta => "herta",
            Self::Aventurine => "aventurine",
            Self::AhaFrameNarrator => AHA_NARRATOR_SPEAKER_ID,
        }
    }

    /// Parses a speaker identifier string back into a [`PersonaId`].
    #[must_use]
    pub fn from_speaker_id(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "stelle" => Some(Self::Stelle),
            "kafka" => Some(Self::Kafka),
            "firefly" => Some(Self::Firefly),
            "march_7th" | "march7th" => Some(Self::March7th),
            "dan_heng" | "danheng" => Some(Self::DanHeng),
            "herta" => Some(Self::Herta),
            "aventurine" => Some(Self::Aventurine),
            "aha_narrator" | "aha" | "aeon_aha" | "aha_frame_narrator" => {
                Some(Self::AhaFrameNarrator)
            }
            _ => None,
        }
    }

    /// Returns the static voice-card persona profile for this character.
    #[must_use]
    pub const fn voice_card(self) -> VoiceCardPersona {
        match self {
            Self::Stelle => VoiceCardPersona {
                persona: Self::Stelle,
                speaker_id: "stelle",
                display_name: "Stelle",
                voice_archetype: "Deadpan Cosmic Raccoon",
                cadence_notes: "Dry, concise, unbothered phrasing with understated comedic timing.",
                signature_tags: &["[deadpan]", "[heh]", "[pause:0.3s]"],
                qwen_tts_style: "dry_deadpan_grounded",
                default_emotion: "deadpan",
                base_duck_db: -6,
                base_music_intensity_delta_bps: 400,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Young adult female alto, dry deadpan delivery, calm grounded pacing.",
                min_chapter_unlocked: 1,
            },
            Self::Kafka => VoiceCardPersona {
                persona: Self::Kafka,
                speaker_id: "kafka",
                display_name: "Kafka",
                voice_archetype: "Velvet Tactician",
                cadence_notes: "Measured whispers, unhurried poise, quiet inevitability.",
                signature_tags: &["[whisper]", "[heh]", "[pause:0.35s]"],
                qwen_tts_style: "velvet_calm_conspiratorial",
                default_emotion: "velvet",
                base_duck_db: -9,
                base_music_intensity_delta_bps: 750,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Mature female contralto, silky unhurried poise, intimate theatrical cadence.",
                min_chapter_unlocked: 1,
            },
            Self::Firefly => VoiceCardPersona {
                persona: Self::Firefly,
                speaker_id: "firefly",
                display_name: "Firefly",
                voice_archetype: "Earnest Blaze",
                cadence_notes: "Warm and sincere in quiet moments, resolute and sharp under fire.",
                signature_tags: &["[breath]", "[shout]", "[pause:0.2s]"],
                qwen_tts_style: "earnest_warm_to_fierce",
                default_emotion: "fierce",
                base_duck_db: -7,
                base_music_intensity_delta_bps: 1_200,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Bright mezzo-soprano, warm earnest tone turning fiercely resolute in combat.",
                min_chapter_unlocked: 1,
            },
            Self::March7th => VoiceCardPersona {
                persona: Self::March7th,
                speaker_id: "march_7th",
                display_name: "March 7th",
                voice_archetype: "Bright Spark",
                cadence_notes: "Upbeat, reactive, quick exclamations with playful warmth.",
                signature_tags: &["[gasp]", "[laugh]", "[pause:0.2s]"],
                qwen_tts_style: "bright_reactive_cheerful",
                default_emotion: "excited",
                base_duck_db: -5,
                base_music_intensity_delta_bps: 650,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Energetic youthful soprano, bubbly expressive intonation, quick playful cadence.",
                min_chapter_unlocked: 1,
            },
            Self::DanHeng => VoiceCardPersona {
                persona: Self::DanHeng,
                speaker_id: "dan_heng",
                display_name: "Dan Heng",
                voice_archetype: "Archival Sentinel",
                cadence_notes: "Spare, exact, composed statements with minimal ornamentation.",
                signature_tags: &["[sigh]", "[tone:measured]", "[pause:0.25s]"],
                qwen_tts_style: "restrained_analytical_calm",
                default_emotion: "calm",
                base_duck_db: -8,
                base_music_intensity_delta_bps: -350,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Calm baritone-tenor, disciplined measured phrasing, dry scholarly restraint.",
                min_chapter_unlocked: 1,
            },
            Self::Herta => VoiceCardPersona {
                persona: Self::Herta,
                speaker_id: "herta",
                display_name: "Herta",
                voice_archetype: "Imperious Savant",
                cadence_notes: "Brisk, crisp, amused detachment from ordinary table drama.",
                signature_tags: &["[heh]", "[sigh]", "[tone:brisk]"],
                qwen_tts_style: "brisk_imperious_amused",
                default_emotion: "imperious",
                base_duck_db: -6,
                base_music_intensity_delta_bps: 300,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Crisp young female voice, brisk clipped phrasing, amused genius detachment.",
                min_chapter_unlocked: 1,
            },
            Self::Aventurine => VoiceCardPersona {
                persona: Self::Aventurine,
                speaker_id: "aventurine",
                display_name: "Aventurine",
                voice_archetype: "High-Stakes Gambler",
                cadence_notes: "Smooth wager banter, confident pauses, pricing risk with a smile.",
                signature_tags: &["[heh]", "[tone:smooth]", "[pause:0.3s]"],
                qwen_tts_style: "silky_playful_high_stakes",
                default_emotion: "smug",
                base_duck_db: -7,
                base_music_intensity_delta_bps: 900,
                commercial_safe: false,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Smooth playful tenor, charismatic gambler cadence, poised rhythmic pauses.",
                min_chapter_unlocked: 1,
            },
            Self::AhaFrameNarrator => VoiceCardPersona {
                persona: Self::AhaFrameNarrator,
                speaker_id: AHA_NARRATOR_SPEAKER_ID,
                display_name: "Aha Frame Narrator",
                voice_archetype: "Wry Cosmic Storyteller",
                cadence_notes: "Observant, theatrical, witty close-third framing without breaking POV.",
                signature_tags: &["[laugh]", "[heh]", "[tone:wry]"],
                qwen_tts_style: "theatrical_wry_storyteller",
                default_emotion: "wry",
                base_duck_db: -10,
                base_music_intensity_delta_bps: 1_100,
                commercial_safe: true,
                fallback_voice_id: FALLBACK_VOICE_ID,
                design_prompt: "Warm theatrical baritone storyteller, wry cosmic humor, crisp clear diction.",
                min_chapter_unlocked: 1,
            },
        }
    }
}

/// Static voice-card persona profile describing cadence, audio mix bias, and licensing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceCardPersona {
    pub persona: PersonaId,
    pub speaker_id: &'static str,
    pub display_name: &'static str,
    pub voice_archetype: &'static str,
    pub cadence_notes: &'static str,
    pub signature_tags: &'static [&'static str],
    pub qwen_tts_style: &'static str,
    pub default_emotion: &'static str,
    pub base_duck_db: i16,
    pub base_music_intensity_delta_bps: i16,
    pub commercial_safe: bool,
    pub fallback_voice_id: &'static str,
    pub design_prompt: &'static str,
    pub min_chapter_unlocked: u16,
}

/// Returns all eight canonical character and narrator voice-card persona profiles.
#[must_use]
pub const fn canonical_voice_card_personas() -> [VoiceCardPersona; 8] {
    [
        PersonaId::Stelle.voice_card(),
        PersonaId::Kafka.voice_card(),
        PersonaId::Firefly.voice_card(),
        PersonaId::March7th.voice_card(),
        PersonaId::DanHeng.voice_card(),
        PersonaId::Herta.voice_card(),
        PersonaId::Aventurine.voice_card(),
        PersonaId::AhaFrameNarrator.voice_card(),
    ]
}

/// Ambient tabletop weather state feeding rain/thunder banter and audio reactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherCondition {
    Clear,
    Overcast,
    Drizzle,
    HeavyRain,
    Thunderstorm,
}

impl WeatherCondition {
    /// Canonical snake-case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Overcast => "overcast",
            Self::Drizzle => "drizzle",
            Self::HeavyRain => "heavy_rain",
            Self::Thunderstorm => "thunderstorm",
        }
    }
}

/// Gameplay and atmospheric triggers handled by the local LLM banter director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BanterTriggerEvent {
    /// Commander attacking or dealing combat damage.
    CommanderCombat {
        attacker: String,
        target: String,
        damage: u32,
        commander_damage: u32,
        lethal: bool,
    },
    /// Commander recast after paying CR 903.8 commander tax.
    CommanderTax {
        commander_name: String,
        tax_paid: u8,
        cast_count: u8,
    },
    /// Political Ante wager locked, contested, or settled.
    AnteWager {
        deal_id: String,
        stake_count: u16,
        enforced_by_npc: bool,
        settled: bool,
    },
    /// Dynamic rain or thunder strike event over the tabletop.
    WeatherThunder {
        condition: WeatherCondition,
        rain_intensity_bps: u16,
        thunder_strike: bool,
        flash_delay_ms: u32,
    },
}

impl BanterTriggerEvent {
    /// Maps this trigger into the core [`VoiceEventKind`] enum.
    #[must_use]
    pub const fn voice_event_kind(&self) -> VoiceEventKind {
        match self {
            Self::CommanderCombat { lethal: true, .. } => VoiceEventKind::LethalSwing,
            Self::CommanderCombat { lethal: false, .. } => VoiceEventKind::CommanderCast,
            Self::CommanderTax { .. } => VoiceEventKind::CommanderCast,
            Self::AnteWager { settled: true, .. } => VoiceEventKind::MonarchCrownStolen,
            Self::AnteWager { settled: false, .. } => VoiceEventKind::Betrayal,
            Self::WeatherThunder {
                thunder_strike: true,
                ..
            } => VoiceEventKind::StackOverflowChain,
            Self::WeatherThunder {
                thunder_strike: false,
                ..
            } => VoiceEventKind::EmoteTriggered,
        }
    }

    /// Maps this trigger to its scheduler [`CuePriority`].
    #[must_use]
    pub const fn priority(&self) -> CuePriority {
        match self {
            Self::CommanderCombat { lethal: true, .. } => CuePriority::Critical,
            Self::CommanderCombat { lethal: false, .. } => CuePriority::Standard,
            Self::CommanderTax { tax_paid, .. } if *tax_paid >= 6 => CuePriority::Dramatic,
            Self::CommanderTax { .. } => CuePriority::Standard,
            Self::AnteWager { .. } => CuePriority::Dramatic,
            Self::WeatherThunder {
                thunder_strike: true,
                ..
            } => CuePriority::Dramatic,
            Self::WeatherThunder {
                thunder_strike: false,
                ..
            } => CuePriority::Ambient,
        }
    }

    /// Short canonical tag used in cue IDs and prompt headers.
    #[must_use]
    pub const fn event_tag(&self) -> &'static str {
        match self {
            Self::CommanderCombat { lethal: true, .. } => "commander_combat_lethal",
            Self::CommanderCombat { lethal: false, .. } => "commander_combat",
            Self::CommanderTax { .. } => "commander_tax",
            Self::AnteWager { settled: true, .. } => "ante_wager_settled",
            Self::AnteWager { settled: false, .. } => "ante_wager_locked",
            Self::WeatherThunder {
                thunder_strike: true,
                ..
            } => "weather_thunder_strike",
            Self::WeatherThunder {
                thunder_strike: false,
                ..
            } => "weather_rain",
        }
    }

    /// Default audio/animation weather reaction label for rain or thunder cues.
    #[must_use]
    pub const fn default_weather_reaction(&self) -> Option<&'static str> {
        match self {
            Self::WeatherThunder {
                thunder_strike: true,
                ..
            } => Some("duck_for_thunder_roll"),
            Self::WeatherThunder {
                condition: WeatherCondition::HeavyRain | WeatherCondition::Thunderstorm,
                ..
            } => Some("speak_above_rain"),
            Self::WeatherThunder {
                condition: WeatherCondition::Drizzle,
                ..
            } => Some("soft_rain_backdrop"),
            _ => None,
        }
    }

    /// Produces a compact pure-ASCII event summary for prompt construction.
    #[must_use]
    pub fn prompt_summary_ascii(&self) -> String {
        match self {
            Self::CommanderCombat {
                attacker,
                target,
                damage,
                commander_damage,
                lethal,
            } => format!(
                "commander_combat attacker={} target={} damage={damage} cmd_dmg={commander_damage} lethal={lethal}",
                sanitize_prompt_token(attacker, "commander"),
                sanitize_prompt_token(target, "opponent"),
            ),
            Self::CommanderTax {
                commander_name,
                tax_paid,
                cast_count,
            } => format!(
                "commander_tax commander={} tax_paid={tax_paid} cast_count={cast_count}",
                sanitize_prompt_token(commander_name, "commander"),
            ),
            Self::AnteWager {
                deal_id,
                stake_count,
                enforced_by_npc,
                settled,
            } => format!(
                "ante_wager deal={} stakes={stake_count} npc_enforced={enforced_by_npc} settled={settled}",
                sanitize_prompt_token(deal_id, "wager"),
            ),
            Self::WeatherThunder {
                condition,
                rain_intensity_bps,
                thunder_strike,
                flash_delay_ms,
            } => format!(
                "weather condition={} rain_bps={} thunder={thunder_strike} flash_delay_ms={flash_delay_ms}",
                condition.as_str(),
                (*rain_intensity_bps).min(BPS_SCALE),
            ),
        }
    }
}

/// Request context passed to [`generate_banter_cue`] and [`LocalLlmBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanterRequestContext {
    pub persona: PersonaId,
    pub trigger: BanterTriggerEvent,
    /// Current reader/player story chapter index for the Spoiler Firewall.
    pub current_chapter: u16,
    pub distribution_profile: DistributionProfile,
    pub seed: u64,
    /// Maximum allowed backend latency in milliseconds before fail-closed fallback.
    pub max_latency_ms: u64,
    pub model_id: String,
    /// Optional loopback endpoint placeholder (never dialed by this crate).
    pub endpoint_url: Option<String>,
}

impl BanterRequestContext {
    /// Constructs a context using safe defaults (`DEFAULT_MAX_LATENCY_MS`, offline-only).
    #[must_use]
    pub fn new(
        persona: PersonaId,
        trigger: BanterTriggerEvent,
        current_chapter: u16,
        distribution_profile: DistributionProfile,
        seed: u64,
    ) -> Self {
        Self {
            persona,
            trigger,
            current_chapter,
            distribution_profile,
            seed,
            max_latency_ms: DEFAULT_MAX_LATENCY_MS,
            model_id: DEFAULT_LOCAL_LLM_MODEL.to_owned(),
            endpoint_url: None,
        }
    }
}

/// OpenAI-compatible chat message role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

/// Single message inside an OpenAI-compatible / llama.cpp chat completion payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

/// Optional JSON output constraint for OpenAI-compatible / llama.cpp servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatResponseFormat {
    #[serde(rename = "type")]
    pub kind: String,
}

impl ChatResponseFormat {
    /// Returns `{ "type": "json_object" }`.
    #[must_use]
    pub fn json_object() -> Self {
        Self {
            kind: "json_object".to_owned(),
        }
    }
}

/// OpenAI-compatible / llama.cpp `/v1/chat/completions` wire request JSON struct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalLlmChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    pub max_tokens: u32,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<ChatResponseFormat>,
}

impl LocalLlmChatRequest {
    /// Builds a pure-ASCII, schema-constrained chat request for a [`BanterRequestContext`].
    #[must_use]
    pub fn build_banter_request(ctx: &BanterRequestContext) -> Self {
        let card = ctx.persona.voice_card();
        let system_content = format!(
            "You are {display} ({archetype}). Cadence: {cadence} \
Respond strictly as JSON matching {BANTER_SCHEMA_VERSION} with keys: \
dialogue_line, emotion_tag, omnivoice_tag, audio_duck_db, music_intensity_delta, \
weather_thunder_reaction. Use printable ASCII only. Current chapter index is {chapter}; \
never leak future-chapter lore or restricted narrator identities.",
            display = card.display_name,
            archetype = card.voice_archetype,
            cadence = card.cadence_notes,
            chapter = ctx.current_chapter,
        );
        let user_content = format!(
            "speaker={} profile={:?} event={}",
            card.speaker_id,
            ctx.distribution_profile,
            ctx.trigger.prompt_summary_ascii(),
        );
        Self {
            model: if ctx.model_id.trim().is_empty() {
                DEFAULT_LOCAL_LLM_MODEL.to_owned()
            } else {
                ctx.model_id.clone()
            },
            messages: vec![
                ChatMessage {
                    role: ChatRole::System,
                    content: system_content,
                },
                ChatMessage {
                    role: ChatRole::User,
                    content: user_content,
                },
            ],
            temperature: 0.65,
            max_tokens: DEFAULT_BANTER_MAX_TOKENS,
            stream: false,
            seed: Some(ctx.seed),
            stop: Vec::new(),
            response_format: Some(ChatResponseFormat::json_object()),
        }
    }

    /// Validates structural bounds and pure-ASCII prompt hygiene.
    pub fn validate(&self) -> Result<(), VoiceDirectorError> {
        if self.model.trim().is_empty() || !is_printable_ascii(&self.model) {
            return Err(VoiceDirectorError::InvalidConfig {
                reason: "model must be non-empty printable ASCII".to_owned(),
            });
        }
        if self.messages.is_empty() {
            return Err(VoiceDirectorError::InvalidConfig {
                reason: "messages must not be empty".to_owned(),
            });
        }
        if !self.temperature.is_finite() || !(0.0..=2.0).contains(&self.temperature) {
            return Err(VoiceDirectorError::InvalidConfig {
                reason: "temperature must be finite and within 0.0..=2.0".to_owned(),
            });
        }
        if self.max_tokens == 0 {
            return Err(VoiceDirectorError::InvalidConfig {
                reason: "max_tokens must be >= 1".to_owned(),
            });
        }
        for msg in &self.messages {
            if !is_printable_ascii(&msg.content) {
                return Err(VoiceDirectorError::InvalidConfig {
                    reason: "chat message content must be printable ASCII".to_owned(),
                });
            }
        }
        Ok(())
    }

    /// Serializes this request into OpenAI-compatible wire JSON.
    pub fn to_json(&self) -> Result<String, VoiceDirectorError> {
        serde_json::to_string(self).map_err(|e| VoiceDirectorError::JsonCodec(e.to_string()))
    }

    /// Deserializes a request from OpenAI-compatible wire JSON.
    pub fn from_json(raw: &str) -> Result<Self, VoiceDirectorError> {
        if raw.len() > crate::director::MAX_DIRECTOR_JSON_BYTES {
            return Err(VoiceDirectorError::JsonCodec(format!(
                "chat request JSON length {} exceeds max {}",
                raw.len(),
                crate::director::MAX_DIRECTOR_JSON_BYTES
            )));
        }
        serde_json::from_str(raw).map_err(|e| VoiceDirectorError::JsonCodec(e.to_string()))
    }
}

/// Single choice in an OpenAI-compatible / llama.cpp chat completion response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatChoice {
    pub index: u32,
    pub message: ChatMessage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
}

/// Optional token usage metadata returned by local inference servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

/// OpenAI-compatible / llama.cpp `/v1/chat/completions` wire response JSON struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmChatResponse {
    pub id: String,
    pub object: String,
    pub model: String,
    pub choices: Vec<ChatChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ChatUsage>,
    /// Measured inference latency in milliseconds (enforced against `max_latency_ms`).
    #[serde(default)]
    pub latency_ms: u64,
}

impl LocalLlmChatResponse {
    /// Returns the assistant content of the first choice, if present.
    #[must_use]
    pub fn first_content(&self) -> Option<&str> {
        self.choices.first().map(|c| c.message.content.as_str())
    }

    /// Serializes this response into OpenAI-compatible wire JSON.
    pub fn to_json(&self) -> Result<String, VoiceDirectorError> {
        serde_json::to_string(self).map_err(|e| VoiceDirectorError::JsonCodec(e.to_string()))
    }

    /// Deserializes a response from OpenAI-compatible wire JSON.
    pub fn from_json(raw: &str) -> Result<Self, VoiceDirectorError> {
        if raw.len() > crate::director::MAX_DIRECTOR_JSON_BYTES {
            return Err(VoiceDirectorError::JsonCodec(format!(
                "chat response JSON length {} exceeds max {}",
                raw.len(),
                crate::director::MAX_DIRECTOR_JSON_BYTES
            )));
        }
        serde_json::from_str(raw).map_err(|e| VoiceDirectorError::JsonCodec(e.to_string()))
    }
}

/// Inner JSON payload expected inside `choices[0].message.content`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct BanterWirePayload {
    #[serde(default)]
    speaker_id: Option<String>,
    dialogue_line: String,
    emotion_tag: String,
    #[serde(default)]
    omnivoice_tag: Option<String>,
    audio_duck_db: i16,
    music_intensity_delta: i16,
    #[serde(default)]
    weather_thunder_reaction: Option<String>,
}

/// Validated, spoiler-filtered, licensing-gated banter cue ready for audio playback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanterCueOutput {
    pub schema_version: String,
    pub speaker_id: String,
    pub dialogue_line: String,
    pub emotion_tag: String,
    pub omnivoice_tag: String,
    /// BGM ducking attenuation in integer decibels (`-24..=0`).
    pub audio_duck_db: i16,
    /// Signed music intensity delta in basis points (`-5_000..=5_000`).
    pub music_intensity_delta: i16,
    /// Optional rain/thunder reaction cue for dynamic weather audio choreography.
    pub weather_thunder_reaction: Option<String>,
    /// Final resolved voice identifier (`clone:<speaker>` or `FALLBACK_VOICE_ID`).
    pub voice_id: String,
    /// Always [`COMMERCIAL_NARRATOR_FALLBACK_UUID`].
    pub fallback_voice_id: String,
    /// Effective licensing profile bound to `voice_id`.
    pub licensing_profile: DistributionProfile,
    pub fallback_applied: bool,
    pub spoiler_redacted: bool,
    pub used_offline_fallback: bool,
    pub latency_ms: u64,
    pub rejection_reason: Option<String>,
}

impl BanterCueOutput {
    /// Returns `true` when `voice_id` references a non-commercial cloned character voice.
    #[must_use]
    pub const fn non_commercial_only(&self) -> bool {
        matches!(self.licensing_profile, DistributionProfile::NonCommercial)
    }

    /// Converts this banter output into a [`DirectedAudioCue`] compatible with the core router.
    #[must_use]
    pub fn to_directed_audio_cue(
        &self,
        event_kind: VoiceEventKind,
        priority: CuePriority,
        base_music_intensity_bps: u16,
    ) -> DirectedAudioCue {
        let stem_intensity_bps =
            apply_music_intensity_delta(base_music_intensity_bps, self.music_intensity_delta);
        let qwen_tts_style = PersonaId::from_speaker_id(&self.speaker_id)
            .map_or("wry_narrator_commercial", |p| p.voice_card().qwen_tts_style)
            .to_owned();
        let trigger_reason = if self.speaker_id == AHA_NARRATOR_SPEAKER_ID {
            NarrationTriggerReason::StandardNarrator
        } else {
            NarrationTriggerReason::PersonaOverlay
        };
        DirectedAudioCue {
            cue_id: format!("banter_{}_{}", self.speaker_id, event_kind.as_str()),
            event_kind,
            speaker_id: self.speaker_id.clone(),
            line: self.dialogue_line.clone(),
            omnivoice_tag: self.omnivoice_tag.clone(),
            qwen_tts_style,
            stem_intensity_bps,
            priority,
            voice_id: self.voice_id.clone(),
            fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
            non_commercial_only: self.non_commercial_only(),
            fallback_applied: self.fallback_applied,
            trigger_reason,
        }
    }
}

/// Errors emitted by a caller-supplied [`LocalLlmBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LocalLlmError {
    #[error("local LLM backend is disabled")]
    Disabled,
    #[error("local LLM latency {elapsed_ms}ms exceeded budget {budget_ms}ms")]
    Timeout { elapsed_ms: u64, budget_ms: u64 },
    #[error("local LLM invalid endpoint: {reason}")]
    InvalidEndpoint { reason: String },
    #[error("local LLM transport failure: {reason}")]
    Transport { reason: String },
    #[error("local LLM malformed payload: {reason}")]
    MalformedPayload { reason: String },
}

/// Synchronous, dependency-free backend trait implemented by offline fallbacks or host bridges.
pub trait LocalLlmBackend {
    /// Short backend identifier for telemetry and audit logs.
    fn backend_name(&self) -> &'static str;

    /// Executes an OpenAI-compatible/llama.cpp chat completion request.
    fn complete_chat(
        &self,
        request: &LocalLlmChatRequest,
        ctx: &BanterRequestContext,
    ) -> Result<LocalLlmChatResponse, LocalLlmError>;
}

/// Deterministic, zero-network offline fallback backend covering all 8 personas and 4 triggers.
#[derive(Debug, Clone, Copy, Default)]
pub struct OfflinePersonaFallbackBackend;

impl LocalLlmBackend for OfflinePersonaFallbackBackend {
    fn backend_name(&self) -> &'static str {
        "offline_persona_fallback"
    }

    fn complete_chat(
        &self,
        request: &LocalLlmChatRequest,
        ctx: &BanterRequestContext,
    ) -> Result<LocalLlmChatResponse, LocalLlmError> {
        let card = ctx.persona.voice_card();
        let (line, omnivoice_tag, duck_offset, intensity_offset, weather_reaction) =
            deterministic_persona_banter(ctx.persona, &ctx.trigger, ctx.seed);
        let payload = BanterWirePayload {
            speaker_id: Some(card.speaker_id.to_owned()),
            dialogue_line: line,
            emotion_tag: card.default_emotion.to_owned(),
            omnivoice_tag: Some(omnivoice_tag.to_owned()),
            audio_duck_db: clamp_audio_duck_db(card.base_duck_db.saturating_add(duck_offset)),
            music_intensity_delta: clamp_music_intensity_delta(
                card.base_music_intensity_delta_bps
                    .saturating_add(intensity_offset),
            ),
            weather_thunder_reaction: weather_reaction.map(str::to_owned),
        };
        let content =
            serde_json::to_string(&payload).map_err(|e| LocalLlmError::MalformedPayload {
                reason: e.to_string(),
            })?;
        Ok(LocalLlmChatResponse {
            id: format!("offline-{}-{}", card.speaker_id, ctx.seed),
            object: "chat.completion".to_owned(),
            model: request.model.clone(),
            choices: vec![ChatChoice {
                index: 0,
                message: ChatMessage {
                    role: ChatRole::Assistant,
                    content,
                },
                finish_reason: Some("stop".to_owned()),
            }],
            usage: Some(ChatUsage {
                prompt_tokens: 0,
                completion_tokens: 0,
                total_tokens: 0,
            }),
            latency_ms: 0,
        })
    }
}

/// Strategy used by the fail-closed Spoiler Firewall when a leak is detected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpoilerFilterMode {
    /// Reject the entire model output and fall back to a clean offline cue.
    #[default]
    RejectAndFallback,
    /// Replace offending spoiler tokens in place with `[REDACTED]`.
    RedactInPlace,
}

/// Chapter-indexed Spoiler Firewall rule blocking out-of-chapter lore terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpoilerGateRule {
    pub rule_id: &'static str,
    pub min_chapter: u16,
    pub token_lower: &'static str,
}

/// Built-in chapter-indexed Spoiler Firewall rules.
pub const SPOILER_GATE_RULES: [SpoilerGateRule; 5] = [
    SpoilerGateRule {
        rule_id: "frame_true_name_v4",
        min_chapter: FRAME_TRUE_NAME_MIN_CHAPTER,
        token_lower: RESTRICTED_FRAME_NAME,
    },
    SpoilerGateRule {
        rule_id: "luofu_ravager_reveal",
        min_chapter: 120,
        token_lower: "phantylia",
    },
    SpoilerGateRule {
        rule_id: "penacony_order_reveal",
        min_chapter: 220,
        token_lower: "ena_the_order",
    },
    SpoilerGateRule {
        rule_id: "amphoreus_cycle_reveal",
        min_chapter: 320,
        token_lower: "irontomb",
    },
    SpoilerGateRule {
        rule_id: "amphoreus_scepter_reveal",
        min_chapter: 340,
        token_lower: "scepter_delta",
    },
];

/// Result of running the chapter-indexed Spoiler Firewall over a text span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoilerScanResult {
    pub clean_text: String,
    pub triggered_rules: Vec<&'static str>,
}

impl SpoilerScanResult {
    /// Returns `true` when at least one spoiler rule triggered.
    #[must_use]
    pub fn has_leak(&self) -> bool {
        !self.triggered_rules.is_empty()
    }
}

/// Checks whether `text` violates any chapter-indexed Spoiler Firewall rule at `current_chapter`.
///
/// Delegates Unicode confusable/homoglyph/zero-width normalization to `ef_core::spoiler_norm`.
#[must_use]
pub fn detect_chapter_spoilers(text: &str, current_chapter: u16) -> Vec<&'static str> {
    let mut hits = Vec::new();
    let lower = text.to_ascii_lowercase();
    let normalized = normalize_spoiler_scan_key(text);
    for rule in SPOILER_GATE_RULES {
        if current_chapter >= rule.min_chapter {
            continue;
        }
        let frame_hit = rule.rule_id == "frame_true_name_v4"
            && contains_gated_spoiler(text, SPOILER_BOOK_5A_INDEX - 1);
        let rule_compact = normalize_spoiler_scan_key(rule.token_lower);
        if frame_hit || lower.contains(rule.token_lower) || normalized.contains(&rule_compact) {
            hits.push(rule.rule_id);
        }
    }
    hits
}

/// Redacts all active chapter-indexed spoiler tokens in `text` with `[REDACTED]`.
#[must_use]
pub fn redact_chapter_spoilers(text: &str, current_chapter: u16) -> SpoilerScanResult {
    let triggered_rules = detect_chapter_spoilers(text, current_chapter);
    if triggered_rules.is_empty() {
        return SpoilerScanResult {
            clean_text: text.to_owned(),
            triggered_rules,
        };
    }
    let mut redacted = text.to_owned();
    for rule in SPOILER_GATE_RULES {
        if current_chapter >= rule.min_chapter {
            continue;
        }
        redacted = replace_ascii_case_insensitive(&redacted, rule.token_lower, "[REDACTED]");
    }
    // If an obfuscated form slipped past direct replacement, fail closed to full redaction.
    if !detect_chapter_spoilers(&redacted, current_chapter).is_empty() {
        redacted = "[REDACTED]".to_owned();
    }
    SpoilerScanResult {
        clean_text: redacted,
        triggered_rules,
    }
}

/// Clamps BGM ducking attenuation strictly into `MIN_AUDIO_DUCK_DB..=MAX_AUDIO_DUCK_DB`.
#[must_use]
pub const fn clamp_audio_duck_db(db: i16) -> i16 {
    if db < MIN_AUDIO_DUCK_DB {
        MIN_AUDIO_DUCK_DB
    } else if db > MAX_AUDIO_DUCK_DB {
        MAX_AUDIO_DUCK_DB
    } else {
        db
    }
}

/// Clamps music intensity delta strictly into `MIN_MUSIC_INTENSITY_DELTA_BPS..=MAX_MUSIC_INTENSITY_DELTA_BPS`.
#[must_use]
pub const fn clamp_music_intensity_delta(delta_bps: i16) -> i16 {
    if delta_bps < MIN_MUSIC_INTENSITY_DELTA_BPS {
        MIN_MUSIC_INTENSITY_DELTA_BPS
    } else if delta_bps > MAX_MUSIC_INTENSITY_DELTA_BPS {
        MAX_MUSIC_INTENSITY_DELTA_BPS
    } else {
        delta_bps
    }
}

/// Applies a clamped signed music intensity delta to a base bps level without overflow.
#[must_use]
pub const fn apply_music_intensity_delta(base_bps: u16, delta_bps: i16) -> u16 {
    let clamped_base = if base_bps > BPS_SCALE {
        BPS_SCALE
    } else {
        base_bps
    };
    let clamped_delta = clamp_music_intensity_delta(delta_bps);
    let sum = (clamped_base as i32) + (clamped_delta as i32);
    if sum < 0 {
        0
    } else if sum > BPS_SCALE as i32 {
        BPS_SCALE
    } else {
        sum as u16
    }
}

/// Strict latency budget predicate: `budget_ms == 0` or `elapsed_ms > budget_ms` fails closed.
#[must_use]
pub const fn is_within_latency_budget(elapsed_ms: u64, budget_ms: u64) -> bool {
    budget_ms > 0 && elapsed_ms <= budget_ms
}

/// Checks whether a URL string points exclusively to a localhost loopback address.
#[must_use]
pub fn is_loopback_endpoint_url(url: &str) -> bool {
    // Reject control characters and non-ASCII bytes before trimming whitespace so
    // leading/trailing CR/LF, NUL, or C1 controls (e.g. U+0085) cannot slip past.
    if !is_printable_ascii(url) {
        return false;
    }
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"));
    let Some(authority_and_path) = rest else {
        return false;
    };
    let authority = authority_and_path
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.is_empty()
        || authority.contains(['@', '\\'])
        || authority.bytes().any(|b| b.is_ascii_whitespace())
    {
        return false;
    }
    let (host, port_opt, is_bracketed_ipv6) = if let Some(ipv6_rest) = authority.strip_prefix('[') {
        let Some((addr, after_bracket)) = ipv6_rest.split_once(']') else {
            return false;
        };
        if after_bracket.is_empty() {
            (addr, None, true)
        } else if let Some(port) = after_bracket.strip_prefix(':') {
            (addr, Some(port), true)
        } else {
            return false;
        }
    } else if let Some((h, port)) = authority.split_once(':') {
        (h, Some(port), false)
    } else {
        (authority, None, false)
    };
    if let Some(port_str) = port_opt
        && (port_str.is_empty()
            || !port_str.bytes().all(|b| b.is_ascii_digit())
            || port_str.parse::<u16>().is_err())
    {
        return false;
    }
    if is_bracketed_ipv6 {
        host == "::1"
    } else {
        host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")
    }
}

/// Resolves speaker ID, voice ID, non-commercial flag, and fallback flag for a licensing profile.
#[must_use]
pub const fn resolve_voice_binding(
    persona: PersonaId,
    profile: DistributionProfile,
) -> (&'static str, bool, bool) {
    let card = persona.voice_card();
    match profile {
        DistributionProfile::NonCommercial => (card.speaker_id, !card.commercial_safe, false),
        DistributionProfile::Commercial if card.commercial_safe => (card.speaker_id, false, false),
        DistributionProfile::Commercial => (AHA_NARRATOR_SPEAKER_ID, false, true),
    }
}

/// Generates a validated, spoiler-filtered, licensing-gated [`BanterCueOutput`].
///
/// Any loopback validation failure, backend error, latency budget overrun, invalid JSON,
/// non-ASCII output, oversize line, or spoiler leak fails closed to the deterministic
/// offline fallback (or in-place redaction when `SpoilerFilterMode::RedactInPlace` is chosen).
#[must_use]
pub fn generate_banter_cue(
    backend: &dyn LocalLlmBackend,
    ctx: &BanterRequestContext,
    spoiler_mode: SpoilerFilterMode,
) -> BanterCueOutput {
    if let Some(ref endpoint) = ctx.endpoint_url
        && (!is_printable_ascii(endpoint) || !is_loopback_endpoint_url(endpoint))
    {
        return build_offline_fallback(
            ctx,
            0,
            false,
            "invalid_endpoint: only loopback HTTP/HTTPS placeholders are allowed".to_owned(),
        );
    }

    let request = LocalLlmChatRequest::build_banter_request(ctx);
    if let Err(err) = request.validate() {
        return build_offline_fallback(ctx, 0, false, format!("invalid_request: {err}"));
    }

    let response = match backend.complete_chat(&request, ctx) {
        Ok(resp) => resp,
        Err(err) => {
            return build_offline_fallback(ctx, 0, false, format!("backend_error: {err}"));
        }
    };

    if !is_within_latency_budget(response.latency_ms, ctx.max_latency_ms) {
        return build_offline_fallback(
            ctx,
            response.latency_ms,
            false,
            format!(
                "latency_exceeded: {}ms > {}ms",
                response.latency_ms, ctx.max_latency_ms
            ),
        );
    }

    let Some(content) = response.first_content() else {
        return build_offline_fallback(
            ctx,
            response.latency_ms,
            false,
            "empty_response: missing assistant choice".to_owned(),
        );
    };

    if content.len() > crate::director::MAX_DIRECTOR_JSON_BYTES {
        return build_offline_fallback(
            ctx,
            response.latency_ms,
            false,
            format!(
                "payload_too_large: {} > {}",
                content.len(),
                crate::director::MAX_DIRECTOR_JSON_BYTES
            ),
        );
    }

    let payload: BanterWirePayload = match serde_json::from_str(content) {
        Ok(parsed) => parsed,
        Err(err) => {
            return build_offline_fallback(
                ctx,
                response.latency_ms,
                false,
                format!("json_parse_error: {err}"),
            );
        }
    };

    validate_and_finalize_payload(ctx, payload, response.latency_ms, spoiler_mode)
}

fn validate_and_finalize_payload(
    ctx: &BanterRequestContext,
    payload: BanterWirePayload,
    latency_ms: u64,
    spoiler_mode: SpoilerFilterMode,
) -> BanterCueOutput {
    let raw_dialogue = payload.dialogue_line.trim();
    let raw_emotion = payload.emotion_tag.trim();
    let raw_speaker = payload
        .speaker_id
        .as_deref()
        .unwrap_or_else(|| ctx.persona.speaker_id())
        .trim();
    let raw_weather = payload
        .weather_thunder_reaction
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if raw_dialogue.is_empty()
        || raw_dialogue.len() > MAX_BANTER_DIALOGUE_LEN
        || !is_printable_ascii(raw_dialogue)
    {
        return build_offline_fallback(
            ctx,
            latency_ms,
            false,
            "invalid_dialogue_line: must be non-empty printable ASCII within byte cap".to_owned(),
        );
    }
    if raw_emotion.is_empty() || !is_printable_ascii(raw_emotion) {
        return build_offline_fallback(
            ctx,
            latency_ms,
            false,
            "invalid_emotion_tag: must be non-empty printable ASCII".to_owned(),
        );
    }
    if raw_speaker.is_empty() || !is_printable_ascii(raw_speaker) {
        return build_offline_fallback(
            ctx,
            latency_ms,
            false,
            "invalid_speaker_id: must be non-empty printable ASCII".to_owned(),
        );
    }
    if let Some(weather) = raw_weather
        && !is_printable_ascii(weather)
    {
        return build_offline_fallback(
            ctx,
            latency_ms,
            false,
            "invalid_weather_reaction: must be printable ASCII".to_owned(),
        );
    }

    let chosen_persona = PersonaId::from_speaker_id(raw_speaker).unwrap_or(ctx.persona);
    let default_tag = chosen_persona
        .voice_card()
        .signature_tags
        .first()
        .copied()
        .unwrap_or("[heh]");
    let omnivoice_tag = match payload.omnivoice_tag.as_deref().map(str::trim) {
        Some(tag) if is_printable_ascii(tag) && is_valid_omnivoice_tag(tag) => tag.to_owned(),
        Some(_) => {
            return build_offline_fallback(
                ctx,
                latency_ms,
                false,
                "invalid_omnivoice_tag: failed tag validator".to_owned(),
            );
        }
        None => default_tag.to_owned(),
    };

    let dialogue_scan = redact_chapter_spoilers(raw_dialogue, ctx.current_chapter);
    let emotion_scan = redact_chapter_spoilers(raw_emotion, ctx.current_chapter);
    let speaker_scan = redact_chapter_spoilers(raw_speaker, ctx.current_chapter);
    let tag_scan = redact_chapter_spoilers(&omnivoice_tag, ctx.current_chapter);
    let weather_scan = raw_weather.map(|w| redact_chapter_spoilers(w, ctx.current_chapter));

    let any_spoiler = dialogue_scan.has_leak()
        || emotion_scan.has_leak()
        || speaker_scan.has_leak()
        || tag_scan.has_leak()
        || weather_scan
            .as_ref()
            .is_some_and(SpoilerScanResult::has_leak);

    if any_spoiler && spoiler_mode == SpoilerFilterMode::RejectAndFallback {
        let mut rules: Vec<&'static str> = Vec::new();
        rules.extend_from_slice(&dialogue_scan.triggered_rules);
        rules.extend_from_slice(&emotion_scan.triggered_rules);
        rules.extend_from_slice(&speaker_scan.triggered_rules);
        rules.extend_from_slice(&tag_scan.triggered_rules);
        if let Some(ref ws) = weather_scan {
            rules.extend_from_slice(&ws.triggered_rules);
        }
        return build_offline_fallback(
            ctx,
            latency_ms,
            true,
            format!("spoiler_firewall: blocked {}", rules.join(",")),
        );
    }

    let final_dialogue_base = if any_spoiler {
        dialogue_scan.clean_text
    } else {
        raw_dialogue.to_owned()
    };
    let final_emotion = if any_spoiler {
        emotion_scan.clean_text
    } else {
        raw_emotion.to_owned()
    };
    let final_weather = if any_spoiler {
        weather_scan.map(|s| s.clean_text)
    } else {
        raw_weather.map(str::to_owned)
    };

    let (resolved_speaker, non_commercial_only, commercial_rerouted) =
        resolve_voice_binding(chosen_persona, ctx.distribution_profile);
    let voice_id = if non_commercial_only {
        format!("clone:{resolved_speaker}")
    } else {
        COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned()
    };
    let dialogue_line = if commercial_rerouted {
        truncate_ascii(
            &format!(
                "As {} says: {final_dialogue_base}",
                chosen_persona.voice_card().display_name
            ),
            MAX_BANTER_DIALOGUE_LEN,
        )
    } else {
        final_dialogue_base
    };
    let final_tag = if commercial_rerouted {
        "[heh]".to_owned()
    } else if any_spoiler && tag_scan.has_leak() {
        default_tag.to_owned()
    } else {
        omnivoice_tag
    };

    BanterCueOutput {
        schema_version: BANTER_SCHEMA_VERSION.to_owned(),
        speaker_id: resolved_speaker.to_owned(),
        dialogue_line,
        emotion_tag: final_emotion,
        omnivoice_tag: final_tag,
        audio_duck_db: clamp_audio_duck_db(payload.audio_duck_db),
        music_intensity_delta: clamp_music_intensity_delta(payload.music_intensity_delta),
        weather_thunder_reaction: final_weather,
        voice_id,
        fallback_voice_id: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
        licensing_profile: if non_commercial_only {
            DistributionProfile::NonCommercial
        } else {
            DistributionProfile::Commercial
        },
        fallback_applied: commercial_rerouted || any_spoiler,
        spoiler_redacted: any_spoiler,
        used_offline_fallback: false,
        latency_ms,
        rejection_reason: None,
    }
}

fn build_offline_fallback(
    ctx: &BanterRequestContext,
    latency_ms: u64,
    spoiler_redacted: bool,
    reason: String,
) -> BanterCueOutput {
    let card = ctx.persona.voice_card();
    let (raw_line, raw_tag, duck_offset, intensity_offset, weather_reaction) =
        deterministic_persona_banter(ctx.persona, &ctx.trigger, ctx.seed);
    let (resolved_speaker, non_commercial_only, commercial_rerouted) =
        resolve_voice_binding(ctx.persona, ctx.distribution_profile);
    let voice_id = if non_commercial_only {
        format!("clone:{resolved_speaker}")
    } else {
        COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned()
    };
    let dialogue_line = if commercial_rerouted {
        truncate_ascii(
            &format!("As {} says: {raw_line}", card.display_name),
            MAX_BANTER_DIALOGUE_LEN,
        )
    } else {
        raw_line
    };
    BanterCueOutput {
        schema_version: BANTER_SCHEMA_VERSION.to_owned(),
        speaker_id: resolved_speaker.to_owned(),
        dialogue_line,
        emotion_tag: card.default_emotion.to_owned(),
        omnivoice_tag: if commercial_rerouted {
            "[heh]".to_owned()
        } else {
            raw_tag.to_owned()
        },
        audio_duck_db: clamp_audio_duck_db(card.base_duck_db.saturating_add(duck_offset)),
        music_intensity_delta: clamp_music_intensity_delta(
            card.base_music_intensity_delta_bps
                .saturating_add(intensity_offset),
        ),
        weather_thunder_reaction: weather_reaction.map(str::to_owned),
        voice_id,
        fallback_voice_id: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
        licensing_profile: if non_commercial_only {
            DistributionProfile::NonCommercial
        } else {
            DistributionProfile::Commercial
        },
        fallback_applied: true,
        spoiler_redacted,
        used_offline_fallback: true,
        latency_ms,
        rejection_reason: Some(reason),
    }
}

fn deterministic_persona_banter(
    persona: PersonaId,
    trigger: &BanterTriggerEvent,
    seed: u64,
) -> (String, &'static str, i16, i16, Option<&'static str>) {
    match trigger {
        BanterTriggerEvent::CommanderCombat { lethal, .. } => {
            let (line, tag) = match persona {
                PersonaId::Stelle => pick_pair(
                    seed,
                    &[
                        ("No blockers? Cool. Bringing the bat.", "[deadpan]"),
                        ("Combat math looks rude today.", "[heh]"),
                    ],
                ),
                PersonaId::Kafka => pick_pair(
                    seed,
                    &[
                        (
                            "Listen carefully: that block will not save you.",
                            "[whisper]",
                        ),
                        ("Every swing follows the script.", "[heh]"),
                    ],
                ),
                PersonaId::Firefly => pick_pair(
                    seed,
                    &[
                        ("I will break through right here!", "[shout]"),
                        ("Hold the line - we finish this turn.", "[breath]"),
                    ],
                ),
                PersonaId::March7th => pick_pair(
                    seed,
                    &[
                        ("Watch this! Frame that commander swing!", "[gasp]"),
                        ("Ooh, straight at the face!", "[laugh]"),
                    ],
                ),
                PersonaId::DanHeng => pick_pair(
                    seed,
                    &[
                        (
                            "The opening is verified. Strike cleanly.",
                            "[tone:measured]",
                        ),
                        ("Recorded: lethal vector confirmed.", "[sigh]"),
                    ],
                ),
                PersonaId::Herta => pick_pair(
                    seed,
                    &[
                        ("Finally, someone actually attacked.", "[heh]"),
                        ("Do resolve damage faster. I am busy.", "[sigh]"),
                    ],
                ),
                PersonaId::Aventurine => pick_pair(
                    seed,
                    &[
                        ("All in on the combat step. Dare to block?", "[heh]"),
                        ("Nice defense. Shame about the math.", "[tone:smooth]"),
                    ],
                ),
                PersonaId::AhaFrameNarrator => pick_pair(
                    seed,
                    &[
                        (
                            "Down comes the commander, right on cue for chaos!",
                            "[laugh]",
                        ),
                        ("Hold your breath - someone forgot a blocker!", "[heh]"),
                    ],
                ),
            };
            let (duck, intensity) = if *lethal { (-4, 1_800) } else { (-1, 600) };
            (line.to_owned(), tag, duck, intensity, None)
        }
        BanterTriggerEvent::CommanderTax { tax_paid, .. } => {
            let (line, tag) = match persona {
                PersonaId::Stelle => ("Paying extra to stand back up. Relatable.", "[deadpan]"),
                PersonaId::Kafka => ("Obsession has a price. Pay it smiling.", "[whisper]"),
                PersonaId::Firefly => ("No matter the cost, I am coming back.", "[breath]"),
                PersonaId::March7th => ("Whoa, that tax is getting scary expensive!", "[gasp]"),
                PersonaId::DanHeng => ("Repeated recasts erode tempo quickly.", "[sigh]"),
                PersonaId::Herta => ("Paying a surcharge for the same trick? Cute.", "[heh]"),
                PersonaId::Aventurine => ("Think of commander tax as table entry fees.", "[heh]"),
                PersonaId::AhaFrameNarrator => {
                    ("Commander tax again! That is a luxury mortgage.", "[laugh]")
                }
            };
            let extra = if *tax_paid >= 6 { 900 } else { 300 };
            (line.to_owned(), tag, -2, extra, None)
        }
        BanterTriggerEvent::AnteWager { settled, .. } => {
            let line = match (persona, settled) {
                (PersonaId::Stelle, false) => "Sure, I will sign the sketchy wager.",
                (PersonaId::Stelle, true) => "Neat. The pot actually paid out.",
                (PersonaId::Kafka, false) => "A promise on felt lasts only until twilight.",
                (PersonaId::Kafka, true) => "The ledger closes exactly as arranged.",
                (PersonaId::Firefly, false) => "If we stake our trust, we honor it.",
                (PersonaId::Firefly, true) => "Settled fairly. Let us move forward.",
                (PersonaId::March7th, false) => "Wait, are we really betting that?!",
                (PersonaId::March7th, true) => "Yes! Score one for the bold call!",
                (PersonaId::DanHeng, false) => "Record the wager terms before shuffling.",
                (PersonaId::DanHeng, true) => "Escrow resolved. Ledger balanced.",
                (PersonaId::Herta, false) => "Entertaining gamble. Marginally suboptimal.",
                (PersonaId::Herta, true) => "Predictable payout. Next experiment.",
                (PersonaId::Aventurine, false) => "Double the ante and keep your nerve steady.",
                (PersonaId::Aventurine, true) => "House edge never lies when I deal.",
                (PersonaId::AhaFrameNarrator, false) => {
                    "Oh, delicious! Real stakes hit the escrow!"
                }
                (PersonaId::AhaFrameNarrator, true) => "The gavel drops and someone grins wide!",
            };
            let tag = persona.voice_card().signature_tags[0];
            (line.to_owned(), tag, -3, 1_000, None)
        }
        BanterTriggerEvent::WeatherThunder {
            condition,
            thunder_strike,
            ..
        } => {
            let (line, tag) = match (persona, thunder_strike) {
                (PersonaId::Stelle, true) => ("Cool lighting. Good timing.", "[deadpan]"),
                (PersonaId::Stelle, false) => ("Rain on the table. Free ambiance.", "[deadpan]"),
                (PersonaId::Kafka, true) => ("Listen. Even the sky keeps the beat.", "[whisper]"),
                (PersonaId::Kafka, false) => ("Rain softens careless footsteps.", "[whisper]"),
                (PersonaId::Firefly, true) => ("Thunder ahead - stay close!", "[gasp]"),
                (PersonaId::Firefly, false) => ("The rain feels oddly peaceful.", "[breath]"),
                (PersonaId::March7th, true) => ("Ack! That thunder nearly jumped me!", "[gasp]"),
                (PersonaId::March7th, false) => {
                    ("Raindrops look dreamy on the sleeves!", "[laugh]")
                }
                (PersonaId::DanHeng, true) => {
                    ("Low pressure front. Stay focused.", "[tone:measured]")
                }
                (PersonaId::DanHeng, false) => ("Steady rain. Acoustics remain clear.", "[sigh]"),
                (PersonaId::Herta, true) => ("Loud. Tell the storm to lower volume.", "[sigh]"),
                (PersonaId::Herta, false) => ("Atmospheric noise within tolerance.", "[heh]"),
                (PersonaId::Aventurine, true) => {
                    ("Even the thunder applauds a bold play.", "[heh]")
                }
                (PersonaId::Aventurine, false) => {
                    ("Rain keeps everyone bluffing tighter.", "[heh]")
                }
                (PersonaId::AhaFrameNarrator, true) => {
                    ("Boom! Free dramatic punctuation from above!", "[laugh]")
                }
                (PersonaId::AhaFrameNarrator, false) => {
                    ("Pitter-patter on the canopy. Lovely omen.", "[heh]")
                }
            };
            let weather_reaction = match (thunder_strike, condition) {
                (true, _) => Some("duck_for_thunder_roll"),
                (false, WeatherCondition::HeavyRain | WeatherCondition::Thunderstorm) => {
                    Some("speak_above_rain")
                }
                (false, WeatherCondition::Drizzle) => Some("soft_rain_backdrop"),
                _ => Some("clear_ambient"),
            };
            let (duck, intensity) = if *thunder_strike {
                (-5, 1_400)
            } else {
                (-1, 200)
            };
            (line.to_owned(), tag, duck, intensity, weather_reaction)
        }
    }
}

fn pick_pair<'a>(seed: u64, pairs: &[(&'a str, &'a str)]) -> (&'a str, &'a str) {
    if pairs.is_empty() {
        return ("", "[heh]");
    }
    let idx = usize::try_from(seed % (pairs.len() as u64)).unwrap_or(0);
    pairs[idx]
}

fn sanitize_prompt_token(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b' '))
        .take(40)
        .map(char::from)
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

fn truncate_ascii(text: &str, max_len: usize) -> String {
    if text.len() <= max_len {
        return text.to_owned();
    }
    let trimmed = &text[..max_len];
    trimmed.trim_end().to_owned()
}

fn replace_ascii_case_insensitive(input: &str, needle_lower: &str, replacement: &str) -> String {
    if needle_lower.is_empty() {
        return input.to_owned();
    }
    let input_lower = input.to_ascii_lowercase();
    let needle_bytes = needle_lower.as_bytes();
    let hay_bytes = input_lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < hay_bytes.len() {
        if i + needle_bytes.len() <= hay_bytes.len()
            && &hay_bytes[i..i + needle_bytes.len()] == needle_bytes
        {
            out.push_str(replacement);
            i += needle_bytes.len();
        } else if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn verify_audio_duck_and_intensity_clamps_bounded() {
        let raw_duck: i16 = kani::any();
        let raw_delta: i16 = kani::any();
        let duck = clamp_audio_duck_db(raw_duck);
        let delta = clamp_music_intensity_delta(raw_delta);
        assert!(duck >= MIN_AUDIO_DUCK_DB && duck <= MAX_AUDIO_DUCK_DB);
        assert!(delta >= MIN_MUSIC_INTENSITY_DELTA_BPS && delta <= MAX_MUSIC_INTENSITY_DELTA_BPS);
    }

    #[kani::proof]
    fn verify_latency_budget_fail_closed() {
        let elapsed: u64 = kani::any();
        let budget: u64 = kani::any();
        let ok = is_within_latency_budget(elapsed, budget);
        if budget == 0 || elapsed > budget {
            assert!(!ok);
        } else {
            assert!(ok);
        }
    }

    #[kani::proof]
    fn verify_commercial_gate_always_uses_narrator_fallback() {
        let idx: u8 = kani::any();
        let persona = PersonaId::from_index(idx);
        let (speaker, non_commercial_only, _rerouted) =
            resolve_voice_binding(persona, DistributionProfile::Commercial);
        assert_eq!(speaker, AHA_NARRATOR_SPEAKER_ID);
        assert!(!non_commercial_only);
        assert_eq!(persona.voice_card().fallback_voice_id, FALLBACK_VOICE_ID);
    }

    #[kani::proof]
    fn verify_intensity_apply_bounded_to_bps_scale() {
        let base: u16 = kani::any();
        let delta: i16 = kani::any();
        let out = apply_music_intensity_delta(base, delta);
        assert!(out <= BPS_SCALE);
    }
}
