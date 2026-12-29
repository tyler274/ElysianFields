//! Tactical 4-player Commander AI opponents with five HSR character personalities.
//!
//! Strictly consumes redacted [`PlayerTableView`] (`RedactedTableSnapshot`) views from
//! `ef-commander-live-session` with zero hidden-information cheating, integer basis-point
//! threat scoring, smart London Mulligan evaluation, main-phase curve sequencing, lethal
//! combat recognition, non-suicidal blocking, and full 4-bot match simulation.

#![forbid(unsafe_code)]

pub mod bot;
pub mod cr509_wiring;
pub mod lookahead_heuristics;
pub mod personality;
pub mod privacy_odds_and_persona_policy;
pub mod probability_policy;
pub mod simulator;
pub mod swarm;
pub mod tactical_lookahead;
pub mod threat;
pub mod threat_eval_and_draw_odds_bounds;

use serde::{Deserialize, Serialize};

pub use bot::{BotDecision, SmartCommanderBot, can_afford_cost};
pub use cr509_wiring::{
    SmartBotCr509CombatPlan, build_redacted_cr509_snapshot, card_view_to_extended_combat_profile,
    evaluate_smart_bot_cr509_attack_and_block, evaluate_smart_bot_cr509_multi_attack,
    evaluate_smart_bot_cr509_ordered_line,
};
pub use lookahead_heuristics::{
    HeuristicPodSimulationReport, RedactedBattleInput, RedactedBlitzInput, SmartBotHeuristicInput,
    SmartBotHeuristicPlan, evaluate_smart_bot_heuristics, run_four_bot_heuristic_simulation,
};
pub use personality::{BarkSituation, BotPersonality, PersonalityProfile};
pub use privacy_odds_and_persona_policy::{
    BOT_PRIVACY_KANI_HARNESS_COUNT, DealAcceptanceVerdict, DealProposal, DealRiskScope, MAX_BPS,
    MAX_PERSONA_PROMPT_CHARS, PersonaPromptEnvelope, PrivacyEstimatorInput, PrivacyThreatEstimate,
    SPOILER_REDACTED_TOKEN, SPOILER_UNLOCK_BOOK_INDEX, build_persona_prompt_envelope,
    estimate_public_only_threat_bps, evaluate_deal_proposal, hypergeom_at_least_one_bps,
    scrub_persona_spoilers,
};
pub use probability_policy::{
    CandidateLine, InteractionThreatEstimate, MulliganOddsReport, PlayToOutsEvaluation,
    SeatInteractionThreat, build_deck_odds_snapshot_from_view, choose_mulligan_with_odds,
    choose_mulligan_with_odds_from_view, classify_public_card,
    estimate_opponent_interaction_threat, evaluate_play_to_outs_line,
};
pub use simulator::{
    BarkLogEntry, BotSeatSpec, DEFAULT_MAX_MATCH_STEPS, FourBotMatchReport,
    SMART_BOT_SHOWCASE_SEED, SeatMatchStats, default_four_personality_pod,
    run_four_personality_match, run_four_personality_match_bounded,
};
pub use swarm::{
    AutoPassDecision, BounceDestination, CommanderBounceContext, CommanderBounceDecision,
    HandDisruptionRisk, LegendCandidateProfile, LegendKeepDecision, LegendOriginKind,
    SeatSwarmTotals, SwarmAutoPassInput, SwarmBoardState, SwarmError, SwarmWorkMetrics,
    TokenMergeKey, TokenSwarmBucket, choose_commander_bounce_replacement, choose_legend_rule_keep,
    evaluate_smart_autopass_under_swarm, evaluate_swarm_table_threats,
};
pub use tactical_lookahead::{
    SmartTacticalLookaheadPlan, card_view_to_combat_profile, evaluate_smart_tactical_lookahead,
};
pub use threat::{
    PlayerTableView, SeatThreatScore, TableThreatReport, ThreatContext, ThreatFactorBreakdown,
    URGENT_COMMANDER_DAMAGE_THRESHOLD, estimate_open_mana, evaluate_table_threats,
    is_untapped_mana_source,
};
pub use threat_eval_and_draw_odds_bounds::{
    COMMANDER_LETHAL_DAMAGE, COMMANDER_POD_SIZE, DrawOddsQuery, DrawOddsReport,
    MAX_BOARD_POWER_FACTOR_BPS, MAX_CARD_ADV_FACTOR_BPS, MAX_COMBO_FACTOR_BPS,
    MAX_COMMANDER_DMG_FACTOR_BPS, MAX_HYPERGEOM_DRAWS_EXACT_WINDOW, MAX_HYPERGEOM_MIN_HITS,
    MONARCH_THREAT_BONUS_BPS, OpponentThreatInput, PodSeatThreatEvaluation, PodThreatRanking,
    THREAT_ODDS_KANI_HARNESS_COUNT, TRUCE_THREAT_DISCOUNT_BPS, ThreatComponentBreakdown,
    ThreatOddsError, bounded_hypergeom_at_least_k_clamped_bps,
    combine_threat_with_out_draw_odds_bps, evaluate_draw_odds_checked,
    evaluate_four_player_pod_threats, evaluate_opponent_threat_pure, score_board_power_bps,
    score_card_advantage_bps, score_combo_pieces_bps, score_commander_damage_bps,
};

/// Concise serializable showcase summary suitable for CLI or MCP output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartBotsShowcase {
    /// All five HSR character AI personalities available.
    pub personalities: Vec<String>,
    /// Full 4-personality match report driven strictly through redacted snapshots.
    pub match_report: FourBotMatchReport,
}

/// Runs the canonical 4-personality Commander smart-bot showcase.
#[must_use]
pub fn showcase_commander_smart_bots() -> SmartBotsShowcase {
    let personalities = BotPersonality::ALL
        .iter()
        .map(|p| p.display_name().to_owned())
        .collect();
    let match_report =
        run_four_personality_match(SMART_BOT_SHOWCASE_SEED, default_four_personality_pod());
    SmartBotsShowcase {
        personalities,
        match_report,
    }
}

/// Serializes [`showcase_commander_smart_bots`] to pretty JSON.
#[must_use]
pub fn showcase_commander_smart_bots_json() -> String {
    serde_json::to_string_pretty(&showcase_commander_smart_bots())
        .expect("smart bots showcase must serialize to JSON")
}
