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
