//! Redacted tactical lookahead integrating `ef-mtg-bot-ai::combat_lookahead` with
//! `PlayerTableView` threat evaluation and public-info interaction odds.
//!
//! Strictly zero-peeking: reads only public seat views, the bot's own hand, and aggregate
//! remaining library counts.

use ef_commander_live_session::CardView;
use ef_mtg_bot_ai::{
    AttackPlan, BPS_SCALE, BlockPlan, CombatCreatureProfile, CombatKeywordSet, DrawOutsOdds,
    LibraryOutsSummary, OpponentSeenTracker, StackResponseContext, StackResponseDecision,
    StackThreatKind, compute_library_outs_odds, evaluate_multi_ply_combat, evaluate_stack_response,
    select_best_block_assignment,
};
use ef_mtg_rules::{
    CardKind, CommanderStatus, KeywordAbility, PlayerId, PlayerStatus, SpellTiming,
    SummoningSickness,
};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;
use crate::probability_policy::estimate_opponent_interaction_threat;
use crate::threat::{PlayerTableView, ThreatContext, estimate_open_mana, evaluate_table_threats};

/// Converts a publicly visible [`CardView`] creature into a [`CombatCreatureProfile`].
///
/// Returns `None` for non-creatures. Maps all core MTG combat keywords cleanly.
#[must_use]
pub fn card_view_to_combat_profile(card: &CardView) -> Option<CombatCreatureProfile> {
    if card.kind != CardKind::Creature {
        return None;
    }
    let (power, toughness) = card.power_toughness.unwrap_or((0, 0));
    let mut keywords = CombatKeywordSet::default();
    let mut has_haste = false;
    let mut has_defender = false;

    for kw in &card.keywords {
        match kw {
            KeywordAbility::Flying => keywords.flying = true,
            KeywordAbility::Reach => keywords.reach = true,
            KeywordAbility::FirstStrike => keywords.first_strike = true,
            KeywordAbility::Trample => keywords.trample = true,
            KeywordAbility::Deathtouch => keywords.deathtouch = true,
            KeywordAbility::Lifelink => keywords.lifelink = true,
            KeywordAbility::Vigilance => keywords.vigilance = true,
            KeywordAbility::Menace => keywords.menace = true,
            KeywordAbility::Haste => has_haste = true,
            KeywordAbility::Defender => has_defender = true,
        }
    }

    let can_attack = !card.tapped
        && !has_defender
        && (card.summoning_sickness == SummoningSickness::Ready || has_haste);

    Some(CombatCreatureProfile {
        id: card.object_id.0,
        power,
        toughness,
        damage_marked: i32::try_from(card.marked_damage).unwrap_or(i32::MAX),
        mana_value: card.mana_cost.mana_value(),
        is_commander: card.commander_status == CommanderStatus::Commander,
        tapped: card.tapped,
        can_attack,
        keywords,
    })
}

/// Complete redacted lookahead assessment for one smart-bot decision point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartTacticalLookaheadPlan {
    /// Acting bot seat.
    pub viewer: PlayerId,
    /// Primary opposing target selected from public threat scoring.
    pub target_opponent: Option<PlayerId>,
    /// Multi-ply attack plan against `target_opponent`.
    pub attack_plan: AttackPlan,
    /// Optimal block plan when currently facing declared attackers.
    pub defense_plan: Option<BlockPlan>,
    /// Exact hypergeometric outs probabilities over the next draw window.
    pub draw_outs: DrawOutsOdds,
    /// Combined probability (bps) that at least one opponent holds playable interaction.
    pub interaction_threat_bps: u32,
    /// Instant-speed stack response / mana hold-up decision.
    pub stack_response: StackResponseDecision,
}

