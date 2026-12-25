//! Headless multiplayer Commander politics and hidden-information redaction.
//!
//! Provides rule-backed pure-Rust state machines for:
//! - Goad targeting constraints (CR 701.15)
//! - The Monarch designation (CR 724) and The Initiative / Undercity (CR 725)
//! - Multiplayer APNAP voting for Will of the Council and Council's Dilemma (CR 701.38)
//! - Structured turn-bounded table deals and breach tracking
//! - Authoritative seat-based hidden-information redaction

pub mod deals;
pub mod goad;
pub mod monarch;
pub mod redaction;
pub mod voting;

pub use deals::{DealError, DealId, DealProposal, DealStatus, DealTerms, PoliticsBoard};
pub use goad::{GoadEntry, GoadTracker};
pub use monarch::{InitiativeError, InitiativeState, MonarchState, UndercityRoom};
pub use redaction::{RedactedGameView, RedactedPlayerView, RedactedZoneView, redact_for_seat};
pub use voting::{Ballot, VoteError, VoteOutcome, VoteProposal, VoteSession, VoteStyle};
