//! Holographic 3D summon sequence controller, WGSL shaders, Path/Element palettes,
//! and boss-phase audio crossfade director.

#![forbid(unsafe_code)]

pub mod audio;
pub mod palette;
pub mod particle_budget_and_lod_bounds;
pub mod plugin;
pub mod sequence;
pub mod shaders;
pub mod weather_gem_fx;

pub use audio::{
    AudioCrossfadeCommand, BETRAYAL_STINGER_CUE_ID, BossPhaseAudioDirector,
    DEFAULT_BOSS_CROSSFADE_MS, DEFAULT_MISCHIEF_TRACK_ID, DEFAULT_STINGER_CROSSFADE_MS,
};
pub use palette::{LinearColorRgba, element_palette, path_palette};
pub use particle_budget_and_lod_bounds::{
    BPS_SCALE, BurstAllocationOutcome, LOD_FAR_MAX_MM, LOD_MID_MAX_MM, LOD_NEAR_MAX_MM,
    MAX_LOD_DISTANCE_MM, MAX_PARTICLE_CAP_HIGH, MAX_PARTICLE_CAP_LOW, MAX_PARTICLE_CAP_MEDIUM,
    MAX_PARTICLE_CAP_ULTRA, MAX_SINGLE_BURST_PARTICLES, ParticleBudgetError, ParticleBudgetPool,
    ParticleLodBand, VfxQualityTier, allocate_particles_pure, clamp_burst_request_pure,
    classify_lod_band_pure, retire_particles_pure, summon_phase_particle_weight_bps,
};
#[cfg(feature = "vfx-pbr")]
pub use plugin::VfxPbrMaterialCatalog;
pub use plugin::{
    ActiveSummons, SummonBurstEntity, SummonBurstEvent, SummonBurstSystemSet, SummonVfxPlugin,
    VfxBurstMetrics, advance_summons_by, build_headless_vfx_app,
};
pub use sequence::{CameraRailPose, SummonPhase, SummonSequence};
pub use shaders::{
    HOLOGRAM_AVATAR_WGSL, SUMMON_CIRCLE_WGSL, ShaderAssetCatalog, ShaderValidationError,
    WEAKNESS_BREAK_FLASH_WGSL,
};
pub use weather_gem_fx::{
    MAX_REDUCED_MOTION_FLASH, MAX_REDUCED_MOTION_RAIN_DENSITY, MAX_RIVULET_SCROLL_SPEED,
    MAX_THUNDER_DELAY_MS, WEATHER_GEM_MAX_TIER_RANK, WEATHER_GEM_SCORE_MAX_BPS,
    WeatherGemVfxDescriptor, WeatherGemVfxInput, build_weather_gem_vfx_descriptor,
    lightning_flash_at_delay_ms,
};
