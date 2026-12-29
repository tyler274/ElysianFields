//! Yu-Gi-Oh-style 3D holographic summon choreography, Ultimate/Boss-Phase-2 transformations,
//! Catmull-Rom camera rails, safe-zone collision envelopes, hitstop/particle budgets, and
//! guaranteed `0 ms` instant tactical skip landing in bit-exact final board state.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod budget;
pub mod camera;
pub mod director;
pub mod error;
pub mod hash;
pub mod report;
pub mod summon_choreography_and_camera_bounds;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ActiveHoloSummons, HoloSummonDirectorPlugin, HoloSummonRigEntity, HoloSummonSkipEvent,
    HoloSummonSpawnEvent, HoloSummonSystemSet,
};
pub use budget::{BossPhase2Transition, BudgetAudit, PhaseBudget, TierBudgetSpec, audit_budgets};
pub use camera::{
    CameraKeyframe, CameraRailPose, CameraRailSpline, CameraSafeZone, ClearanceAudit,
    DEFAULT_RAIL_AUDIT_SAMPLES, ExclusionVolume,
};
pub use director::{
    CompiledHoloSummon, HoloSummonPlayer, SkipSettlement, SummonRequest, compile_holo_summon,
    compute_final_board, validate_holo_summon,
};
pub use error::{HoloSummonError, Result};
pub use hash::{FNV_OFFSET_BASIS, FNV_PRIME};
pub use report::{
    HoloSummonDirectorReport, SHOWCASE_SEED, TierShowcaseEntry, run_holo_summon_director_showcase,
    run_holo_summon_director_showcase_json, try_run_holo_summon_director_showcase,
};
pub use summon_choreography_and_camera_bounds::{
    BeatCueSpec, ChoreographyBoundsError, ClampedCameraPoseInt, HOLO_BOUNDS_KANI_HARNESS_COUNT,
    MAX_BEAT_CUES, MAX_CAMERA_DISTANCE_MM, MAX_CAMERA_FOV_MDEG, MAX_CAMERA_PITCH_MDEG,
    MAX_CUTIN_MS, MIN_CAMERA_DISTANCE_MM, MIN_CAMERA_FOV_MDEG, MIN_CAMERA_PITCH_MDEG, MIN_CUTIN_MS,
    clamp_camera_distance_mm_pure, clamp_camera_fov_mdeg_pure, clamp_camera_pitch_mdeg_pure,
    clamp_camera_pose_int_pure, clamp_cutin_duration_ms_pure, default_tier_cutin_ms,
    is_cutin_budget_pair_valid_pure, validate_beat_cue_sequence,
};
pub use types::{
    AEON_EPIPHANY_STINGER_ID, AnimClipHook, BOSS_PHASE_TWO_STINGER_ID, BoardSnapshot,
    CameraFocusHook, CardTransform, CueKeyframe, CueTrack, DEFAULT_VOICE_DUCK_DB, FAST_TURBO_SCALE,
    MusicStateHook, PaceMode, SHADER_AEON_EPIPHANY_VEIL, SHADER_HOLOGRAM_AVATAR,
    SHADER_SUMMON_CIRCLE, SHADER_WEAKNESS_BREAK_FLASH, SfxCueHook, SpeakingStateHook,
    StageSlotHook, SummonPhase, SummonTier,
};
