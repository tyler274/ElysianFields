//! Deterministic Commander synergy graph analyzer, combo detector, and Bracket 1-5 diagnostics.
//!
//! Provides a `wasm32`-clean, `#![forbid(unsafe_code)]`, pure-integer engine for:
//! - Building weighted card synergy graphs from shared tags and complementary roles
//! - Detecting assembled 2-card and 3-card combos plus near-miss (missing-1-piece) hints
//! - Computing Bracket 1-5 rule flags (Game Changers, fast mana, mass land denial,
//!   extra turns, 2-card combos, tutors) with human-readable rationale
//! - Flagging dead cards (`0` synergy edges and no staple role) and checking role ratios
//!   in integer basis points (`0..=10_000`)
//! - Lossless JSON round-trips and FNV-1a 64-bit digests

#![forbid(unsafe_code)]

pub mod analyzer;
pub mod bounds_and_cycle_audit;
pub mod digest;
pub mod error;
pub mod showcase;
pub mod types;

pub use analyzer::{analyze_commander_synergy, verify_report_digest};
pub use bounds_and_cycle_audit::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_EDGES, MAX_SYNERGY_NODES,
    MAX_SYNERGY_TRAVERSAL_STEPS, SynergyAuditError, SynergyTraversalSummary,
    add_combo_score_bps_pure, check_graph_limits_pure, check_traversal_budget_pure,
    clamp_synergy_bps, compute_combo_score_saturated_bps, is_valid_synergy_weight_bps,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::SynergyError;
pub use showcase::{showcase_commander_synergy_graph, showcase_commander_synergy_graph_json};
pub use types::{
    BPS_SCALE, BracketAssessment, BracketFlag, BracketFlagKind, BracketTrait, CardRole,
    CardSynergyProfile, ComboKind, ComboLine, DeadCardNote, DeckRoleCounts, DetectedCombo,
    MAX_BRACKET, MIN_BRACKET, ManaColor, NearMissCombo, RoleRatioCheck, RoleRatioStatus,
    SynergyDiagnosticReport, SynergyEdge,
};
