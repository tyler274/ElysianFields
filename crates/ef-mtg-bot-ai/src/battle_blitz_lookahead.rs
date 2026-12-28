//! Hypergeometric draw-odds lookahead, CR 310 Battle defense attack scoring,
//! and CR 702.152 Blitz / end-step value heuristics.
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII, and
//! strictly zero-peeking (uses only aggregate remaining library counts and public board state).

use serde::{Deserialize, Serialize};

use crate::combat_lookahead::{
    LibraryOutsSummary, compute_library_outs_odds, hypergeom_at_least_one_clamped,
};
use crate::cr509_combat_eval::Cr509CombatEvalConfig;
use crate::draw_odds::hypergeom_expected_value;
use crate::probability::BPS_SCALE;

/// Default maximum draw horizon evaluated in lookahead (turns).
pub const MAX_DRAW_LOOKAHEAD_TURNS: u32 = 3;

/// Large EV bonus awarded when defeating a Battle flips it into a game-winning payoff.
pub const BATTLE_DEFEAT_WINCON_BONUS_BPS: i64 = 500_000;

/// Penalty applied when diverting lethal player damage to attack a Battle instead.
pub const LETHAL_DIVERSION_PENALTY_BPS: i64 = 900_000;

/// Configurable scoring weights for draw-odds, Battle, Blitz, and end-step heuristics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalHeuristicConfig {
    /// EV bps per point of combat damage dealt to a Battle (defaults to CR 509 config).
    pub battle_damage_weight_bps: i64,
    /// Baseline EV bps for drawing an extra card from Blitz end-step sacrifice.
    pub blitz_draw_base_bps: i64,
    /// Additional EV bps multiplier scaled by hypergeometric hit probability `[0, 1]`.
    pub hypergeom_out_weight_bps: i64,
    /// EV bps bonus for deferring instant-speed value actions until an opponent's end step.
    pub end_step_draw_bonus_bps: i64,
    /// EV bps weight for each point of mana saved by paying an alternate Blitz cost.
    pub blitz_mana_discount_bps: i64,
    /// EV bps penalty per point of stall risk when low on lands in the opening turns.
    pub land_stall_penalty_bps: i64,
}

impl Default for TacticalHeuristicConfig {
    fn default() -> Self {
        let cr509 = Cr509CombatEvalConfig::default();
        Self {
            battle_damage_weight_bps: cr509.battle_damage_value_bps,
            blitz_draw_base_bps: 1_200,
            hypergeom_out_weight_bps: 2_200,
            end_step_draw_bonus_bps: 650,
            blitz_mana_discount_bps: 350,
            land_stall_penalty_bps: 900,
        }
    }
}

/// Zero-peeking input for [`evaluate_draw_odds_lookahead`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsLookaheadInput {
    /// Aggregate remaining counts in the evaluating seat's hidden library.
    pub library_outs: LibraryOutsSummary,
    /// Extra draws scheduled beyond the natural 1 card per turn (e.g., engines/cantrips).
    pub bonus_draws: u32,
    /// Planning horizon in turns (clamped to `1..=MAX_DRAW_LOOKAHEAD_TURNS`).
    pub horizon_turns: u32,
    /// Current lands already in play under the evaluating seat's control.
    pub lands_in_play: u32,
    /// Current turn number (1-indexed).
    pub turn_number: u32,
    /// Whether the seat is currently behind on board/life and needs live outs.
    pub behind_on_board: bool,
}

