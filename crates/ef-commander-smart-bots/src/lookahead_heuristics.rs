//! Redacted Smart Bot wiring for hypergeometric draw-odds lookahead, CR 310 Battle
//! defense attack scoring, and CR 702.152 Blitz / end-step value heuristics.
//!
//! Strictly zero-peeking: reads only public [`PlayerTableView`] data, aggregate remaining
//! library counts, and explicit visible Battle/Blitz candidates.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_mtg_bot_ai::{
    BattleAttackCandidate, BattleAttackScore, BattleTargetProfile, BlitzCastOption, BlitzDecision,
    BlitzValueAssessment, DrawOddsLookaheadInput, DrawOddsLookaheadReport, EndStepActionCandidate,
    EndStepActionKind, EndStepValueContext, EndStepValueEvaluation, LibraryOutsSummary,
    TacticalHeuristicConfig, evaluate_blitz_cast_value, evaluate_draw_odds_lookahead,
    evaluate_end_step_value_candidates, rank_battle_targets,
};
use ef_mtg_rules::{CardKind, PlayerId, PlayerStatus, SpellTiming};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;
use crate::simulator::{BotSeatSpec, FourBotMatchReport, run_four_personality_match_bounded};
use crate::threat::{PlayerTableView, ThreatContext, estimate_open_mana, evaluate_table_threats};

/// Redacted public Battle attack option supplied to [`evaluate_smart_bot_heuristics`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedBattleInput {
    /// Target Battle permanent metadata.
    pub profile: BattleTargetProfile,
    /// Proposed combat swing against this Battle.
    pub candidate: BattleAttackCandidate,
}

/// Redacted candidate card in hand with an optional CR 702.152 Blitz casting mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedBlitzInput {
    /// Blitz casting parameters.
    pub option: BlitzCastOption,
}

/// Input envelope driving [`evaluate_smart_bot_heuristics`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartBotHeuristicInput {
    /// Seat being evaluated.
    pub viewer: PlayerId,
    /// HSR personality governing threat weights and aggressiveness.
    pub personality: BotPersonality,
    /// Public table politics context (monarch, archenemy, truce deals).
    pub context: ThreatContext,
    /// Zero-peeking aggregate counts remaining in the viewer's library.
    pub library_outs: LibraryOutsSummary,
    /// Extra draws scheduled beyond the natural 1 card per turn.
    pub bonus_draws: u32,
    /// Planning horizon in turns (clamped to `1..=3`).
    pub draw_horizon_turns: u32,
    /// Visible CR 310 Battle targets and candidate attack assignments.
    pub battles: Vec<RedactedBattleInput>,
    /// Candidate CR 702.152 Blitz spells in the viewer's hand.
    pub blitz_candidates: Vec<RedactedBlitzInput>,
    /// Heuristic weight configuration.
    pub config: TacticalHeuristicConfig,
}

/// Complete redacted heuristic plan for one smart-bot decision point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartBotHeuristicPlan {
    /// Acting bot seat.
    pub viewer: PlayerId,
    /// Hypergeometric draw-odds lookahead report.
    pub draw_lookahead: DrawOddsLookaheadReport,
    /// Ranked Battle attack scores (descending EV, ascending `battle_id`).
    pub battle_rankings: Vec<BattleAttackScore>,
    /// Blitz cast assessments for all supplied hand candidates.
    pub blitz_assessments: Vec<BlitzValueAssessment>,
    /// Ranked end-step value action candidates.
    pub end_step_ranking: Vec<EndStepValueEvaluation>,
    /// Best recommended Battle target ID, if any Battle is positive EV.
    pub recommended_battle_target: Option<u64>,
    /// Card IDs recommended to be cast via Blitz this turn.
    pub recommended_blitz_cards: Vec<u64>,
    /// Deterministic FNV-1a digest of the heuristic plan.
    pub plan_digest: u64,
}

/// Deterministic report from [`run_four_bot_heuristic_simulation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeuristicPodSimulationReport {
    /// Underlying 4-player Commander live-session match report.
    pub match_report: FourBotMatchReport,
    /// Per-seat heuristic plans evaluated on the deterministic final table snapshot.
    pub seat_plans: Vec<SmartBotHeuristicPlan>,
    /// Combined deterministic FNV-1a digest over match replay digest and all seat heuristic plans.
    pub pod_heuristic_digest: u64,
}

