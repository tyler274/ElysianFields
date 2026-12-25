//! 14-format multiplayer Commander and constructed tournament corpus runner
//! plus deterministic Best-of-3 Swiss pairing and OMW% standings engine.

pub mod corpus_runner;
pub mod formats;
pub mod swiss;

use ef_mtg_rules::TurnOrderError;
use thiserror::Error;

pub use corpus_runner::{
    DEFAULT_BASE_SEED, DEFAULT_GAMES_PER_FORMAT, DEFAULT_MAX_TURNS_PER_GAME, FormatCorpusSummary,
    GameOutcomeKind, SimulatedTournamentGame, TournamentCorpusConfig, TournamentCorpusReport,
    run_tournament_corpus,
};
pub use formats::{FormatSpec, TournamentFormat, all_tournament_formats, format_spec};
pub use swiss::{
    MIN_MWP_FLOOR, PlayerStanding, SwissMatchResult, SwissTournamentConfig, SwissTournamentReport,
    run_swiss_tournament,
};

/// Top-level typed error returned by `ef-mtg-tournament` operations.
#[derive(Debug, Error)]
pub enum TournamentError {
    /// Swiss engine was given a format without 2-player Bo3 or 4-player pod support.
    #[error("format `{0}` is not supported by the Swiss tournament engine")]
    UnsupportedSwissFormat(TournamentFormat),
    /// Player count is too small or not a multiple of the format's table size.
    #[error(
        "format `{format}` requires a player count >= {required_multiple} and divisible by {required_multiple}, got {player_count}"
    )]
    InvalidPlayerCount {
        /// Format being configured.
        format: TournamentFormat,
        /// Supplied player count.
        player_count: usize,
        /// Required table seat count / multiple.
        required_multiple: usize,
    },
    /// Swiss round count must be at least 1.
    #[error("swiss round count must be at least 1, got {0}")]
    InvalidRoundCount(usize),
    /// Underlying core rules engine initialization error.
    #[error("rules turn-order error: {0}")]
    RulesEngine(#[from] TurnOrderError),
    /// JSON serialization or deserialization error.
    #[error("tournament JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
