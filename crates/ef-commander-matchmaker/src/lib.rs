//! Deterministic Commander pod matchmaker, tournament bracket engine, and
//! integer-math multiplayer Elo season leaderboard.
//!
//! Pure-Rust, offline-only, `wasm32-unknown-unknown`-compatible crate with zero
//! floating-point arithmetic so matchmaking, pairings, tiebreakers, and rating
//! updates stay bit-exact across platforms.

#![forbid(unsafe_code)]

pub mod ante_visibility_and_pod_fairness;
pub mod leaderboard;
pub mod queue;
pub mod rule0_pod_matcher;
pub mod showcase;
pub mod tournament;
pub mod types;

pub use ante_visibility_and_pod_fairness::{
    DEFAULT_MAX_BRACKET_SPREAD, MAX_SEGREGATED_QUEUE_CAPACITY, POD_SEGREGATION_KANI_HARNESS_COUNT,
    PodAnteMode, PodSegregationKey, PodVisibilityPolicy, SegregatedPodAssignment,
    SegregatedPodQueue, SegregatedQueueTicket, SegregationQueueError, age_wait_ticks_pure,
    compute_pod_bracket_spread_pure, keys_match_pure,
};

pub use leaderboard::{
    EloConfig, EloUpdate, LeaderboardRow, MatchOutcomeScore, PlayerRating, SeasonDecayConfig,
    SeasonLeaderboard, SeasonTier, SeasonTransitionSummary, expected_score_bps,
};
pub use queue::{MatchmakerConfig, MatchmakerQueue};
pub use rule0_pod_matcher::{
    COMMANDER_POD_SEATS, PodDecklistPolicy, RULE0_MATCHER_KANI_HARNESS_COUNT, RULE0_MAX_BRACKET,
    RULE0_MIN_BRACKET, Rule0CompatibilityKey, Rule0IncompatibilityReason, Rule0MatchConfig,
    Rule0MatchedPod, Rule0PodCandidate, Rule0RoundSeating, are_4seats_rule0_compatible,
    check_4seat_compatibility, compute_banlist_hash, rule0_round_digest_hex,
    sanitize_rule0_bracket, seat_swiss_4pods, sort_swiss_standings,
};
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