/// Evaluates hypergeometric draw-odds lookahead, CR 310 Battle defense attack scoring,
/// and CR 702.152 Blitz / end-step value heuristics strictly from redacted table state.
#[must_use]
pub fn evaluate_smart_bot_heuristics(
    input: &SmartBotHeuristicInput,
    view: &PlayerTableView,
) -> SmartBotHeuristicPlan {
    let threats = evaluate_table_threats(input.viewer, input.personality, view, &input.context);
    let me = view.seats.iter().find(|s| s.player == input.viewer);
    let my_life = me.map_or(0, |s| s.life);
    let open_mana = me.map_or(0, estimate_open_mana);
    let lands_in_play = me.map_or(0, |s| {
        u32::try_from(
            s.battlefield
                .iter()
                .filter(|c| c.kind == CardKind::Land)
                .count(),
        )
        .unwrap_or(u32::MAX)
    });

    let max_opp_life = view
        .seats
        .iter()
        .filter(|s| s.player != input.viewer && s.status == PlayerStatus::Active)
        .map(|s| s.life)
        .max()
        .unwrap_or(my_life);
    let behind_on_board = my_life < max_opp_life.saturating_sub(8)
        || threats.scores.iter().any(|s| s.board_power >= 12);

    let draw_lookahead = evaluate_draw_odds_lookahead(
        &DrawOddsLookaheadInput {
            library_outs: input.library_outs,
            bonus_draws: input.bonus_draws,
            horizon_turns: input.draw_horizon_turns,
            lands_in_play,
            turn_number: view.turn_number,
            behind_on_board,
        },
        &input.config,
    );

    let battle_entries: Vec<(BattleTargetProfile, BattleAttackCandidate, i32)> = input
        .battles
        .iter()
        .map(|entry| {
            let protector_life = view
                .seats
                .iter()
                .find(|s| s.player.0 == entry.profile.protector)
                .map_or(40, |s| s.life);
            (entry.profile, entry.candidate.clone(), protector_life)
        })
        .collect();
    let battle_rankings = rank_battle_targets(&battle_entries, &input.config);
    let recommended_battle_target = battle_rankings
        .iter()
        .find(|s| s.recommended)
        .map(|s| s.battle_id);

    let blitz_assessments: Vec<BlitzValueAssessment> = input
        .blitz_candidates
        .iter()
        .map(|entry| {
            let mut opt = entry.option;
            if opt.remaining_library == 0 {
                opt.remaining_library = input.library_outs.remaining_library;
            }
            evaluate_blitz_cast_value(
                &opt,
                open_mana,
                behind_on_board,
                view.turn_number,
                &input.config,
            )
        })
        .collect();
    let recommended_blitz_cards: Vec<u64> = blitz_assessments
        .iter()
        .filter(|b| b.recommended == BlitzDecision::CastBlitzed)
        .map(|b| b.card_id)
        .collect();

    let key_outs_remaining = input
        .library_outs
        .removal_outs
        .saturating_add(input.library_outs.board_wipe_outs)
        .saturating_add(input.library_outs.counterspell_outs)
        .saturating_add(input.library_outs.threat_outs);
    let highest_threat_bps = threats
        .scores
        .iter()
        .map(|s| s.total_bps.clamp(0, 10_000) as u32)
        .max()
        .unwrap_or(0);

    let mut end_step_candidates = vec![EndStepActionCandidate {
        action_id: 0,
        kind: EndStepActionKind::HoldManaPass,
        mana_cost: 0,
        base_value_bps: 400,
        cards_drawn: 0,
        avoids_exile_loss: false,
    }];
    for card in &view.viewer_hand {
        if card.timing == SpellTiming::Instant && card.kind != CardKind::Land {
            end_step_candidates.push(EndStepActionCandidate {
                action_id: card.object_id.0,
                kind: EndStepActionKind::InstantDraw,
                mana_cost: card.mana_cost.mana_value(),
                base_value_bps: 900,
                cards_drawn: 1,
                avoids_exile_loss: false,
            });
        }
    }
    if !recommended_blitz_cards.is_empty() {
        end_step_candidates.push(EndStepActionCandidate {
            action_id: u64::MAX - 1,
            kind: EndStepActionKind::SacrificeBlitzedForValue,
            mana_cost: 0,
            base_value_bps: 750,
            cards_drawn: 1,
            avoids_exile_loss: false,
        });
    }

    let end_step_ranking = evaluate_end_step_value_candidates(
        &EndStepValueContext {
            available_mana: open_mana,
            is_opponent_end_step: view.active_player != input.viewer,
            behind_on_board,
            remaining_library: input.library_outs.remaining_library,
            key_outs_remaining,
            opponent_threat_bps: highest_threat_bps,
        },
        &end_step_candidates,
        &input.config,
    );

    let plan_digest = compute_plan_digest(
        input.viewer,
        &draw_lookahead,
        &battle_rankings,
        &blitz_assessments,
        &end_step_ranking,
    );

    SmartBotHeuristicPlan {
        viewer: input.viewer,
        draw_lookahead,
        battle_rankings,
        blitz_assessments,
        end_step_ranking,
        recommended_battle_target,
        recommended_blitz_cards,
        plan_digest,
    }
}