/// Deterministic lookahead summary produced from exact hypergeometric odds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsLookaheadReport {
    /// Effective cards seen across the clamped horizon (natural draws + bonus draws).
    pub effective_draws: u32,
    /// Basis-point probability (`0..=10_000`) of drawing at least one land.
    pub land_hit_bps: u32,
    /// Basis-point probability (`0..=10_000`) of drawing at least one removal spell.
    pub removal_hit_bps: u32,
    /// Basis-point probability (`0..=10_000`) of drawing at least one board wipe.
    pub wipe_hit_bps: u32,
    /// Basis-point probability (`0..=10_000`) of drawing at least one counterspell.
    pub counter_hit_bps: u32,
    /// Basis-point probability (`0..=10_000`) of drawing at least one primary threat.
    pub threat_hit_bps: u32,
    /// Basis-point probability (`0..=10_000`) of drawing any answer (removal, wipe, or counter).
    pub any_answer_hit_bps: u32,
    /// Expected number of lands drawn across the horizon, scaled by `100` (e.g., `150` = `1.50`).
    pub expected_lands_x100: u32,
    /// Expected number of answers drawn across the horizon, scaled by `100`.
    pub expected_answers_x100: u32,
    /// Basis-point EV bonus awarded to lines that draw extra cards right now.
    pub draw_value_bonus_bps: i64,
    /// Basis-point EV bonus favoring holding mana open for instant interaction.
    pub hold_interaction_bonus_bps: i64,
    /// Basis-point EV bonus favoring proactive tempo pressure when odds favor threats.
    pub tempo_push_bonus_bps: i64,
    /// Whether the seat faces elevated mana-stall risk during turns `1..=5`.
    pub land_stall_risk: bool,
    /// Pure-ASCII diagnostic explanation.
    pub rationale: String,
}

/// Evaluates exact hypergeometric draw-odds lookahead without inspecting hidden library order.
#[must_use]
pub fn evaluate_draw_odds_lookahead(
    input: &DrawOddsLookaheadInput,
    config: &TacticalHeuristicConfig,
) -> DrawOddsLookaheadReport {
    let clamped_turns = input.horizon_turns.clamp(1, MAX_DRAW_LOOKAHEAD_TURNS);
    let effective_draws = clamped_turns.saturating_add(input.bonus_draws);
    let odds = compute_library_outs_odds(&input.library_outs, effective_draws);

    let pop_n = input.library_outs.remaining_library;
    let total_answers = input
        .library_outs
        .removal_outs
        .saturating_add(input.library_outs.board_wipe_outs)
        .saturating_add(input.library_outs.counterspell_outs)
        .min(pop_n);
    let any_answer_prob = hypergeom_at_least_one_clamped(pop_n, total_answers, effective_draws);

    let eff_draws_clamped = effective_draws.min(pop_n);
    let exp_lands = if pop_n == 0 || eff_draws_clamped == 0 {
        0.0
    } else {
        hypergeom_expected_value(
            pop_n,
            input.library_outs.land_outs.min(pop_n),
            eff_draws_clamped,
        )
    };
    let exp_answers = if pop_n == 0 || eff_draws_clamped == 0 {
        0.0
    } else {
        hypergeom_expected_value(pop_n, total_answers, eff_draws_clamped)
    };

    let land_hit_bps = prob_to_bps(odds.land_hit_prob);
    let removal_hit_bps = prob_to_bps(odds.removal_hit_prob);
    let wipe_hit_bps = prob_to_bps(odds.wipe_hit_prob);
    let counter_hit_bps = prob_to_bps(odds.counter_hit_prob);
    let threat_hit_bps = prob_to_bps(odds.threat_hit_prob);
    let any_answer_hit_bps = prob_to_bps(any_answer_prob);

    let expected_lands_x100 = scale_non_negative_x100(exp_lands);
    let expected_answers_x100 = scale_non_negative_x100(exp_answers);

    let land_stall_risk =
        input.turn_number <= 5 && input.lands_in_play < input.turn_number && land_hit_bps < 6_500;

    let key_hit_bps = if input.behind_on_board {
        any_answer_hit_bps.max(wipe_hit_bps)
    } else {
        threat_hit_bps.max(counter_hit_bps)
    };
    let mut draw_value_bonus_bps =
        (i64::from(key_hit_bps) * config.hypergeom_out_weight_bps) / i64::from(BPS_SCALE);
    if land_stall_risk {
        draw_value_bonus_bps = draw_value_bonus_bps.saturating_add(config.land_stall_penalty_bps);
    }

    let hold_interaction_bonus_bps = if input.behind_on_board {
        (i64::from(any_answer_hit_bps) * 1_400) / i64::from(BPS_SCALE)
    } else {
        (i64::from(counter_hit_bps) * 900) / i64::from(BPS_SCALE)
    };

    let tempo_push_bonus_bps = if land_stall_risk {
        0
    } else {
        (i64::from(threat_hit_bps) * 1_100) / i64::from(BPS_SCALE)
    };

    let rationale = format!(
        "draws={effective_draws} land={land_hit_bps}bps ans={any_answer_hit_bps}bps thr={threat_hit_bps}bps stall={land_stall_risk}"
    );

    DrawOddsLookaheadReport {
        effective_draws,
        land_hit_bps,
        removal_hit_bps,
        wipe_hit_bps,
        counter_hit_bps,
        threat_hit_bps,
        any_answer_hit_bps,
        expected_lands_x100,
        expected_answers_x100,
        draw_value_bonus_bps,
        hold_interaction_bonus_bps,
        tempo_push_bonus_bps,
        land_stall_risk,
        rationale,
    }
}

