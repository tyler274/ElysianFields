//! Deterministic multiplayer threat-assessment bot AI and 10 Commander/tournament archetypes.

#![forbid(unsafe_code)]

pub mod archetypes;
pub mod draw_odds;
pub mod llm_personality;
pub mod policy;
pub mod probability;
pub mod threat;

use ef_mtg_rules::PlayerId;
use thiserror::Error;

pub use archetypes::{
    ArchetypeProfile, DeckArchetype, DeckBlueprint, all_archetypes, archetype_profile,
    build_archetype_deck_blueprint,
};
pub use draw_odds::{
    CategoryDrawReport, DEFAULT_DRAW_HORIZONS, DEFAULT_OPENING_HAND_SIZE, DrawHorizonOdds,
    DrawOddsCategory, DrawOddsQuery, DrawOddsReport, DrawPlanCandidate, DrawPlanKind,
    LibraryCardEntry, LibraryOddsSnapshot, RemainingOutsReport, ScoredDrawPlan, TurnLandCurveOdds,
    compute_draw_odds_report, compute_land_curve_odds, compute_remaining_land_curve_odds,
    hypergeom_cdf, hypergeom_expected_value, hypergeom_pmf, hypergeom_survival, ln_binom,
    score_draw_plan_with_odds,
};
pub use llm_personality::{
    CharacterPlayWeights, DecisionFallbackReason, HiddenOpponentStateInput, HsrBotCharacter,
    HsrCharacterPersonality, LLM_CONTRACT_VERSION, LegalActionOption, LlmPromptBuildRequest,
    LocalLlmBotDecision, LocalLlmBotPrompt, MatchBanterEvent, OpponentPromptInput,
    OpponentPublicPromptView, ResolvedLlmBotDecision, all_hsr_personalities,
    contains_restricted_spoiler, hsr_character_personality, is_printable_ascii,
    parse_or_fallback_bot_decision, scrub_spoiler_text,
};
pub use policy::{BotActionChoice, BotTurnDecision, LegalActionFlags, choose_multiplayer_action};
pub use probability::{
    BPS_SCALE, CardCategory, CardOddsEntry, CategoryOdds, DEFAULT_COMMANDER_DECK_SIZE,
    DEFAULT_COMMANDER_INTERACTION_PRIOR, DeckOddsSnapshot, DecklistVisibilityMode,
    OpenDecklistCard, OpponentSeenTracker, PublicZoneSource, SeenCardRecord,
    combine_independent_any_bps, format_bps_percent, hypergeom_at_least_k_bps, hypergeom_pmf_bps,
    next_n_draws_odds_bps,
};
pub use threat::{
    SeatBoardSummary, ThreatAssessmentReport, ThreatScore, evaluate_multiplayer_threats,
};

/// Typed errors returned by bot AI validation or serialization helpers.
#[derive(Debug, Error)]
pub enum BotAiError {
    /// Provided seat table did not include any players.
    #[error("seat board summary list must not be empty")]
    EmptySeatList,
    /// Evaluator seat identifier was missing from the supplied board summary.
    #[error("evaluator seat {evaluator} is missing from the board summary")]
    MissingEvaluator {
        /// Missing evaluator seat identifier.
        evaluator: PlayerId,
    },
    /// Selected target seat is invalid for the current evaluation context.
    #[error("target seat {target} is not a valid opponent")]
    InvalidTarget {
        /// Invalid target seat identifier.
        target: PlayerId,
    },
    /// JSON serialization or deserialization failure.
    #[error("bot AI serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
