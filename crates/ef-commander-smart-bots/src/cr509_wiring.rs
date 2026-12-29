//! Redacted Smart Bot wiring for `ef_mtg_bot_ai::cr509_combat_eval`.
//!
//! Translates publicly visible [`CardView`] creatures from a [`PlayerTableView`] into
//! `ef_mtg_rules::combat::ExtendedCombatProfile` records (zero hidden-zone peeking) and
//! evaluates multi-blocker / extended-keyword combat lines using single-source-of-truth
//! CR 509-510 rules math.

use std::collections::BTreeMap;

use ef_commander_live_session::CardView;
use ef_mtg_bot_ai::{
    Cr509CombatContext, Cr509CombatEvalConfig, Cr509CombatEvaluation,
    evaluate_cr509_multi_blocker_line, select_best_blocker_order_for_attacker,
    select_best_defensive_cr509_block,
};
use ef_mtg_rules::combat::{
    CombatCreature, CombatDefenderTarget, ExtendedCombatKeywords, ExtendedCombatProfile,
    KeywordAbility, OrderedMultiBlockAssignment,
};
use ef_mtg_rules::commander::CommanderTracker;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::{PlayerState, TapState};
use ef_mtg_rules::{CardKind, SummoningSickness};
use serde::{Deserialize, Serialize};

use crate::threat::PlayerTableView;

/// Summary of one Smart Bot CR 509-510 attack/defense evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartBotCr509CombatPlan {
    /// Attacking creature object ID.
    pub attacker_id: ObjectId,
    /// Target defending player.
    pub target_opponent: PlayerId,
    /// Best legal blocker subset chosen by the defender (empty = no block).
    pub best_defense_blockers: Vec<ObjectId>,
    /// Resulting optimal blocker damage-assignment ordering chosen by the attacker.
    pub best_attacker_order: Vec<ObjectId>,
    /// Net EV (bps) from the attacking seat's perspective after optimal defense.
    pub recommended_ev_bps: i64,
    /// Full CR 509-510 combat evaluation breakdown.
    pub evaluation: Cr509CombatEvaluation,
}

/// Converts a publicly visible creature [`CardView`] into an [`ExtendedCombatProfile`].
///
/// Returns `None` for non-creatures. Applies optional caller-supplied extended keyword
/// bitflags (Double Strike, Indestructible, Protection from Attacker).
#[must_use]
pub fn card_view_to_extended_combat_profile(
    card: &CardView,
    extra: ExtendedCombatKeywords,
) -> Option<ExtendedCombatProfile> {
    if card.kind != CardKind::Creature {
        return None;
    }
    let (power, toughness) = card.power_toughness.unwrap_or((0, 0));
    let creature = CombatCreature {
        object_id: card.object_id,
        controller: card.controller,
        power,
        toughness,
        marked_damage: card.marked_damage,
        tapped_state: if card.tapped {
            TapState::Tapped
        } else {
            TapState::Untapped
        },
        summoning_sickness: card.summoning_sickness,
        commander_status: card.commander_status,
        keywords: card.keywords.clone(),
    };
    Some(ExtendedCombatProfile::new(creature, extra))
}

/// Builds a redacted `(profiles, players, commander_tracker)` snapshot for a pair of seats
/// strictly from public [`PlayerTableView`] information.
#[must_use]
pub fn build_redacted_cr509_snapshot(
    attacker_seat: PlayerId,
    defender_seat: PlayerId,
    view: &PlayerTableView,
    extra_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
) -> (
    BTreeMap<ObjectId, ExtendedCombatProfile>,
    BTreeMap<PlayerId, PlayerState>,
    CommanderTracker,
) {
    let mut profiles = BTreeMap::new();
    let mut players = BTreeMap::new();

    for seat in &view.seats {
        if seat.player != attacker_seat && seat.player != defender_seat {
            continue;
        }
        let _ = players.insert(seat.player, PlayerState::new(seat.player, seat.life));
        for card in &seat.battlefield {
            let extra = extra_keywords
                .get(&card.object_id)
                .copied()
                .unwrap_or(ExtendedCombatKeywords::NONE);
            if let Some(prof) = card_view_to_extended_combat_profile(card, extra) {
                let _ = profiles.insert(card.object_id, prof);
            }
        }
    }

    let mut tracker = CommanderTracker::new();
    for entry in &view.commander_damage_entries {
        if entry.defender == attacker_seat || entry.defender == defender_seat {
            let _ = tracker.record_commander_combat_damage(
                entry.defender,
                entry.commander_object_id,
                entry.damage,
            );
        }
    }

    (profiles, players, tracker)
}

