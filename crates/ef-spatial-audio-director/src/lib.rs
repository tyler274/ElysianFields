//! 3D HRTF/VBAP spatial audio director bridging HOYO-MiX boss-phase stems, Stage3D positions,
//! inverse-distance attenuation, voice ducking, and fail-closed commercial voice gating.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod emitter_and_thunder_delay_bounds;
pub mod error;
pub mod mixer;
pub mod pan;
pub mod report;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    RegisterSpatialCueCommand, RenderSpatialMixCommand, SetSpatialDistributionProfileCommand,
    SpatialAudioDirectorBevyPlugin, SpatialAudioDirectorResource, SpatialAudioSystemSet,
    SpatialCuePanSnapshot, SpatialEmitterSettings, UpdateListenerPoseCommand,
};
pub use emitter_and_thunder_delay_bounds::{
    ActiveEmitterPoolState, DEFAULT_MAX_ACTIVE_EMITTERS, MAX_ACTIVE_EMITTERS,
    MAX_ATTENUATION_GAIN_BPS, MAX_LIGHTNING_DISTANCE_M, MAX_THUNDER_DELAY_MS, MIN_ACTIVE_EMITTERS,
    MIN_ATTENUATION_GAIN_BPS, SPATIAL_AUDIO_BOUNDS_KANI_HARNESS_COUNT, SPEED_OF_SOUND_INT_MPS,
    SpatialAudioBoundsError, clamp_active_emitters, clamp_attenuation_gain_bps,
    clamp_lightning_distance_m, clamp_max_active_emitters, clamp_u32, clamp_u64,
    scale_gain_by_attenuation_bps, thunder_delay_ms_checked, thunder_delay_ms_clamped,
    validate_attenuation_gain_bps,
};

pub use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile,
    MusicCueEvent, MusicState, WorldAlbum, db_to_linear,
};
pub use ef_audio_playback_bridge::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, HsrAudioManifestBundle,
};
pub use ef_stage3d_core::StageZone;
pub use error::SpatialAudioError;
pub use mixer::{
    DEFAULT_LIMITER_CEILING, DEFAULT_LIMITER_KNEE_THRESHOLD, MAX_MIX_DURATION_MS,
    RenderedSpatialMix, SpatialActorCue, SpatialCueBus, SpatialCueTrace, SpatialMixMetrics,
    SpatialMixerConfig, fnv1a_f32_slice, peak_limit, render_spatial_mix,
};
pub use pan::{
    AttenuationModel, DEFAULT_HEAD_RADIUS_M, DEFAULT_ROLLOFF, ListenerBasis, ListenerPose,
    MAX_DEFAULT_DISTANCE_M, MAX_ITD_SECONDS, MIN_SAFE_DISTANCE_M, SPEED_OF_SOUND_MPS,
    SpatialPanResult, SpatialVec3Ext, SpeakerLayout, Vec3, compute_air_absorption_gain,
    compute_itd_seconds, compute_spatial_pan, compute_spatial_pan_doppler_free,
    compute_spatial_pan_from_basis, compute_spatial_pan_non_diegetic, compute_stereo_gains,
    compute_vbap_51_gains, stage_zone_position, stage_zone_position_with_pan, wrap_angle_pi,
};
pub use report::{
    SpatialAudioDirectorReport, SpatialInvariantCheck, build_spatial_audio_report,
    run_spatial_audio_director_showcase, run_spatial_audio_director_showcase_json,
};
