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
pub mod error;
pub mod showcase;
pub mod types;

pub use catalog::{CANONICAL_SPEAKERS, canonical_voice_cues};
pub use director::{VoiceEmoteDirector, validate_config, validate_cue_catalog};
pub use ef_stage3d_core::DistributionProfile;
pub use error::VoiceDirectorError;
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
