//! Typed error domain for the stem mixer HUD.

use thiserror::Error;

use crate::types::{GAIN_MAX_CDB, GAIN_MIN_CDB, StemChannel};

/// Errors produced by gain validation, ducking configuration, licensing checks,
/// and JSON persistence.
#[derive(Debug, Error)]
pub enum StemMixerError {
    /// Channel gain falls outside the valid centi-dB window.
    #[error("gain {centi_db} cdb is out of range ({GAIN_MIN_CDB}..={GAIN_MAX_CDB})")]
    GainOutOfRange { centi_db: i32 },

    /// Duck attenuation must be non-positive and within the minimum gain floor.
    #[error("duck attenuation {centi_db} cdb is out of range ({GAIN_MIN_CDB}..=0)")]
    DuckDepthOutOfRange { centi_db: i32 },

    /// A stem binding was registered with an empty identifier.
    #[error("voice stem binding requires a non-empty stem_id")]
    EmptyStemId,

    /// A stem binding was registered with an empty voice profile identifier.
    #[error("voice stem '{stem_id}' requires a non-empty voice_id")]
    EmptyVoiceId { stem_id: String },

    /// A voice stem was attached to a non-speech channel.
    #[error("voice stem '{stem_id}' cannot be assigned to non-speech channel {channel:?}")]
    InvalidVoiceChannel {
        stem_id: String,
        channel: StemChannel,
    },

    /// A non-commercial cloned voice is missing a valid commercial fallback under `Commercial`.
    #[error(
        "commercial licensing gate blocked voice stem '{stem_id}': missing valid narrator fallback"
    )]
    MissingCommercialFallback { stem_id: String },

    /// A commercial build detected an un-substituted non-commercial voice stem.
    #[error("commercial voice leak detected on stem '{stem_id}' (voice_id '{voice_id}')")]
    CommercialLeakDetected { stem_id: String, voice_id: String },

    /// Serialized mixer state failed schema validation after deserialization.
    #[error("invalid mixer state: {reason}")]
    InvalidState { reason: String },

    /// JSON serialization or deserialization failed.
    #[error("mixer json error: {0}")]
    Json(#[from] serde_json::Error),
}
