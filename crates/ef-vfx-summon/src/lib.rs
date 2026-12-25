//! Holographic 3D summon sequence controller, WGSL shaders, Path/Element palettes,
//! and boss-phase audio crossfade director.

pub mod audio;
pub mod palette;
pub mod plugin;
pub mod sequence;
pub mod shaders;

pub use audio::{
    AudioCrossfadeCommand, BETRAYAL_STINGER_CUE_ID, BossPhaseAudioDirector,
    DEFAULT_BOSS_CROSSFADE_MS, DEFAULT_MISCHIEF_TRACK_ID, DEFAULT_STINGER_CROSSFADE_MS,
};
pub use palette::{LinearColorRgba, element_palette, path_palette};
pub use plugin::{ActiveSummons, SummonVfxPlugin, advance_summons_by, build_headless_vfx_app};
pub use sequence::{CameraRailPose, SummonPhase, SummonSequence};
pub use shaders::{
    HOLOGRAM_AVATAR_WGSL, SUMMON_CIRCLE_WGSL, ShaderAssetCatalog, ShaderValidationError,
    WEAKNESS_BREAK_FLASH_WGSL,
};
