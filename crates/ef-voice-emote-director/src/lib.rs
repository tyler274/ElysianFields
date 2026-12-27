//! Deterministic HSR character voice-line and Aeon Aha frame-narrator quip director.
//!
//! Features:
//! - Twelve live tabletop event triggers covering Commander combat, stack chains, politics, and match outcomes.
//! - Anti-spam ducking envelope, per-speaker cooldowns, global minimum gap, and priority preemption.
//! - Dependency-free `SplitMix64` seeded rotation with anti-back-to-back repeat memory.
//! - Fail-closed commercial distribution gate routing non-commercial cloned lines to `aha_narrator`.
//! - Lossless JSON snapshot round-tripping and FNV-1a 64-bit state digesting.
//! - Pure-integer, `wasm32-unknown-unknown`-clean, `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod director;
pub mod dynamic_narrator;
pub mod error;
pub mod local_llm_persona;
pub mod narrator_events;
pub mod showcase;
pub mod types;

pub use catalog::{CANONICAL_SPEAKERS, canonical_voice_cues};
pub use director::{VoiceEmoteDirector, validate_config, validate_cue_catalog};
pub use dynamic_narrator::{
    COMMANDER_TAX_SPIKE_THRESHOLD, DirectedAudioCue, DynamicNarrationContext,
    MIRACLE_TOPDECK_OUTS_BPS, NarrationTriggerReason, PersonaDirectiveMirror,
    TOKEN_EXPLOSION_THRESHOLD, contains_spoiler_leak, is_printable_ascii, route_dynamic_narration,
};
pub use ef_stage3d_core::DistributionProfile;
pub use error::VoiceDirectorError;
pub use local_llm_persona::{
    BANTER_SCHEMA_VERSION, BanterCueOutput, BanterRequestContext, BanterTriggerEvent,
    COMMERCIAL_NARRATOR_FALLBACK_UUID, ChatChoice, ChatMessage, ChatResponseFormat, ChatRole,
    ChatUsage, DEFAULT_BANTER_MAX_TOKENS, DEFAULT_LOCAL_LLM_ENDPOINT, DEFAULT_LOCAL_LLM_MODEL,
    DEFAULT_MAX_LATENCY_MS, FRAME_TRUE_NAME_MIN_CHAPTER, LocalLlmBackend, LocalLlmChatRequest,
    LocalLlmChatResponse, LocalLlmError, MAX_AUDIO_DUCK_DB, MAX_BANTER_DIALOGUE_LEN,
    MAX_MUSIC_INTENSITY_DELTA_BPS, MIN_AUDIO_DUCK_DB, MIN_MUSIC_INTENSITY_DELTA_BPS,
    OfflinePersonaFallbackBackend, PersonaId, SPOILER_GATE_RULES, SpoilerFilterMode,
    SpoilerGateRule, SpoilerScanResult, VoiceCardPersona, WeatherCondition,
    apply_music_intensity_delta, canonical_voice_card_personas, clamp_audio_duck_db,
    clamp_music_intensity_delta, detect_chapter_spoilers, generate_banter_cue,
    is_loopback_endpoint_url, is_within_latency_budget, redact_chapter_spoilers,
    resolve_voice_binding,
};
pub use narrator_events::{
    AnteEnforcementMode, AnteSettledEvent, AnteSettlementOutcome, AnteWagerLockedEvent,
    DecklistVisibilityMode, DecklistVisibilityRevealEvent, ESSEX_MAX_WINDOWING_PENALTY_BPS,
    ESSEX_MIN_COS_BPS, ESSEX_MIN_FIRE_BPS, ESSEX_MIN_ISO_BPS, GemAscendancyGrade,
    GemCutCompletedEvent, GemIntaglioTier, LOCAL_LLM_CUE_SCHEMA_VERSION, LocalLlmCuePrompt,
    LocalLlmCueResolution, LocalLlmCueResponse, MAX_LOCAL_LLM_LINE_LEN, RaccoonBetrayalDropEvent,
    TableEventCueInput, build_local_llm_cue_prompt, derive_intaglio_tier, is_spoiler_safe_line,
    resolve_local_llm_cue_or_fallback, route_table_event_cue, try_parse_local_llm_response,
};
pub use showcase::{
    VoiceEmoteShowcaseReport, showcase_voice_emote_director, showcase_voice_emote_director_json,
};
pub use types::{
    AHA_NARRATOR_PERSONA, AHA_NARRATOR_SPEAKER_ID, ActiveCueState, BPS_SCALE, CuePriority,
    DirectorCounters, DirectorSnapshot, DispatchDecision, DuckEnvelopeState, FALLBACK_VOICE_ID,
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, SplitMix64, SuppressionReason, VoiceCueDescriptor,
    VoiceDirectorConfig, VoiceEventKind, fnv1a_bool, fnv1a_extend, fnv1a_str, fnv1a_u64,
    is_valid_omnivoice_tag, validate_omnivoice_tags,
};
