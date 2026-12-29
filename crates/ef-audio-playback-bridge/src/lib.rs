//! Offline HOYO-MiX & Voicebox audio playback bridge integrating `ef-audio-director`,
//! `ef-stage3d-theater-player`, and `ef-voice-cast-bridge`.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod error;
pub mod gate;
pub mod intensity;
pub mod kinetic_sfx;
pub mod manifest;
pub mod mixer;
pub mod playback_bus_and_ducking_bounds;
pub mod report;
pub mod spatial_cue_bridge;
pub mod weather_audio;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ActiveAudioEmitter, AudioCueEvent, AudioPlaybackBridgeResource, AudioPlaybackSystemSet,
    EfAudioPlaybackPlugin, SpatialEmitterDescriptor, centi_db_opt_to_linear,
};
#[cfg(feature = "bevy-audio-live")]
pub use bevy_plugin::{EfAudioPlaybackBevyPlugin, LiveAudioPlayerBinding, LiveGlobalVolume};
pub use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile,
    MusicCueEvent, MusicState, WorldAlbum, db_to_linear,
};
pub use error::AudioPlaybackError;
pub use gate::{VoiceGateOutcome, enforce_voice_gate};
pub use intensity::{
    AhaNarratorCueHook, DynamicIntensityDirector, DynamicIntensityTier, DynamicIntensityTransition,
    FRAME_NARRATOR_PERSONA_LABEL, PLANETARY_SOUNDTRACK_COUNT, PlanetarySoundtrackProfile,
    ThreeLayerStemMix, is_aha_narrator_hook_valid, is_spoiler_safe_ascii,
    render_intensity_crossfade_wav, resolve_aha_narrator_cue,
};
pub use kinetic_sfx::{
    KineticSfxCue, KineticSfxPcmTrigger, KineticSfxSynthMode, KineticUiSfxKind, MAX_PITCH_SCALE,
    MIN_GAIN_DB, MIN_PITCH_SCALE, REDUCED_MOTION_FLASH_ATTENUATION_DB,
    REDUCED_MOTION_SFX_ATTENUATION_DB, REDUCED_MOTION_SFX_SPEED_SCALE, RenderedKineticSfx,
    constant_power_pan_gains, pan_from_yaw_delta_deg, sanitize_gain_db, sanitize_intensity,
    sanitize_pan, sanitize_pitch_scale, synthesize_kinetic_sfx_pcm,
};
pub use manifest::{
    BossPhaseStem, BossPhaseTransitionRecord, BossTransitionMode, CastManifestEntry,
    HsrAudioManifestBundle, MasterAudioFormat, PronunciationEntry, SoundscapeCue,
    load_from_hsr_manifest_dir, parse_act_json, parse_boss_transitions_manifest,
    parse_cast_manifest, parse_pronunciation_manifest, parse_soundscapes_manifest,
};
pub use mixer::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, DialogueCueWindow,
    MixMetrics, MixerRenderConfig, RenderedMix, WAV_HEADER_BYTES, WavHeaderInfo,
    encode_wav_pcm_s16le, equal_power_crossfade_gains, fnv1a_bytes, parse_and_verify_wav_header,
    render_boss_phase_mix, soft_knee_limit,
};
pub use playback_bus_and_ducking_bounds::{
    AudioBusKind, DEFAULT_DUCK_FLOOR_BPS, DEFAULT_PLAYBACK_CHANNEL_CAP, MAX_PLAYBACK_CHANNELS,
    PLAYBACK_BUS_BOUNDS_KANI_HARNESS_COUNT, PLAYBACK_GAIN_BPS_SCALE, PlaybackBusPoolState,
    PlaybackChannelBoundsError, acquire_channels_bounded_pure, apply_ducking_and_mute_pure,
    clamp_bus_gain_bps_pure, compute_bus_effective_gain_bps, release_channels_bounded_pure,
};
pub use report::{
    AudioPlaybackReport, InvariantCheck, StemTimelineEntry, build_audio_playback_report,
    run_audio_playback_bridge_showcase, run_audio_playback_bridge_showcase_json,
};
pub use spatial_cue_bridge::{
    DEFAULT_SPATIAL_HEAD_RADIUS_M, MAX_SPATIAL_DISTANCE_M, MAX_SPATIAL_LPF_HZ, MIN_SPATIAL_LPF_HZ,
    SpatialCueRequest, SpatialCueSynthesisResult, SpatialGameplayCue, spatial_distance_lowpass_hz,
    spatial_propagation_delay_s, synthesize_spatial_gameplay_cue,
};
pub use weather_audio::{
    DripSurfaceKind, MAX_THUNDER_DISTANCE_M, MAX_WEATHER_DURATION_MS, MIN_THUNDER_DISTANCE_M,
    MIN_WEATHER_DURATION_MS, REDUCED_MOTION_DROPLET_ATTENUATION_DB,
    REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB, REDUCED_MOTION_THUNDER_RUMBLE_ATTENUATION_DB,
    REDUCED_MOTION_WIND_ATTENUATION_DB, RenderedWeatherAudio, SPEED_OF_SOUND_MPS,
    THUNDER_DELAY_TOLERANCE_S, ThunderAudioEvent, WeatherAudioParams, synthesize_drip_foley_pcm,
    synthesize_rain_bed_pcm, synthesize_thunder_pcm, synthesize_wind_gust_pcm,
};
