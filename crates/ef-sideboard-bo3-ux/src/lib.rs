//! Deterministic Best-of-3 sideboarding UX controller.
//!
//! Provides a `wasm32`-clean, `#![forbid(unsafe_code)]` engine for:
//! - Atomic mainboard <-> sideboard transactions (`swap_in`, `swap_out`, `swap_pair`, `set_companion`)
//! - Exact undo history, reset to registered Game-1 decklist, and Game-2/3 revert auditing
//! - Legality validation (>=60 main, <=15 side, 4-copy limit except basics, registered multiset
//!   conservation) and Companion restriction re-checks (Lurrus, Keruga, Jegantha, Yorion, Zirda,
//!   Kaheera, Obosh, Gyruda, Lutri, Umori)
//! - Deterministic 120s countdown timer with automatic submit (and legal-fallback revert) on expiry
//! - Loser Play/Draw chooser enforcement and Game 1/2/3 match score tracking
//! - Lossless JSON round-trip and FNV-1a 64-bit state digests

#![forbid(unsafe_code)]

pub mod companion;
pub mod controller;
pub mod digest;
pub mod error;
pub mod legality;
pub mod showcase;
pub mod types;

pub use companion::{
    CompanionCheckResult, CompanionKind, CompanionViolation, check_companion,
    find_duplicate_mana_symbol, parse_mana_symbols,
};
pub use controller::{
    Bo3SideboardController, SIDEBOARD_TIMER_MS, SIDEBOARD_TIMER_SECS, SeatSideboardState,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::SideboardError;
pub use legality::{
    LegalityConfig, LegalityIssue, LegalityReport, diff_against_registered, validate_deck,
};
pub use showcase::{
    SideboardBo3Showcase, showcase_sideboard_bo3_ux, showcase_sideboard_bo3_ux_json,
};
pub use types::{
    Bo3Phase, CardDelta, CardMeta, CardSupertype, CardType, DeckDiffReport, DeckPool,
    GameOutcomeKind, GameResult, MatchScoreSnapshot, PlayDrawChoice, SeatId, SideboardEvent,
    SideboardOp,
};
