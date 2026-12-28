//! Smart mana auto-tapper and hover payment preview UX crate.
//!
//! Provides a `wasm32`-clean, `#![forbid(unsafe_code)]`, pure-integer planner for:
//! - Preserving utility lands, mana creatures, pain/life-cost lands, sacrifice sources,
//!   and multi-color fixers needed by remaining spells in hand
//! - Handling colored, generic, explicit colorless (`C`), hybrid, Phyrexian, and `X` costs
//! - Respecting Full Control manual override and user-excluded sources
//! - Emitting deterministic `TapPreview` payloads with warning badges, undo snapshots,
//!   colors left open, FNV-1a 64-bit digests, and lossless JSON round-trips

#![forbid(unsafe_code)]

pub mod autotapper_cost_conservation_bounds;
pub mod commander_autotap_solver;
pub mod complex_cost_preview;
pub mod digest;
pub mod error;
pub mod planner;
pub mod showcase;
pub mod types;

pub use autotapper_cost_conservation_bounds::{
    AutotapBoundsError, COLOR_BIT_B, COLOR_BIT_C, COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U,
    COLOR_BIT_W, COMMANDER_TAX_PER_CAST, CompactManaSource, MAX_COMMANDER_CASTS,
    MAX_SOLVER_SOURCES, MinimalAutotapRequest, MinimalAutotapResult, SourcePriorityKind,
    commander_tax_pure, is_exact_payment_pure, solve_minimal_autotap,
    total_cost_with_commander_tax_pure, try_claim_source_slot_pure,
};
pub use commander_autotap_solver::{
    AssignedTap, CommanderAutotapPlan, CommanderAutotapRequest, CommanderAutotapStatus,
    CommanderManaAtom, CommanderManaCost, HoldUpReservation, MAX_SOLVER_NODES,
    PENALTY_BROKEN_HOLD_UP_BASE, PENALTY_STARVED_COLOR, PENALTY_TWOBRID_GENERIC_OVERPAY,
    PreviewWarningKind, PreviewWarningSeverity, RankedPaymentOption, RankedWarningBadge,
    SourceLockMode, solve_commander_autotap, try_claim_source_bitmask, within_available_mana,
};
pub use complex_cost_preview::{
    ComplexCostBreakdown, ComplexCostModifiers, plan_complex_commander_cost,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::AutoTapError;
pub use planner::{
    AutoTapPlanner, LOW_LIFE_THRESHOLD, PENALTY_ACTIVATED_ABILITY, PENALTY_BASIC, PENALTY_CREATURE,
    PENALTY_DUAL_MULTI, PENALTY_EXTRA_COLOR, PENALTY_HAND_DEMAND_MATCH, PENALTY_HAND_UNIQUE_FIX,
    PENALTY_LIFE_PER_POINT, PENALTY_NON_BASIC_SINGLE, PENALTY_SACRIFICE, PENALTY_UTILITY,
    PHYREXIAN_LIFE_COST, PRIORITY_OVERRIDE_SCALE, score_source_penalty,
};
pub use showcase::{
    ManaAutoTapperShowcase, showcase_mana_autotapper, showcase_mana_autotapper_json,
};
pub use types::{
    FullControlMode, HandDemand, ManaColor, ManaCost, ManaPool, ManaSource, ManaSymbol,
    PaymentStatus, PlannedTap, PlanningRequest, SourceFlags, TapPreview, UndoSnapshot,
    WarningBadge,
};
