//! Yu-Gi-Oh-style 3D holographic summon choreography, Ultimate/Boss-Phase-2 transformations,
//! Catmull-Rom camera rails, safe-zone collision envelopes, hitstop/particle budgets, and
//! guaranteed `0 ms` instant tactical skip landing in bit-exact final board state.

#![forbid(unsafe_code)]

pub mod budget;
pub mod camera;
pub mod director;
pub mod error;
pub mod hash;
pub mod report;
pub mod types;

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
pub use types::{
    AEON_EPIPHANY_STINGER_ID, AnimClipHook, BOSS_PHASE_TWO_STINGER_ID, BoardSnapshot,
    CameraFocusHook, CardTransform, CueKeyframe, CueTrack, DEFAULT_VOICE_DUCK_DB, FAST_TURBO_SCALE,
    MusicStateHook, PaceMode, SHADER_AEON_EPIPHANY_VEIL, SHADER_HOLOGRAM_AVATAR,
    SHADER_SUMMON_CIRCLE, SHADER_WEAKNESS_BREAK_FLASH, SfxCueHook, SpeakingStateHook,
    StageSlotHook, SummonPhase, SummonTier,
};