/// Public CR 310 Battle permanent profile visible to attacking bots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleTargetProfile {
    /// Object ID of the Battle permanent.
    pub battle_id: u64,
    /// Player ID currently designated as the Battle's protector.
    pub protector: u32,
    /// Current defense counters remaining on the Battle.
    pub defense_counters: u32,
    /// Estimated basis-point payoff from defeating and casting the transformed/back face.
    pub flip_payoff_bps: i64,
    /// Printed mana value of the Battle permanent.
    pub battle_mana_value: u32,
    /// Whether this Battle is a Siege (defeat grants its controller the exiled cast).
    pub is_siege: bool,
    /// Whether flipping this Battle immediately creates a lethal/win-condition line.
    pub flip_is_wincon: bool,
}

/// Candidate combat swing directed at a [`BattleTargetProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleAttackCandidate {
    /// Attacker object IDs committed against this Battle.
    pub attacker_ids: Vec<u64>,
    /// Projected unblocked combat damage landing on the Battle.
    pub projected_damage: u32,
    /// Estimated material EV (bps) lost if expected blockers trade/kill attackers.
    pub attackers_lost_value_bps: i64,
    /// Opportunity cost in life damage not dealt directly to the defending player.
    pub opportunity_cost_life_damage: u32,
}

/// Scored evaluation of attacking a CR 310 Battle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleAttackScore {
    /// Target Battle object ID.
    pub battle_id: u64,
    /// Protector player ID.
    pub protector: u32,
    /// Projected damage applied to defense counters.
    pub projected_damage: u32,
    /// Whether projected damage removes all remaining defense counters.
    pub defeats_battle: bool,
    /// Net expected value in basis points.
    pub ev_bps: i64,
    /// Whether the heuristic recommends committing this attack.
    pub recommended: bool,
    /// Pure-ASCII rationale.
    pub rationale: String,
}

/// Scores a single attack candidate aimed at a CR 310 Battle.
///
/// Penalizes diverting damage away from a lethal swing on the protector unless the
/// Battle's flip itself wins the game. Rewards defeating a Siege Battle cleanly.
#[must_use]
pub fn score_battle_attack_line(
    battle: &BattleTargetProfile,
    candidate: &BattleAttackCandidate,
    protector_life: i32,
    config: &TacticalHeuristicConfig,
) -> BattleAttackScore {
    let applied_damage = candidate.projected_damage.min(battle.defense_counters);
    let defeats_battle =
        battle.defense_counters > 0 && candidate.projected_damage >= battle.defense_counters;

    let damage_ev = i64::from(applied_damage).saturating_mul(config.battle_damage_weight_bps);
    let defeat_bonus = if defeats_battle {
        let siege_mult = if battle.is_siege { 120i64 } else { 100i64 };
        let scaled_payoff = (battle.flip_payoff_bps.saturating_mul(siege_mult)) / 100;
        let wincon = if battle.flip_is_wincon {
            BATTLE_DEFEAT_WINCON_BONUS_BPS
        } else {
            0
        };
        scaled_payoff.saturating_add(wincon)
    } else if battle.defense_counters > 0 {
        // Partial chip progress scales linearly with progress toward defeat.
        (battle
            .flip_payoff_bps
            .saturating_mul(i64::from(applied_damage)))
            / i64::from(battle.defense_counters).saturating_mul(2)
    } else {
        0
    };

    let opp_life_cost = i64::from(candidate.opportunity_cost_life_damage).saturating_mul(100);
    let diverts_lethal = protector_life > 0
        && i64::from(candidate.opportunity_cost_life_damage) >= i64::from(protector_life)
        && !(defeats_battle && battle.flip_is_wincon);
    let lethal_penalty = if diverts_lethal {
        LETHAL_DIVERSION_PENALTY_BPS
    } else {
        0
    };

    let ev_bps = damage_ev
        .saturating_add(defeat_bonus)
        .saturating_sub(candidate.attackers_lost_value_bps.max(0))
        .saturating_sub(opp_life_cost)
        .saturating_sub(lethal_penalty);

    let recommended = ev_bps > 0 && !diverts_lethal;
    let rationale = format!(
        "battle={} dmg={}/{} defeat={} ev={} rec={}",
        battle.battle_id,
        applied_damage,
        battle.defense_counters,
        defeats_battle,
        ev_bps,
        recommended
    );

    BattleAttackScore {
        battle_id: battle.battle_id,
        protector: battle.protector,
        projected_damage: applied_damage,
        defeats_battle,
        ev_bps,
        recommended,
        rationale,
    }
}