/// Runs a deterministic 4-player Commander smart-bot simulation and computes each seat's
/// redacted heuristic plan digest, guaranteeing zero hidden-info leakage and reproducible output.
#[must_use]
pub fn run_four_bot_heuristic_simulation(
    seed: u64,
    pod: [BotSeatSpec; 4],
    max_steps: usize,
) -> HeuristicPodSimulationReport {
    let match_report = run_four_personality_match_bounded(seed, pod, max_steps);
    let config = TacticalHeuristicConfig::default();

    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &seed.to_le_bytes());
    hash = fnv1a_64_update(hash, &match_report.replay_digest.to_le_bytes());

    let mut seat_plans = Vec::with_capacity(4);
    for (idx, seat_stat) in match_report.seats.iter().enumerate() {
        let rem_lib = (99usize.saturating_sub(seat_stat.battlefield_count)).max(1) as u32;
        let input = SmartBotHeuristicInput {
            viewer: seat_stat.player,
            personality: seat_stat.personality,
            context: ThreatContext::default(),
            library_outs: LibraryOutsSummary {
                remaining_library: rem_lib,
                land_outs: (rem_lib / 3).max(1),
                removal_outs: (rem_lib / 10).max(1),
                board_wipe_outs: 2.min(rem_lib),
                counterspell_outs: 4.min(rem_lib),
                threat_outs: (rem_lib / 6).max(1),
            },
            bonus_draws: u32::from(idx == 0),
            draw_horizon_turns: 2,
            battles: Vec::new(),
            blitz_candidates: Vec::new(),
            config,
        };
        let draw_lookahead = evaluate_draw_odds_lookahead(
            &DrawOddsLookaheadInput {
                library_outs: input.library_outs,
                bonus_draws: input.bonus_draws,
                horizon_turns: input.draw_horizon_turns,
                lands_in_play: match_report.turn_number.min(8),
                turn_number: match_report.turn_number.max(1),
                behind_on_board: seat_stat.final_life < 25,
            },
            &config,
        );
        let plan_digest = compute_plan_digest(seat_stat.player, &draw_lookahead, &[], &[], &[]);
        hash = fnv1a_64_update(hash, &seat_stat.player.0.to_le_bytes());
        hash = fnv1a_64_update(hash, &plan_digest.to_le_bytes());

        seat_plans.push(SmartBotHeuristicPlan {
            viewer: seat_stat.player,
            draw_lookahead,
            battle_rankings: Vec::new(),
            blitz_assessments: Vec::new(),
            end_step_ranking: Vec::new(),
            recommended_battle_target: None,
            recommended_blitz_cards: Vec::new(),
            plan_digest,
        });
    }

    HeuristicPodSimulationReport {
        match_report,
        seat_plans,
        pod_heuristic_digest: hash,
    }
}

fn compute_plan_digest(
    viewer: PlayerId,
    draw: &DrawOddsLookaheadReport,
    battles: &[BattleAttackScore],
    blitz: &[BlitzValueAssessment],
    end_step: &[EndStepValueEvaluation],
) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, &viewer.0.to_le_bytes());
    h = fnv1a_64_update(h, &draw.effective_draws.to_le_bytes());
    h = fnv1a_64_update(h, &draw.land_hit_bps.to_le_bytes());
    h = fnv1a_64_update(h, &draw.any_answer_hit_bps.to_le_bytes());
    h = fnv1a_64_update(h, &draw.threat_hit_bps.to_le_bytes());
    h = fnv1a_64_update(h, &draw.draw_value_bonus_bps.to_le_bytes());
    for b in battles {
        h = fnv1a_64_update(h, &b.battle_id.to_le_bytes());
        h = fnv1a_64_update(h, &b.ev_bps.to_le_bytes());
    }
    for bl in blitz {
        h = fnv1a_64_update(h, &bl.card_id.to_le_bytes());
        h = fnv1a_64_update(h, &bl.blitz_ev_bps.to_le_bytes());
        h = fnv1a_64_update(h, &bl.normal_ev_bps.to_le_bytes());
    }
    for es in end_step {
        h = fnv1a_64_update(h, &es.action_id.to_le_bytes());
        h = fnv1a_64_update(h, &es.ev_bps.to_le_bytes());
    }
    h
}
