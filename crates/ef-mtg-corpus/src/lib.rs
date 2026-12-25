//! Extended multiplayer format harnesses, 20 executable Judge Scenarios, and
//! deterministic 120-game simulated MTG corpus with FNV-1a corpus hashing.

pub mod corpus;
pub mod formats;
pub mod judge_scenarios;

use ef_mtg_rules::TurnOrderError;
use thiserror::Error;

pub use corpus::{
    CorpusGameSummary, CorpusRunConfig, CorpusSuiteReport, DEFAULT_CORPUS_SEED,
    DEFAULT_GAMES_PER_FORMAT, DEFAULT_MAX_TURNS_PER_GAME, fnv1a_64, run_corpus_suite,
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
