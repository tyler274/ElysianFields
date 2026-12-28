#![forbid(unsafe_code)]
//! Extended multiplayer format harnesses, 20 executable Judge Scenarios, and
//! deterministic 120-game simulated MTG corpus with FNV-1a corpus hashing.

pub mod commander_corpus_invariants;
pub mod corpus;
pub mod formats;
pub mod judge_scenarios;

use ef_mtg_rules::TurnOrderError;
use thiserror::Error;

pub use commander_corpus_invariants::{
    COLOR_BIT_BLACK, COLOR_BIT_BLUE, COLOR_BIT_GREEN, COLOR_BIT_MASK_ALL, COLOR_BIT_RED,
    COLOR_BIT_WHITE, CORPUS_INVARIANTS_KANI_HARNESS_COUNT, CommanderDeckAuditReport,
    CommanderDeckEntry, CommanderDeckViolation, DeckCardCopyRule, FOUR_SEAT_COUNT,
    FOUR_SEAT_PERMUTATION_COUNT, FourSeatPermutationAudit, MAX_COMMANDERS_PER_DECK,
    Rule0BanlistAudit, Rule0BanlistOverride, Rule0OverrideKind, Rule0ParityResult,
    SeatPermutationError, all_four_seat_permutations, audit_commander_deck_legality,
    build_rule0_banlist_audit, canonical_four_seat_mapping, card_fits_color_identity,
    check_pod_rule0_hash_parity, commander_color_identity_mask, four_seat_permutation_digest,
    is_valid_four_seat_permutation, verify_all_four_seat_permutations,
};

pub use corpus::{
    CorpusGameSummary, CorpusRunConfig, CorpusSuiteReport, DEFAULT_CORPUS_SEED,
    DEFAULT_GAMES_PER_FORMAT, DEFAULT_MAX_TURNS_PER_GAME, MAX_CORPUS_FORMATS_PER_RUN,
    MAX_CORPUS_GAMES_PER_FORMAT, MAX_CORPUS_TOTAL_GAMES, MAX_CORPUS_TURNS_PER_GAME, fnv1a_64,
    run_corpus_suite,
};
pub use formats::{
    ARCHENEMY_MIN_SCHEME_DECK, ARCHENEMY_STARTING_LIFE, COMMANDER_STARTING_LIFE,
    COMMANDER_TOTAL_DECK_SIZE, EmperorRole, EmperorTeam, FormatConfig, FormatDeckInput,
    FormatHarness, FormatViolation, MultiplayerFormat, OATHBREAKER_DECK_SIZE,
    OATHBREAKER_LIBRARY_SIZE, OATHBREAKER_STARTING_LIFE, OathbreakerDeckSpec,
    PLANECHASE_MIN_PLANAR_DECK, PlanarDeck, PlanarDieFace, RangeOfInfluence, STANDARD_DECK_SIZE,
    STANDARD_POISON_THRESHOLD, SchemeDeck, SeatEntry, SeatLayout, SharedTeamLife,
    TWO_HEADED_GIANT_POISON_THRESHOLD, TWO_HEADED_GIANT_STARTING_LIFE, TeamId,
};
pub use judge_scenarios::{
    JudgeScenario, ScenarioResult, all_judge_scenarios, run_all_judge_scenarios,
};

/// Top-level typed error returned by `ef-mtg-corpus` operations.
#[derive(Debug, Error)]
pub enum CorpusError {
    /// One or more multiplayer format invariants failed validation.
    #[error("format validation failed with {} violation(s)", .0.len())]
    FormatViolations(Vec<FormatViolation>),
    /// Single format rule violation.
    #[error(transparent)]
    FormatViolation(#[from] FormatViolation),
    /// Underlying core rules turn-order initialization error.
    #[error("rules turn-order error: {0}")]
    TurnOrder(#[from] TurnOrderError),
    /// JSON serialization or deserialization failure.
    #[error("corpus JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