/// Ranks multiple Battle attack candidates descending by EV, ties broken by ascending `battle_id`.
#[must_use]
pub fn rank_battle_targets(
    entries: &[(BattleTargetProfile, BattleAttackCandidate, i32)],
    config: &TacticalHeuristicConfig,
) -> Vec<BattleAttackScore> {
    let mut scores: Vec<BattleAttackScore> = entries
        .iter()
        .map(|(battle, cand, life)| score_battle_attack_line(battle, cand, *life, config))
        .collect();
    scores.sort_by(|a, b| {
        b.ev_bps
            .cmp(&a.ev_bps)
            .then_with(|| a.battle_id.cmp(&b.battle_id))
    });
    scores
}

/// Candidate creature spell with an optional CR 702.152 Blitz alternate casting cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzCastOption {
    /// Object ID of the card in hand.
    pub card_id: u64,
    /// Normal mana value to cast as a permanent creature.
    pub normal_cost: u32,
    /// Blitz alternate mana value (grants Haste, end-step sacrifice, and draw on death).
    pub blitz_cost: u32,
    /// Creature power.
    pub power: i32,
    /// Creature toughness.
    pub toughness: i32,
    /// Estimated EV (bps) of attacking immediately this turn with Haste.
    pub attack_ev_bps: i64,
    /// Extra intrinsic EV (bps) for drawing a card when the Blitzed creature dies.
    pub draw_card_value_bps: i64,
    /// Probability (bps, `0..=10_000`) a normal cast gets blocked/swept before attacking.
    pub expected_removal_risk_bps: u32,
    /// Remaining cards in library (zero-peeking).
    pub remaining_library: u32,
    /// Remaining key outs in library that the Blitz death-draw can hit.
    pub key_outs_remaining: u32,
}

/// Recommended casting mode for a Blitz card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlitzDecision {
    /// Cast for full cost to keep the permanent body on the battlefield.
    CastNormal,
    /// Cast for Blitz cost for Haste pressure + guaranteed end-step sacrifice draw.
    CastBlitzed,
    /// Hold in hand because neither casting mode is currently affordable or positive EV.
    HoldForLater,
}

/// Heuristic comparison between casting normally vs. Blitzing a creature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzValueAssessment {
    /// Card object ID evaluated.
    pub card_id: u64,
    /// Net EV (bps) of casting normally (`i64::MIN / 4` when unaffordable).
    pub normal_ev_bps: i64,
    /// Net EV (bps) of casting via Blitz (`i64::MIN / 4` when unaffordable).
    pub blitz_ev_bps: i64,
    /// Hypergeometric hit probability (bps) of drawing a key out from the Blitz death trigger.
    pub draw_out_hit_bps: u32,
    /// Selected action recommendation.
    pub recommended: BlitzDecision,
    /// Pure-ASCII rationale.
    pub rationale: String,
}

