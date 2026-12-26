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
pub mod digest;
pub mod error;
pub mod showcase;
pub mod types;

pub use analyzer::{analyze_commander_synergy, verify_report_digest};
pub use digest::{fnv1a_64, json_digest};
pub use error::SynergyError;
pub use showcase::{showcase_commander_synergy_graph, showcase_commander_synergy_graph_json};
pub use types::{
    BPS_SCALE, BracketAssessment, BracketFlag, BracketFlagKind, BracketTrait, CardRole,
    CardSynergyProfile, ComboKind, ComboLine, DeadCardNote, DeckRoleCounts, DetectedCombo,
    MAX_BRACKET, MIN_BRACKET, ManaColor, NearMissCombo, RoleRatioCheck, RoleRatioStatus,
    SynergyDiagnosticReport, SynergyEdge,
};
