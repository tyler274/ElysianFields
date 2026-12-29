#![forbid(unsafe_code)]
//! Live HOYO-MiX and Voicebox 7-stem mixer HUD.
//!
//! Provides pure-integer centi-dB gain math (`-6000..=600`), mute/solo matrix
//! evaluation, speech-triggered automatic ducking, combat/boss scene-phase
//! crossfades with instant `0 ms` accessibility skip, built-in presets,
//! fail-closed `Commercial` / `NonCommercial` voice licensing enforcement with
//! canonical narrator fallback, deterministic JSON round-trip persistence, and
//! FNV-1a 64-bit state digests.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod digest;
pub mod error;
pub mod licensing;
pub mod mixer;
pub mod stem_volume_and_mute_mask_bounds;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    CommercialAudioGateResource, EfStemMixerBevyPlugin, ScenePhaseChanged, StemDuckEvent,
    StemMixerResource, StemMixerSystemSet, StemMixerTickEvent, centi_db_to_linear_gain,
};
#[cfg(feature = "bevy-audio-live")]
pub use bevy_plugin::{channel_bevy_volume, channel_playback_settings};
pub use digest::{FNV1A_OFFSET_BASIS, FNV1A_PRIME, fnv1a_64, fnv1a_hex};
pub use error::StemMixerError;
pub use licensing::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DistributionProfile,
    LicensingComplianceReport, StemLicenseDisposition, StemLicenseEntry, VoiceStemBinding,
    VoiceStemOrigin, evaluate_licensing,
};
pub use mixer::{
    MAX_MIXER_JSON_BYTES, MIXER_SCHEMA_TAG, StemMixerHud, StemMixerHudSnapshot,
    showcase_stem_mixer_hud,
};
pub use stem_volume_and_mute_mask_bounds::{
    DEFAULT_STEM_CHANNEL_COUNT, MAX_STEM_CHANNELS, STEM_MIXER_BOUNDS_KANI_HARNESS_COUNT,
    STEM_VOLUME_BPS_SCALE, StemMixerBoundsError, apply_stem_mute_solo_matrix_pure,
    clamp_stem_volume_bps_pure, effective_stem_gain_bps_pure, validate_stem_channel_index_pure,
};
pub use types::{
    ChannelState, CrossfadeState, DEFAULT_CROSSFADE_MS, DEFAULT_DUCK_ATTENUATION_CDB,
    DEFAULT_DUCK_FADE_MS, DuckEngineState, DuckTrigger, EffectiveChannelGain, EffectiveGainMatrix,
    FULL_PERMILLE, GAIN_MAX_CDB, GAIN_MIN_CDB, GAIN_UNITY_CDB, MixerPreset, ScenePhase,
    SilenceReason, StemChannel, StemGain, format_centi_db,
};