/// Evaluates whether a CR 702.152 Blitz creature should be cast normally, Blitzed, or held.
#[must_use]
pub fn evaluate_blitz_cast_value(
    option: &BlitzCastOption,
    available_mana: u32,
    behind_on_board: bool,
    turn_number: u32,
    config: &TacticalHeuristicConfig,
) -> BlitzValueAssessment {
    const UNAFFORDABLE_EV: i64 = i64::MIN / 4;

    let can_normal = available_mana >= option.normal_cost;
    let can_blitz = available_mana >= option.blitz_cost;
    let draw_out_prob =
        hypergeom_at_least_one_clamped(option.remaining_library, option.key_outs_remaining, 1);
    let draw_out_hit_bps = prob_to_bps(draw_out_prob);

    let body_value_bps = i64::from(option.power.max(0))
        .saturating_mul(260)
        .saturating_add(i64::from(option.toughness.max(0)).saturating_mul(180));
    let removal_risk = option.expected_removal_risk_bps.min(BPS_SCALE);

    let normal_ev_bps = if can_normal {
        let survival_factor = i64::from(BPS_SCALE.saturating_sub(removal_risk));
        let persistent_body =
            (body_value_bps.saturating_mul(survival_factor)) / i64::from(BPS_SCALE);
        let delayed_attack = option.attack_ev_bps / 2;
        let low_mana_penalty = if available_mana > option.normal_cost && behind_on_board {
            0
        } else {
            150
        };
        persistent_body
            .saturating_add(delayed_attack)
            .saturating_sub(low_mana_penalty)
    } else {
        UNAFFORDABLE_EV
    };

    let blitz_ev_bps = if can_blitz {
        let mana_saved = option.normal_cost.saturating_sub(option.blitz_cost);
        let discount_bonus = i64::from(mana_saved).saturating_mul(config.blitz_mana_discount_bps);
        let out_bonus =
            (i64::from(draw_out_hit_bps) * config.hypergeom_out_weight_bps) / i64::from(BPS_SCALE);
        let card_draw_value = config
            .blitz_draw_base_bps
            .max(option.draw_card_value_bps)
            .saturating_add(out_bonus);
        // Behind on board or late turns prize immediate haste + card replacement over slow bodies.
        let tempo_bonus = if behind_on_board || turn_number >= 7 {
            450
        } else {
            0
        };
        // Facing heavy removal/wraths favors cycling through Blitz instead of losing the card.
        let removal_insulation = (i64::from(removal_risk) * 900) / i64::from(BPS_SCALE);
        option
            .attack_ev_bps
            .saturating_add(card_draw_value)
            .saturating_add(discount_bonus)
            .saturating_add(tempo_bonus)
            .saturating_add(removal_insulation)
    } else {
        UNAFFORDABLE_EV
    };

    let recommended = match (can_normal, can_blitz) {
        (false, false) => BlitzDecision::HoldForLater,
        (true, false) if normal_ev_bps > 0 => BlitzDecision::CastNormal,
        (false, true) if blitz_ev_bps > 0 => BlitzDecision::CastBlitzed,
        (true, true) => {
            if blitz_ev_bps >= normal_ev_bps && blitz_ev_bps > 0 {
                BlitzDecision::CastBlitzed
            } else if normal_ev_bps > 0 {
                BlitzDecision::CastNormal
            } else {
                BlitzDecision::HoldForLater
            }
        }
        _ => BlitzDecision::HoldForLater,
    };

    let rationale = format!(
        "card={} mode={recommended:?} blitz={blitz_ev_bps} normal={normal_ev_bps} draw_out={draw_out_hit_bps}bps",
        option.card_id
    );

    BlitzValueAssessment {
        card_id: option.card_id,
        normal_ev_bps,
        blitz_ev_bps,
        draw_out_hit_bps,
        recommended,
        rationale,
    }
}

/// Kind of candidate action evaluated during an end-step value window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndStepActionKind {
    /// Cast an instant-speed card-draw spell or activate a loot/draw ability.
    InstantDraw,
    /// Cast instant-speed removal before untap.
    InstantRemoval,
    /// Intentionally trigger/sacrifice a Blitzed permanent for its death draw before exile.
    SacrificeBlitzedForValue,
    /// Hold open mana across end step to represent interaction.
    HoldManaPass,
}

/// Candidate action available at an end step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndStepActionCandidate {
    /// Deterministic identifier for tie-breaking.
    pub action_id: u64,
    /// Action category.
    pub kind: EndStepActionKind,
    /// Mana cost required to execute this action.
    pub mana_cost: u32,
    /// Base intrinsic EV in basis points.
    pub base_value_bps: i64,
    /// Number of cards drawn if this action resolves.
    pub cards_drawn: u32,
    /// Whether this action responds directly to an imminent exile threat on a Blitzed creature.
    pub avoids_exile_loss: bool,
}

