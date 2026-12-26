//! Deterministic pure-integer tabletop card-foley, WUBRG mana-chime, HOYO-MiX OST crossfade,
//! priority-throttled voice-cap governor, BGM ducking, and combat haptics director.
//!
//! All math uses integer basis points (`0..=10_000`) and millihertz pitch units with no floating
//! point, no wall-clock calls, and no platform I/O, guaranteeing identical output across desktop
//! and `wasm32-unknown-unknown` targets.

#![forbid(unsafe_code)]

pub mod director;
pub mod error;
pub mod governor;
pub mod haptics;
pub mod showcase;
pub mod types;

pub use director::{TabletopAudioHapticsDirector, validate_config};
pub use error::AudioHapticsError;
pub use governor::VoiceCapGovernor;
pub use haptics::{REDUCED_HAPTICS_CEILING_BPS, compute_haptic_pulse};
pub use showcase::{showcase_tabletop_audio_haptics, showcase_tabletop_audio_haptics_json};
pub use types::{
    AccessibilityConfig, AudioBus, AudioHapticsShowcase, BPS_SCALE,
    DEFAULT_MAX_SIMULTANEOUS_VOICES, DirectorConfig, DirectorSnapshot, DuckEnvelopeState,
    DuckReason, EventDispatchReport, EventKind, FNV1A_OFFSET_BASIS, FNV1A_PRIME, HapticPulse,
    HsrPath, ManaColor, ManaPitchProfile, ManaTimbre, OstCrossfadeState, TabletopAudioEvent,
    ThrottleReason, VoiceOutcome, VoicePriority, VoiceState, fnv1a_extend, fnv1a_str, fnv1a_u64,
    transpose_millihz,
};
