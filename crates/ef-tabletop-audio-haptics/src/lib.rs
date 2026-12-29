//! Deterministic pure-integer tabletop card-foley, WUBRG mana-chime, HOYO-MiX OST crossfade,
//! priority-throttled voice-cap governor, BGM ducking, and combat haptics director.
//!
//! All math uses integer basis points (`0..=10_000`) and millihertz pitch units with no floating
//! point, no wall-clock calls, and no platform I/O, guaranteeing identical output across desktop
//! and `wasm32-unknown-unknown` targets.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod director;
pub mod error;
pub mod governor;
pub mod haptic_pulse_and_sfx_polyphony_bounds;
pub mod haptics;
pub mod showcase;
pub mod types;
pub mod weather_lapidary_spatial_cues;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ManaChimeCue, TabletopAccessibilityCommand, TabletopAudioCommand,
    TabletopAudioHapticsBevyPlugin, TabletopAudioHapticsResource, TabletopAudioHapticsSystemSet,
    TabletopAudioTickCommand, TabletopCueEmission, bps_to_linear,
};

pub use director::{MAX_DIRECTOR_JSON_BYTES, TabletopAudioHapticsDirector, validate_config};
pub use error::AudioHapticsError;
pub use governor::VoiceCapGovernor;
pub use haptic_pulse_and_sfx_polyphony_bounds::{
    BoundedSfxPolyphonyPool, BoundedSfxSlot, HAPTIC_POLYPHONY_KANI_HARNESS_COUNT,
    HapticDispatchDecision, HapticThrottleState, MAX_HAPTIC_COOLDOWN_MS, MAX_HAPTIC_DURATION_MS,
    MAX_SFX_POLYPHONY_CAP, MIN_HAPTIC_COOLDOWN_MS, SfxAllocationDecision, allocate_sfx_voice_pure,
    clamp_haptic_cooldown_ms_pure, clamp_haptic_pulse_pure, sfx_pool_digest,
    try_emit_haptic_pulse_pure, voice_priority_rank,
};
pub use haptics::{REDUCED_HAPTICS_CEILING_BPS, compute_haptic_pulse};
pub use showcase::{showcase_tabletop_audio_haptics, showcase_tabletop_audio_haptics_json};
pub use types::{
    AccessibilityConfig, AudioBus, AudioHapticsShowcase, BPS_SCALE,
    DEFAULT_MAX_SIMULTANEOUS_VOICES, DirectorConfig, DirectorSnapshot, DuckEnvelopeState,
    DuckReason, EventDispatchReport, EventKind, FNV1A_OFFSET_BASIS, FNV1A_PRIME, HapticPulse,
    HsrPath, ManaColor, ManaPitchProfile, ManaTimbre, OstCrossfadeState, TabletopAudioEvent,
    ThrottleReason, VoiceOutcome, VoicePriority, VoiceState, fnv1a_extend, transpose_millihz,
};
pub use weather_lapidary_spatial_cues::{
    AutoPassTickThrottle, FastForwardCueDecision, LapidaryCueTier, LapidaryRevealCue,
    MAX_THUNDER_DISTANCE_M, SPEED_OF_SOUND_M_PER_S, SpatialAudioProfile, SpatialProfileSpec,
    ThunderAudioHapticCue, WeatherLapidaryCueBundle, build_lapidary_reveal_cue, build_thunder_cue,
    clamp_haptic_bps, compute_thunder_delay_ms, pan_for_profile,
};