/// Context for scoring end-step value candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndStepValueContext {
    /// Available untapped mana plus floating pool.
    pub available_mana: u32,
    /// Whether this is an opponent's end step (true) vs. our own end step (false).
    pub is_opponent_end_step: bool,
    /// Whether the seat is currently behind on board.
    pub behind_on_board: bool,
    /// Remaining cards in the evaluating seat's library.
    pub remaining_library: u32,
    /// Remaining live outs (removal/wipes/combo pieces) in library.
    pub key_outs_remaining: u32,
    /// Probability (bps) that an opponent still holds a threat worth holding mana for.
    pub opponent_threat_bps: u32,
}

/// Scored end-step action candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndStepValueEvaluation {
    /// Matching candidate ID.
    pub action_id: u64,
    /// Action category.
    pub kind: EndStepActionKind,
    /// Net basis-point EV.
    pub ev_bps: i64,
    /// Hypergeometric probability (bps) of hitting a key out from drawn cards.
    pub draw_out_hit_bps: u32,
    /// Pure-ASCII rationale.
    pub rationale: String,
}

/// Ranks end-step value actions descending by EV, ties broken by ascending `action_id`.
#[must_use]
pub fn evaluate_end_step_value_candidates(
    ctx: &EndStepValueContext,
    candidates: &[EndStepActionCandidate],
    config: &TacticalHeuristicConfig,
) -> Vec<EndStepValueEvaluation> {
    let clamped_opp_threat = ctx.opponent_threat_bps.min(BPS_SCALE);
    let mut results: Vec<EndStepValueEvaluation> = candidates
        .iter()
        .filter(|cand| cand.mana_cost <= ctx.available_mana)
        .map(|cand| {
            let draw_prob = if cand.cards_drawn > 0 {
                hypergeom_at_least_one_clamped(
                    ctx.remaining_library,
                    ctx.key_outs_remaining,
                    cand.cards_drawn,
                )
            } else {
                0.0
            };
            let draw_out_hit_bps = prob_to_bps(draw_prob);
            let out_bonus = (i64::from(draw_out_hit_bps) * config.hypergeom_out_weight_bps)
                / i64::from(BPS_SCALE);

            let end_step_bonus = match cand.kind {
                EndStepActionKind::InstantDraw => {
                    let timing_bonus = if ctx.is_opponent_end_step {
                        config.end_step_draw_bonus_bps
                    } else {
                        0
                    };
                    timing_bonus.saturating_add(out_bonus)
                }
                EndStepActionKind::InstantRemoval => {
                    if ctx.is_opponent_end_step {
                        350
                    } else {
                        100
                    }
                }
                EndStepActionKind::SacrificeBlitzedForValue => {
                    let exile_save = if cand.avoids_exile_loss { 1_200 } else { 0 };
                    out_bonus.saturating_add(exile_save)
                }
                EndStepActionKind::HoldManaPass => {
                    let threat_hold =
                        (i64::from(clamped_opp_threat) * 1_100) / i64::from(BPS_SCALE);
                    if ctx.is_opponent_end_step {
                        threat_hold / 3
                    } else {
                        threat_hold
                    }
                }
            };

            let urgency = if ctx.behind_on_board && cand.cards_drawn > 0 {
                300
            } else {
                0
            };
            let ev_bps = cand
                .base_value_bps
                .saturating_add(end_step_bonus)
                .saturating_add(urgency);
            let rationale = format!(
                "action={} kind={:?} ev={ev_bps} draw_out={draw_out_hit_bps}bps",
                cand.action_id, cand.kind
            );

            EndStepValueEvaluation {
                action_id: cand.action_id,
                kind: cand.kind,
                ev_bps,
                draw_out_hit_bps,
                rationale,
            }
        })
        .collect();

    results.sort_by(|a, b| {
        b.ev_bps
            .cmp(&a.ev_bps)
            .then_with(|| a.action_id.cmp(&b.action_id))
    });
    results
}

fn prob_to_bps(prob: f64) -> u32 {
    if !prob.is_finite() || prob <= 0.0 {
        return 0;
    }
    let clamped = prob.clamp(0.0, 1.0);
    let scaled = (clamped * f64::from(BPS_SCALE)).round();
    (scaled as u32).min(BPS_SCALE)
}

fn scale_non_negative_x100(val: f64) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let scaled = (val * 100.0).round();
    if scaled >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        scaled as u32
    }
}
