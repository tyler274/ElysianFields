//! Deterministic Commander pod matchmaker, tournament bracket engine, and
//! integer-math multiplayer Elo season leaderboard.
//!
//! Pure-Rust, offline-only, `wasm32-unknown-unknown`-compatible crate with zero
//! floating-point arithmetic so matchmaking, pairings, tiebreakers, and rating
//! updates stay bit-exact across platforms.

#![forbid(unsafe_code)]

pub mod leaderboard;
pub mod queue;
pub mod showcase;
pub mod tournament;
pub mod types;

pub use leaderboard::{
    EloConfig, EloUpdate, LeaderboardRow, MatchOutcomeScore, PlayerRating, SeasonDecayConfig,
    SeasonLeaderboard, SeasonTier, SeasonTransitionSummary, expected_score_bps,
};
pub use queue::{MatchmakerConfig, MatchmakerQueue};
pub use showcase::{
    MatchmakerShowcase, MatchmakerSnapshot, showcase_commander_matchmaker,
    showcase_commander_matchmaker_json,
};
pub use tournament::{
    COMMANDER_DRAW_PTS, COMMANDER_LOSS_PTS, COMMANDER_WIN_PTS, CommanderPodResult,
    CommanderPodTable, CommanderStanding, GameResult, MatchOutcome, SWISS_DRAW_PTS, SWISS_LOSS_PTS,
    SWISS_WIN_PTS, SwissPairing, SwissStanding, TournamentBracketEngine, TournamentFormat,
    TournamentPlayer,
};
pub use types::{
    MAX_BRACKET, MIN_BRACKET, MatchFormat, MatchedPod, MatchmakerError, PodBalanceScore,
    QueueEntry, Rule0Assessment, assess_rule0_compatibility, canonicalize_rule0_tag,
    canonicalize_rule0_tags, fnv1a_64, fnv1a_64_hex, rule0_pair_conflicts,
};