/// Evaluates a single concrete CR 509-510 blocker ordering strictly from redacted table view.
#[must_use]
pub fn evaluate_smart_bot_cr509_ordered_line(
    attacker_seat: PlayerId,
    defender_seat: PlayerId,
    attacker_id: ObjectId,
    ordered_blockers: &[ObjectId],
    view: &PlayerTableView,
    extra_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    config: &Cr509CombatEvalConfig,
) -> Option<Cr509CombatEvaluation> {
    let (profiles, players, tracker) =
        build_redacted_cr509_snapshot(attacker_seat, defender_seat, view, extra_keywords);
    let ctx = Cr509CombatContext {
        attacker_player: attacker_seat,
        defender_player: defender_seat,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config,
    };
    let assignment = [OrderedMultiBlockAssignment {
        attacker: attacker_id,
        target: CombatDefenderTarget::Player(defender_seat),
        ordered_blockers: ordered_blockers.to_vec(),
    }];
    evaluate_cr509_multi_blocker_line(&ctx, &assignment).ok()
}

/// Evaluates one attacking creature against all untapped defenders using CR 509-510
/// multi-blocker defensive subset search and optimal attacker damage ordering.
#[must_use]
pub fn evaluate_smart_bot_cr509_attack_and_block(
    attacker_seat: PlayerId,
    defender_seat: PlayerId,
    attacker_id: ObjectId,
    view: &PlayerTableView,
    extra_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    config: &Cr509CombatEvalConfig,
) -> Option<SmartBotCr509CombatPlan> {
    let (profiles, players, tracker) =
        build_redacted_cr509_snapshot(attacker_seat, defender_seat, view, extra_keywords);
    if !profiles
        .get(&attacker_id)
        .is_some_and(|p| p.creature.controller == attacker_seat)
    {
        return None;
    }

    let candidate_blockers: Vec<ObjectId> = profiles
        .values()
        .filter(|p| {
            p.creature.controller == defender_seat && p.creature.tapped_state == TapState::Untapped
        })
        .map(|p| p.creature.object_id)
        .collect();

    let ctx = Cr509CombatContext {
        attacker_player: attacker_seat,
        defender_player: defender_seat,
        profiles: &profiles,
        players: &players,
        tracker: &tracker,
        config,
    };
    let (best_defense_blockers, evaluation) = select_best_defensive_cr509_block(
        &ctx,
        attacker_id,
        CombatDefenderTarget::Player(defender_seat),
        &candidate_blockers,
    )?;
    let (best_attacker_order, _) = select_best_blocker_order_for_attacker(
        &ctx,
        attacker_id,
        CombatDefenderTarget::Player(defender_seat),
        &best_defense_blockers,
    )?;

    Some(SmartBotCr509CombatPlan {
        attacker_id,
        target_opponent: defender_seat,
        best_defense_blockers,
        best_attacker_order,
        recommended_ev_bps: evaluation.ev_bps,
        evaluation,
    })
}

/// Evaluates every legal attacking creature controlled by `attacker_seat` against
/// `defender_seat`'s untapped blockers using CR 509-510 combat rules.
#[must_use]
pub fn evaluate_smart_bot_cr509_multi_attack(
    attacker_seat: PlayerId,
    defender_seat: PlayerId,
    view: &PlayerTableView,
    extra_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    config: &Cr509CombatEvalConfig,
) -> Vec<SmartBotCr509CombatPlan> {
    let Some(att_seat) = view.seats.iter().find(|s| s.player == attacker_seat) else {
        return Vec::new();
    };
    let mut plans = Vec::new();
    for card in &att_seat.battlefield {
        let can_attack = card.kind == CardKind::Creature
            && !card.tapped
            && !card.keywords.contains(&KeywordAbility::Defender)
            && (card.summoning_sickness == SummoningSickness::Ready
                || card.keywords.contains(&KeywordAbility::Haste));
        if !can_attack {
            continue;
        }
        if let Some(plan) = evaluate_smart_bot_cr509_attack_and_block(
            attacker_seat,
            defender_seat,
            card.object_id,
            view,
            extra_keywords,
            config,
        ) {
            plans.push(plan);
        }
    }
    plans
}
