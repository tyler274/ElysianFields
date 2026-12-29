//! Tactical AI opponent director with MCTS/beam lookahead, difficulty profiles,
//! and explainable decision traces.

#![forbid(unsafe_code)]

pub mod error;
pub mod explain;
pub mod lazy_odds_cache_and_banter_budget;
pub mod llm_persona;
pub mod profiles;
pub mod report;
pub mod search;
pub mod tactical_persona_hints;
pub mod weather_reactions_and_privacy;

pub use error::{AiDirectorError, Result};
pub use explain::{
    CandidateTrace, DecisionTrace, ThreatAttribution, build_decision_trace, format_trace_markdown,
};
pub use lazy_odds_cache_and_banter_budget::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitDecision,
    BanterEmitRequest, CachedOddsEntry, LAZY_ODDS_BANTER_KANI_HARNESS_COUNT, LazyOddsCache,
    LazyOddsCacheKey, MAX_BANTER_LINE_BYTES, MAX_HYPERGEOM_POP, MAX_ODDS_BPS,
    MAX_ODDS_CACHE_ENTRIES, can_emit_banter_pure, hypergeom_hit_bps_pure,
};
pub use llm_persona::{
    DEFAULT_LOCAL_MODEL_ID, DEFAULT_LOCALHOST_ENDPOINT, DEFAULT_MAX_TOKENS,
    DEFAULT_TEMPERATURE_BPS, DEFAULT_TIMEOUT_MS, DeterministicPersonaFallback, HsrPersonaId,
    LUCKY_TOPDECK_THRESHOLD_BPS, LlmBackendError, LocalLlmBackend, LocalLlmConfig, MAX_TIMEOUT_MS,
    PERSONA_BPS_SCALE, PersonaDirective, PersonaGameEvent, PersonaTurnPrompt,
    PersonaValidationError, TOKEN_SWARM_THRESHOLD, TacticalBias, build_deterministic_directive,
    check_ascii_and_spoiler, check_persona_deadline_ms, contains_spoiler_leak,
    effective_persona_timeout_ms, is_loopback_endpoint, is_printable_ascii,
    is_valid_persona_omnivoice_cue, parse_and_validate_directive_json, request_persona_directive,
    request_persona_directive_with_deadline,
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
pub use tactical_persona_hints::{
    MAX_TACTICAL_EV_BPS, TacticalOddsSummary, TacticalPersonaHintPackage, TacticalSnapshotInput,
    TacticalStackPosture, build_tactical_persona_hints, compute_tactical_odds_summary,
    sanitize_public_tactical_note, sanitize_tactical_prob,
};
pub use weather_reactions_and_privacy::{
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_MAX_REACTION_LAG_MS, DIRECTOR_MAX_THREAT_BPS,
    DIRECTOR_MAX_THUNDER_DISTANCE_M, DIRECTOR_SPOILER_BOOK_5A_INDEX, DIRECTOR_SPOILER_MARKER,
    DIRECTOR_THUNDER_SPEED_M_PER_S, DirectorDistributionMode, DirectorReactionCue,
    DirectorThreatInput, DirectorWeatherKind, build_director_reaction_cue,
    default_director_weather_line, director_line_has_spoiler, director_thunder_propagation_ms,
    director_thunder_reaction_timestamp_ms, score_public_threat_bps, scrub_director_line_ascii,
};
