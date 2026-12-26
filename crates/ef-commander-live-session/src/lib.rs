//! Authoritative 2-4p rules-enforced Commander match session wrapping `ef-mtg-rules`
//! with four validated 100-card decks, London Mulligan, strict hidden-info redaction,
//! and deterministic AI bot seats.

#![forbid(unsafe_code)]

pub mod bot;
pub mod decks;
pub mod protocol;
pub mod session;
pub mod showcase;

pub use decks::{CommanderDeckBlueprint, DeckCardTemplate, DeckId, all_starter_decks, deck_by_id};
pub use protocol::{
    CardView, ClientCommand, CombatView, CommandOutcome, CommandRejectReason, CommanderDamageEntry,
    CustomDeckCardEntry, CustomDeckSubmission, EmoteLogEntry, LegalActionSummary,
    LobbyRulesetConfig, PublicSeatView, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionLogEntry, SessionPhase, StackItemView,
};
pub use session::{
    CommanderLiveSession, MAX_SEATS, MIN_SEATS, MulliganState, OPENING_HAND_SIZE, SessionConfig,
    SessionError, fnv1a_64, validate_custom_deck_against_policy, validate_ruleset_update,
};
pub use showcase::{
    CommanderLiveSessionShowcase, SHOWCASE_SEED, ShowcaseSeatSummary,
    run_commander_live_session_showcase, run_commander_live_session_showcase_json,
};
