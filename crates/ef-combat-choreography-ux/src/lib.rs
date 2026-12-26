//! MTG Arena-grade combat choreography, deterministic quadratic Bezier arrow
//! overlays, pre-confirm combat outcome prediction, Arena outcome badges, and
//! one-click combat shortcuts (`attack_all_legal`, `auto_block_optimal`,
//! `reorder_multi_blockers`).

#![forbid(unsafe_code)]

pub mod arrows;
pub mod controller;
pub mod digest;
pub mod error;
pub mod predictor;
pub mod showcase;
pub mod types;

pub use arrows::{
    ArrowColor, CombatArrowDescriptor, CombatArrowKind, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS,
    build_combat_arrows, compute_quadratic_control_bps, sample_quadratic_bezier_bps,
};
pub use controller::CombatUxController;
pub use digest::{fnv1a_64, json_digest};
pub use error::CombatUxError;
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
