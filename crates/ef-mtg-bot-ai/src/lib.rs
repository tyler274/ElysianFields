//! Deterministic multiplayer threat-assessment bot AI and 10 Commander/tournament archetypes.

#![forbid(unsafe_code)]

pub mod ai_priority_step;
pub mod archetypes;
pub mod battle_blitz_lookahead;
pub mod combat_lookahead;
pub mod cr509_combat_eval;
pub mod draw_odds;
pub mod llm_personality;
pub mod mcts_commander;
pub mod minimax_search;
pub mod mulligan_mana_and_combat_eval_bounds;
pub mod policy;
pub mod privacy_scoring_and_bounds;
pub mod probability;
pub mod qwen4_tactical_adapter;
pub mod threat;

use ef_mtg_rules::PlayerId;
use thiserror::Error;

pub use ai_priority_step::{
    AiCandidateAction, AiPlayStepInput, AiPlayStepOutcome, AiPriorityCycleOutcome, AiStepAction,
    MAX_AI_PRIORITY_ROUNDS, RESPONSE_HOLD_SCORE_THRESHOLD, execute_ai_play_priority,
    execute_ai_play_step,
};
pub use archetypes::{
    ArchetypeProfile, DeckArchetype, DeckBlueprint, all_archetypes, archetype_profile,
    build_archetype_deck_blueprint,
};
pub use battle_blitz_lookahead::{
    BATTLE_DEFEAT_WINCON_BONUS_BPS, BattleAttackCandidate, BattleAttackScore, BattleTargetProfile,
    BlitzCastOption, BlitzDecision, BlitzValueAssessment, DrawOddsLookaheadInput,
    DrawOddsLookaheadReport, EndStepActionCandidate, EndStepActionKind, EndStepValueContext,
    EndStepValueEvaluation, LETHAL_DIVERSION_PENALTY_BPS, MAX_DRAW_LOOKAHEAD_TURNS,
    TacticalHeuristicConfig, evaluate_blitz_cast_value, evaluate_draw_odds_lookahead,
    evaluate_end_step_value_candidates, rank_battle_targets, score_battle_attack_line,
};
pub use combat_lookahead::{
    AttackPlan, BlockPlan, CombatCreatureProfile, CombatExchangeOutcome, CombatKeywordSet,
    DrawOutsOdds, LibraryOutsSummary, MAX_LOOKAHEAD_PLY, StackResponseAction, StackResponseContext,
    StackResponseDecision, StackThreatKind, compute_library_outs_odds, evaluate_multi_ply_combat,
    evaluate_stack_response, hypergeom_at_least_one_clamped, resolve_combat_exchange,
    select_best_block_assignment, validate_block_assignment,
};
pub use cr509_combat_eval::{
    Cr509CombatContext, Cr509CombatEvalConfig, Cr509CombatEvaluation,
    MAX_BLOCKER_ORDER_PERMUTATIONS, MAX_CANDIDATE_BLOCKERS, evaluate_cr509_multi_blocker_line,
    evaluate_lethal_assignment_preview, select_best_blocker_order_for_attacker,
    select_best_defensive_cr509_block,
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
pub use mcts_commander::{
    CommanderDeckPrivacy, CommanderMctsConfig, CommanderMctsPlan, CommanderMctsPlanner,
    DrawOddsContext, MctsActionCandidate, OpponentDeckInput, OpponentDeckView, PlannedActionScore,
    SoakBenchmarkReport, SoakMatchResult, ThreatEntry, ThreatTable, build_threat_table,
    compute_uct_score, redact_opponent_deck_view, run_commander_soak,
};
pub use minimax_search::{
    AiDecisionSource, AiStepDecision, AiStepExecutor, AiStepRequest, BoardEvalWeights,
    COMMANDER_LETHAL_DAMAGE, CreatureKeywords, DEFAULT_MAX_ACTION_REPEAT,
    DEFAULT_MINIMAX_MAX_DEPTH, DEFAULT_MINIMAX_MAX_NODES, LETHAL_SCORE, MAX_MINIMAX_DEPTH,
    MAX_MINIMAX_NODES, MinimaxBot, MinimaxDecision, MinimaxSearchConfig, MinimaxSearchStats,
    POISON_LETHAL_COUNT, RollbackCheckResult, TacticalAction, TacticalBoardState,
    TacticalPermanent, TacticalPlayerState, TacticalStackItem, TacticalTarget,
    apply_tactical_action, can_block, effective_mana_cost, evaluate_board, is_looping_action,
    score_target_choice, search_minimax, search_minimax_with_generator, validate_forced_blocks,
    verify_rollback_invariant,
};
pub use mulligan_mana_and_combat_eval_bounds::{
    BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT, BotLineCandidate, BotLineEvalOutcome,
    DEFAULT_BOT_SEARCH_DEPTH, LETHAL_COMMANDER_THRESHOLD, LethalAttackVerdict,
    MAX_BOT_SEARCH_DEPTH, MAX_INTERACTION_RESERVE_MANA, ManaReservePlan, clamp_odds_bps_pure,
    clamp_search_depth_pure, compute_mana_reservation_pure, detect_lethal_attack_pure,
    score_draw_odds_line_pure, select_best_bot_line, step_search_depth_pure,
};
pub use policy::{BotActionChoice, BotTurnDecision, LegalActionFlags, choose_multiplayer_action};
pub use privacy_scoring_and_bounds::{
    BOT_BPS_SCALE, BOT_PRIVACY_KANI_HARNESS_COUNT, BotPrivacyScoreInput,
    DEFAULT_MAX_LOOKAHEAD_NODES, DrawOddsBoundError, LookaheadBudget, PrivacySafeBotScoreReceipt,
    binom_checked_u128, decklists_are_public, evaluate_privacy_safe_score,
    hypergeom_at_least_exact_bps, hypergeom_endpoint_bps_pure, score_bot_action_privacy_safe_pure,
    step_lookahead_budget_pure,
};
pub use probability::{
    BPS_SCALE, CardCategory, CardOddsEntry, CategoryOdds, DEFAULT_COMMANDER_DECK_SIZE,
    DEFAULT_COMMANDER_INTERACTION_PRIOR, DeckOddsSnapshot, DecklistVisibilityMode,
    OpenDecklistCard, OpponentSeenTracker, PublicZoneSource, SeenCardRecord,
    combine_independent_any_bps, format_bps_percent, hypergeom_at_least_k_bps, hypergeom_pmf_bps,
    next_n_draws_odds_bps,
};
pub use qwen4_tactical_adapter::{
    DEFAULT_MIN_CONFIDENCE_BPS, DEFAULT_QWEN4_ENDPOINT, DEFAULT_QWEN4_MODEL_ID,
    DEFAULT_QWEN4_TIMEOUT_MS, MinimaxQwen4Bot, OfflineQwen4Backend, QWEN4_BPS_SCALE,
    QWEN4_SCHEMA_VERSION, Qwen4ActionCandidate, Qwen4AdapterConfig, Qwen4BackendError,
    Qwen4FallbackReason, Qwen4TacticalBackend, Qwen4TacticalChoice, Qwen4TacticalRequest,
    build_qwen4_tactical_request, is_clean_ascii, is_localhost_loopback_url,
    parse_qwen4_response_envelope, parse_qwen4_tactical_choice,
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