/// Runs integrated multi-ply combat lookahead, exact hypergeometric outs evaluation,
/// and instant-speed stack response policy strictly from redacted table state.
#[must_use]
pub fn evaluate_smart_tactical_lookahead(
    viewer: PlayerId,
    personality: BotPersonality,
    view: &PlayerTableView,
    context: &ThreatContext,
    library_outs: &LibraryOutsSummary,
    tracker: &OpponentSeenTracker,
    max_ply: u8,
) -> SmartTacticalLookaheadPlan {
    let threat_report = evaluate_table_threats(viewer, personality, view, context);
    let interaction_est = estimate_opponent_interaction_threat(viewer, view, Some(tracker));
    let draw_outs = compute_library_outs_odds(library_outs, 1);

    let me = view.seats.iter().find(|s| s.player == viewer);
    let my_life = me.map_or(0, |s| s.life);
    let available_mana = me.map_or(0, estimate_open_mana);

    let target_opponent = threat_report.highest_threat;
    let target_seat = target_opponent.and_then(|pid| {
        view.seats
            .iter()
            .find(|s| s.player == pid && s.status == PlayerStatus::Active)
    });

    let my_creatures: Vec<CombatCreatureProfile> = me
        .map(|s| {
            s.battlefield
                .iter()
                .filter_map(card_view_to_combat_profile)
                .collect()
        })
        .unwrap_or_default();

    let opp_creatures: Vec<CombatCreatureProfile> = target_seat
        .map(|s| {
            s.battlefield
                .iter()
                .filter_map(card_view_to_combat_profile)
                .collect()
        })
        .unwrap_or_default();

    let opp_life = target_seat.map_or(40, |s| s.life);
    let prior_cmd_to_opp = target_seat.map_or(0, |opp| {
        let my_cmd_ids: Vec<u64> = my_creatures
            .iter()
            .filter(|c| c.is_commander)
            .map(|c| c.id)
            .collect();
        view.commander_damage_entries
            .iter()
            .filter(|e| e.defender == opp.player && my_cmd_ids.contains(&e.commander_object_id.0))
            .map(|e| e.damage)
            .max()
            .unwrap_or(0)
    });

    let attack_plan = evaluate_multi_ply_combat(
        &my_creatures,
        &opp_creatures,
        opp_life,
        my_life,
        prior_cmd_to_opp,
        max_ply,
    );

    let incoming_attackers: Vec<CombatCreatureProfile> = view
        .combat
        .attackers
        .iter()
        .filter(|decl| decl.defender == viewer)
        .filter_map(|decl| {
            view.seats
                .iter()
                .flat_map(|s| s.battlefield.iter())
                .find(|c| c.object_id == decl.attacker)
                .and_then(card_view_to_combat_profile)
        })
        .collect();

    let defense_plan = if incoming_attackers.is_empty() {
        None
    } else {
        Some(select_best_block_assignment(
            &incoming_attackers,
            &my_creatures,
            my_life,
            0,
        ))
    };

    let cheapest_instant_cost = view
        .viewer_hand
        .iter()
        .filter(|c| c.timing == SpellTiming::Instant)
        .map(|c| c.mana_cost.mana_value())
        .min();

    let at_stack_decision = !view.stack_top_to_bottom.is_empty();
    let threat_kind = if at_stack_decision {
        if let Some(top) = view.stack_top_to_bottom.first() {
            if !top.is_spell {
                StackThreatKind::CommanderOrEngine
            } else {
                StackThreatKind::ComboWinPiece
            }
        } else {
            StackThreatKind::ValuePermanent
        }
    } else if interaction_est.any_opponent_holds_bps >= 6_500 {
        StackThreatKind::ComboWinPiece
    } else if interaction_est.any_opponent_holds_bps >= 3_500 {
        StackThreatKind::CommanderOrEngine
    } else {
        StackThreatKind::ValuePermanent
    };

    let opp_threat_prob =
        (f64::from(interaction_est.any_opponent_holds_bps) / f64::from(BPS_SCALE)).clamp(0.0, 1.0);
    let answer_outs = library_outs
        .removal_outs
        .saturating_add(library_outs.counterspell_outs);
    let sorcery_speed_play_ev_bps = match personality {
        BotPersonality::HertaComboControl => 5_000,
        BotPersonality::BronyaTempoMidrange => 5_800,
        BotPersonality::JingYuanTokenAggro => 7_200,
        BotPersonality::AventurineHighRollPolitics => 6_000,
        BotPersonality::StelleTrashPandaOpportunist => 6_400,
    };

    let stack_response = evaluate_stack_response(&StackResponseContext {
        threat_kind,
        opponent_lethal_threat_prob: opp_threat_prob,
        remaining_library: library_outs.remaining_library,
        answer_outs_remaining: answer_outs,
        draws_until_next_window: 1,
        available_mana,
        interaction_mana_cost: cheapest_instant_cost.unwrap_or(0),
        sorcery_speed_play_ev_bps,
        has_instant_interaction_in_hand: cheapest_instant_cost.is_some(),
        at_stack_decision,
    });

    SmartTacticalLookaheadPlan {
        viewer,
        target_opponent,
        attack_plan,
        defense_plan,
        draw_outs,
        interaction_threat_bps: interaction_est.any_opponent_holds_bps,
        stack_response,
    }
}
