//! Authoritative 2-4p rules-enforced Commander match session wrapping `ef-mtg-rules`
//! with four validated 100-card decks, London Mulligan, strict hidden-info redaction,
//! and deterministic AI bot seats.

#![forbid(unsafe_code)]

pub mod bot;
pub mod cr602_modal_mana;
pub mod cr706_choices_autopay;
pub mod decks;
pub mod mechanics_and_watchers;
pub mod priority_autopass_privacy_coord;
pub mod protocol;
pub mod session;
pub mod showcase;

pub use cr602_modal_mana::{
    LiveModalCastSummary, enumerate_live_mana_options, enumerate_live_maximal_mana_options,
    evaluate_live_ability_playable, execute_live_modal_choice, validate_modal_choice_with_sources,
};
pub use cr706_choices_autopay::Cr706SessionSnapshot;
pub use decks::{
    CommanderDeckBlueprint, DeckCardTemplate, DeckId, all_starter_decks, deck_by_id,
    partner_commander_for_deck,
};
pub use mechanics_and_watchers::{
    CombatDamageMechanicsOutcome, CommanderMechanicsLedger, RollbackAttemptError,
    TurnStartMechanicsSummary,
};
pub use priority_autopass_privacy_coord::{
    LIVE_POD_SEAT_COUNT, LiveAutoPassMode, LiveDecklistProjection, LiveHoldReason, LivePassReason,
    LivePriorityCoordinator, LivePriorityCycleReport, LivePriorityOutcome,
    LiveSafetyTransitionState, SeatPrioritySnapshot, can_inspect_live_decklist,
    evaluate_live_seat_priority, project_live_decklist_view, settle_live_extraction_transition,
};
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
