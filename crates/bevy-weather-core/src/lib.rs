#![forbid(unsafe_code)]
//! Clean-room, upstreamable Bevy `0.20.1` weather and wetness dynamics crate.
//!
//! Provides:
//! - Eight [`WeatherPreset`] states with smooth exponential crossfading in [`WeatherDirector`].
//! - Headless-safe synchronization for native Bevy `0.20.1` `DirectionalLight`,
//!   `DistanceFog`, `VolumetricFog`, `VolumetricLight`, and `FogVolume` components.
//! - Deterministic midpoint-displacement branching 3D lightning geometry with
//!   photosensitivity-safe [`LightningMotionMode::ReducedMotion`] flash caps and
//!   speed-of-sound (`343.0 m/s`) delayed [`ThunderEvent`] messages.
//! - Per-entity [`CharacterWetnessState`] continuity ODE with overhead shelter
//!   occlusion, face exposure masking, anatomical runoff flow
//!   (`shoulders`/`upper_chest` -> `clavicle_pool` -> `cleavage_channel_flux` ->
//!   `bodice_wicking_level` / `skirt_hem_wetness`), and differential skin vs fabric drying.
//! - Five zero-escape bounded `#[kani::proof]` harnesses under [`kani_proofs`].

pub mod atmosphere;
pub mod kani_proofs;
pub mod lightning;
#[cfg(feature = "bevy-plugin")]
pub mod plugin;
pub mod state;
pub mod thunder_delay_and_wetness_bounds;
pub mod wetness_ode;

pub use atmosphere::{
    AtmosphereSnapshot, AtmosphereSyncConfig, AtmosphereSyncMask, compute_fog_color,
    compute_sun_illuminance, compute_volumetric_ambient_intensity,
};
#[cfg(feature = "bevy-plugin")]
pub use atmosphere::{
    WeatherFogCamera, WeatherFogVolumeTag, WeatherSunLight, build_distance_fog, build_fog_volume,
    build_volumetric_fog, sync_atmosphere_system, sync_directional_light_component,
    sync_distance_fog_component, sync_fog_volume_component, sync_volumetric_fog_component,
};
pub use kani_proofs::WEATHER_CORE_KANI_HARNESS_COUNT;
pub use lightning::{
    BoltConfig, CINEMATIC_BURST_MIN_COOLDOWN_S, LightningBoltGeometry, LightningFlashSample,
    LightningMotionMode, LightningPhase, LightningSegment, LightningSystemState, MAX_BOLT_FORKS,
    MAX_BOLT_SEGMENTS, NORMAL_SAFE_MIN_COOLDOWN_S, REDUCED_MOTION_MAX_FLASH_DELTA,
    REDUCED_MOTION_MAX_FLASH_LEVEL, REDUCED_MOTION_MIN_COOLDOWN_S, SPEED_OF_SOUND_MPS,
    ThunderEvent, evaluate_flash_envelope, thunder_delay_seconds,
};
#[cfg(feature = "bevy-plugin")]
pub use plugin::{
    WeatherCorePlugin, tick_character_wetness_system, tick_lightning_system,
    tick_weather_director_system,
};
pub use state::{WeatherDirector, WeatherParameters, WeatherPreset};
pub use thunder_delay_and_wetness_bounds::{
    DEFAULT_SPEED_OF_SOUND_M_S, MAX_SPEED_OF_SOUND_M_S, MAX_TEMP_C, MAX_THUNDER_DISTANCE_M,
    MAX_WETNESS_BPS, MIN_SPEED_OF_SOUND_M_S, MIN_TEMP_C, WeatherBoundsError, WetnessStepConfig,
    WetnessZoneSnapshot, compute_thunder_delay_ms, compute_thunder_delay_ms_clamped,
    conservative_runoff_bps, dry_step_monotone_bps, speed_of_sound_from_temp_c,
    step_wetness_ode_bounded,
};
pub use wetness_ode::{
    CharacterWetnessState, WetnessOdeConfig, WetnessOdeParams, conservative_flux_transfer,
    effective_rain_intake,
};
