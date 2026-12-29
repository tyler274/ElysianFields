//! MTG Arena-grade combat choreography, deterministic quadratic Bezier arrow
//! overlays, pre-confirm combat outcome prediction, Arena outcome badges, and
//! one-click combat shortcuts (`attack_all_legal`, `auto_block_optimal`,
//! `reorder_multi_blockers`).

#![forbid(unsafe_code)]

pub mod arrows;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod combat_damage_and_trample_bounds;
pub mod controller;
pub mod digest;
pub mod error;
pub mod kinetic_combat_juice;
pub mod predictor;
pub mod showcase;
pub mod types;

pub use arrows::{
    ArrowColor, CombatArrowDescriptor, CombatArrowKind, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS,
    build_combat_arrows, compute_quadratic_control_bps, sample_quadratic_bezier_bps,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    CombatChoreographyBevyPlugin, CombatChoreographyResource, CombatClearEvent,
    CombatCreatureEntity, CombatDeclareAttackEvent, CombatDeclareBlockEvent, CombatLungeKind,
    CombatLungeRig, CombatTriggerLungeEvent,
};
pub use combat_damage_and_trample_bounds::{
    BlockerAssignmentResult, BlockerDamageSpec, COMBAT_DAMAGE_KANI_HARNESS_COUNT,
    CombatDamageAssignmentPlan, CombatDamageError, CombatDamageStrikePhase, DoubleStrikeSplitPlan,
    MAX_ORDERED_BLOCKERS, assign_combat_damage_ordered, assign_damage_pair_pure,
    lethal_damage_threshold_pure, strike_phase_plan_pure, validate_manual_combat_assignment,
};
pub use controller::CombatUxController;
pub use digest::{fnv1a_64, json_digest};
pub use error::CombatUxError;
pub use kinetic_combat_juice::{
    AudioDuckingEnvelope, CameraShakeEnvelope, CombatJuicePlan, CombatJuiceRequest,
    CombatKeywordFlags, CombatMotionMode, CommanderLightningSyncCue, FinisherTier, HitStopPhase,
    HitStopPhaseKind, HitStopSchedule, IntaglioFinisherVfxCue, JUICE_BPS_FULL,
    MAX_CAMERA_SHAKE_BPS, MAX_HIT_STOP_FRAMES_REDUCED_MOTION, MAX_HIT_STOP_FRAMES_STANDARD,
    MAX_JUICE_TARGETS, MAX_SLASH_SAMPLES, MAX_THUNDER_DISTANCE_M, MIN_AUDIO_DUCK_FLOOR_BPS,
    MS_PER_FRAME_60HZ, REDUCED_MOTION_MAX_FLASH_BPS, REDUCED_MOTION_MIN_COOLDOWN_MS,
    SPEED_OF_SOUND_M_PER_S, STANDARD_MIN_COOLDOWN_MS, SlashArcPoint, SlashCurveSpec, SlashStyle,
    build_blocker_slash_curve, build_combat_juice_plan, build_commander_lightning_cue,
    build_intaglio_finisher_cue, compute_hit_stop_schedule, hit_stop_frame_cap,
    primary_slash_style, sample_ducking_gain_bps, sample_shake_envelope_bps,
    thunder_delay_ms_from_distance,
};
pub use predictor::{
    BlockerDamageSplit, CombatPrediction, CombatRole, CreatureOutcome, DefenderOutcome,
    IllegalAssignmentReport, OutcomeBadge, PlaneswalkerOutcome, SeatLifeDelta,
    predict_combat_outcomes,
};
pub use showcase::{
    CombatChoreographyShowcase, showcase_combat_choreography_ux,
    showcase_combat_choreography_ux_json,
};
pub use types::{
    AttackTarget, COMMANDER_LETHAL_DAMAGE, CombatCreature, CreatureId, DefenderState,
    IllegalBlockReason, Keyword, PlaneswalkerId, PlaneswalkerState, SeatId, ViewportPoint,
};
