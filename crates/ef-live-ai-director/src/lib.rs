//! Tactical AI opponent director with MCTS/beam lookahead, difficulty profiles,
//! and explainable decision traces.

#![forbid(unsafe_code)]

pub mod error;
pub mod explain;
pub mod profiles;
pub mod report;
pub mod search;

pub use error::{AiDirectorError, Result};
pub use explain::{
    CandidateTrace, DecisionTrace, ThreatAttribution, build_decision_trace, format_trace_markdown,
};
pub use profiles::{AiProfile, DifficultyTier, ThreatWeights};
pub use report::{
    LiveAiDirectorReport, SHOWCASE_SEED, TierShowcaseEntry, run_live_ai_director_showcase,
    run_live_ai_director_showcase_json,
};
pub use search::{
    BoardSnapshot, CandidateAction, HeuristicBreakdown, SearchNodeStats, SearchResult,
    choose_action_for_session, evaluate_action_heuristic, fnv1a_64, generate_default_candidates,
    is_lethal_action, search_best_action, ucb1_score,
};
