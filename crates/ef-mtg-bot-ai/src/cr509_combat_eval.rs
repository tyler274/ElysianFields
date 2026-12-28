//! Bot AI CR 509-510 multi-blocker and extended-keyword combat evaluator.
//!
//! Wires `ef_mtg_rules::combat::{resolve_multi_blocker_combat_cr509_510, lethal_assignment_for_blocker}`
//! directly into deterministic, non-mutating Bot AI attack/block lookahead so the AI accurately
//! values Deathtouch + Trample, First Strike / Double Strike two-step kills, Indestructible
//! survival, Protection prevention without blocking trample excess, Lifelink races, and Menace
//! multi-blocks.

use std::collections::BTreeMap;

use ef_mtg_rules::combat::{
    BlockValidationError, CombatCreature, CombatDamageStep, CombatDefenderTarget,
    ExtendedCombatOutcome, ExtendedCombatProfile, OrderedMultiBlockAssignment,
    lethal_assignment_for_blocker, resolve_multi_blocker_combat_cr509_510,
};
use ef_mtg_rules::commander::CommanderTracker;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::PlayerState;
use serde::{Deserialize, Serialize};

use crate::mulligan_mana_and_combat_eval_bounds::LETHAL_COMMANDER_THRESHOLD;

/// Maximum blocker-order permutations evaluated per attacker (exact up to `4! = 24`).
pub const MAX_BLOCKER_ORDER_PERMUTATIONS: usize = 24;

/// Maximum candidate blockers considered for exact defensive subset search.
pub const MAX_CANDIDATE_BLOCKERS: usize = 6;

/// Scoring weights used to turn a [`ExtendedCombatOutcome`] into basis-point EV.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cr509CombatEvalConfig {
    /// EV bps per point of life gained by the attacking player.
    pub attacker_life_value_bps: i64,
    /// EV bps per point of life lost by the defending player.
    pub defender_life_loss_value_bps: i64,
    /// EV bps per point of material (`max(1, power + toughness)`) destroyed.
    pub creature_death_weight_bps: i64,
    /// EV bps per point of combat damage dealt to a defending planeswalker.
    pub planeswalker_damage_value_bps: i64,
    /// EV bps per point of combat damage dealt to a defending battle.
    pub battle_damage_value_bps: i64,
    /// Large EV bonus awarded when combat achieves lethal life or commander damage.
    pub lethal_bonus_bps: i64,
    /// Commander combat damage threshold treated as lethal (default: 21).
    pub commander_lethal_threshold: u32,
}

impl Default for Cr509CombatEvalConfig {
    fn default() -> Self {
        Self {
            attacker_life_value_bps: 100,
            defender_life_loss_value_bps: 100,
            creature_death_weight_bps: 100,
            planeswalker_damage_value_bps: 150,
            battle_damage_value_bps: 130,
            lethal_bonus_bps: 1_000_000,
            commander_lethal_threshold: LETHAL_COMMANDER_THRESHOLD,
        }
    }
}

/// Deterministic Bot AI evaluation of a CR 509-510 combat assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cr509CombatEvaluation {
    /// Net expected value in basis points from the attacking player's perspective.
    pub ev_bps: i64,
    /// Net life change for the attacking player (positive = gained life via Lifelink).
    pub attacker_life_delta: i32,
    /// Net life change for the defending player (negative = lost life).
    pub defender_life_delta: i32,
    /// New commander combat damage added during this combat.
    pub commander_damage_added: BTreeMap<(PlayerId, ObjectId), u32>,
    /// Total excess trample damage routed past blockers to any target.
    pub excess_trample_damage: u32,
    /// Total damage prevented by Protection from attacker.
    pub prevented_by_protection: u32,
    /// Total damage dealt to defending planeswalkers.
    pub planeswalker_damage_total: u32,
    /// Total damage dealt to defending battles.
    pub battle_damage_total: u32,
    /// Attacking-player creatures destroyed.
    pub attacker_losses: Vec<ObjectId>,
    /// Defending-player creatures destroyed.
    pub defender_losses: Vec<ObjectId>,
    /// Creatures that absorbed lethal/deathtouch damage but survived via Indestructible.
    pub indestructible_survivors: Vec<ObjectId>,
    /// Whether the defending player reached `<= 0` life or lethal commander damage.
    pub lethal_to_defender: bool,
    /// Whether any commander reached the configured lethal commander threshold.
    pub lethal_commander_hit: bool,
    /// Whether the first-strike sub-step executed.
    pub first_strike_step_ran: bool,
    /// Double-strike hit log `(source, step, total_amount)`.
    pub double_strike_hits: Vec<(ObjectId, CombatDamageStep, u32)>,
    /// Raw CR 509-510 rules outcome backing this evaluation.
    pub outcome: ExtendedCombatOutcome,
}

/// Single-source preview of minimum lethal damage required against `blocker`.
#[must_use]
pub fn evaluate_lethal_assignment_preview(
    blocker: &CombatCreature,
    attacker_has_deathtouch: bool,
    already_deathtouch_damaged: bool,
) -> u32 {
    lethal_assignment_for_blocker(blocker, attacker_has_deathtouch, already_deathtouch_damaged)
}

/// Borrowed immutable combat snapshot passed to CR 509-510 Bot AI evaluators.
#[derive(Debug, Clone, Copy)]
pub struct Cr509CombatContext<'a> {
    /// Attacking player ID.
    pub attacker_player: PlayerId,
    /// Defending player ID.
    pub defender_player: PlayerId,
    /// Participating creature profiles indexed by [`ObjectId`].
    pub profiles: &'a BTreeMap<ObjectId, ExtendedCombatProfile>,
    /// Player states indexed by [`PlayerId`].
    pub players: &'a BTreeMap<PlayerId, PlayerState>,
    /// Pre-combat commander damage tracker.
    pub tracker: &'a CommanderTracker,
    /// EV scoring weights.
    pub config: &'a Cr509CombatEvalConfig,
}

/// Evaluates a concrete multi-blocker combat line without mutating caller state.
pub fn evaluate_cr509_multi_blocker_line(
    ctx: &Cr509CombatContext<'_>,
    assignments: &[OrderedMultiBlockAssignment],
) -> Result<Cr509CombatEvaluation, BlockValidationError> {
    let mut profiles = ctx.profiles.clone();
    let mut players = ctx.players.clone();
    let mut tracker = ctx.tracker.clone();

    let att_life_before = players.get(&ctx.attacker_player).map_or(0, |p| p.life);
    let def_life_before = players.get(&ctx.defender_player).map_or(0, |p| p.life);

    let outcome = resolve_multi_blocker_combat_cr509_510(
        assignments,
        &mut profiles,
        &mut players,
        &mut tracker,
    )?;

    let att_life_after = players.get(&ctx.attacker_player).map_or(0, |p| p.life);
    let def_life_after = players.get(&ctx.defender_player).map_or(0, |p| p.life);
    let attacker_life_delta = att_life_after.saturating_sub(att_life_before);
    let defender_life_delta = def_life_after.saturating_sub(def_life_before);

    let mut commander_damage_added = BTreeMap::new();
    let mut lethal_commander_hit = false;
    for (&key, &after_dmg) in &tracker.combat_damage {
        let before_dmg = ctx.tracker.combat_damage.get(&key).copied().unwrap_or(0);
        if after_dmg > before_dmg {
            let _ = commander_damage_added.insert(key, after_dmg.saturating_sub(before_dmg));
        }
        if key.0 == ctx.defender_player && after_dmg >= ctx.config.commander_lethal_threshold {
            lethal_commander_hit = true;
        }
    }

    let mut attacker_losses = Vec::new();
    let mut defender_losses = Vec::new();
    let mut attacker_material_lost = 0i64;
    let mut defender_material_lost = 0i64;
    for &oid in &outcome.summary.creatures_to_destroy {
        let Some(prof) = ctx.profiles.get(&oid) else {
            continue;
        };
        let material = creature_material_value(&prof.creature);
        if prof.creature.controller == ctx.attacker_player {
            attacker_losses.push(oid);
            attacker_material_lost = attacker_material_lost.saturating_add(material);
        } else if prof.creature.controller == ctx.defender_player {
            defender_losses.push(oid);
            defender_material_lost = defender_material_lost.saturating_add(material);
        }
    }

    let excess_trample_damage = outcome
        .excess_trample_to_target
        .iter()
        .fold(0u32, |acc, &(_, _, amt)| acc.saturating_add(amt));
    let prevented_by_protection = outcome
        .prevented_by_protection
        .iter()
        .fold(0u32, |acc, &(_, _, amt)| acc.saturating_add(amt));
    let planeswalker_damage_total = outcome
        .planeswalker_damage
        .values()
        .copied()
        .fold(0u32, u32::saturating_add);
    let battle_damage_total = outcome
        .battle_damage
        .values()
        .copied()
        .fold(0u32, u32::saturating_add);

    let defender_life_lost = i64::from(def_life_before.saturating_sub(def_life_after));
    let attacker_life_gain = i64::from(attacker_life_delta);
    let lethal_to_defender = def_life_after <= 0 || lethal_commander_hit;

    let mut ev_bps = defender_life_lost
        .saturating_mul(ctx.config.defender_life_loss_value_bps)
        .saturating_add(attacker_life_gain.saturating_mul(ctx.config.attacker_life_value_bps))
        .saturating_add(
            defender_material_lost
                .saturating_sub(attacker_material_lost)
                .saturating_mul(ctx.config.creature_death_weight_bps),
        )
        .saturating_add(
            i64::from(planeswalker_damage_total)
                .saturating_mul(ctx.config.planeswalker_damage_value_bps),
        )
        .saturating_add(
            i64::from(battle_damage_total).saturating_mul(ctx.config.battle_damage_value_bps),
        );
    if lethal_to_defender {
        ev_bps = ev_bps.saturating_add(ctx.config.lethal_bonus_bps);
    }

    Ok(Cr509CombatEvaluation {
        ev_bps,
        attacker_life_delta,
        defender_life_delta,
        commander_damage_added,
        excess_trample_damage,
        prevented_by_protection,
        planeswalker_damage_total,
        battle_damage_total,
        attacker_losses,
        defender_losses,
        indestructible_survivors: outcome.survivors_with_indestructible.clone(),
        lethal_to_defender,
        lethal_commander_hit,
        first_strike_step_ran: outcome.first_strike_step_ran,
        double_strike_hits: outcome.double_strike_hits.clone(),
        outcome,
    })
}

/// Evaluates legal blocker assignment orderings for a single attacker and returns the
/// ordering maximizing `ev_bps` (bounded at [`MAX_BLOCKER_ORDER_PERMUTATIONS`]).
#[must_use]
pub fn select_best_blocker_order_for_attacker(
    ctx: &Cr509CombatContext<'_>,
    attacker: ObjectId,
    target: CombatDefenderTarget,
    blockers: &[ObjectId],
) -> Option<(Vec<ObjectId>, Cr509CombatEvaluation)> {
    let mut perms = Vec::new();
    let mut sorted = blockers.to_vec();
    sorted.sort_unstable();
    collect_permutations_capped(&mut sorted, 0, MAX_BLOCKER_ORDER_PERMUTATIONS, &mut perms);

    let mut best: Option<(Vec<ObjectId>, Cr509CombatEvaluation)> = None;
    for order in perms {
        let assignment = [OrderedMultiBlockAssignment {
            attacker,
            target,
            ordered_blockers: order.clone(),
        }];
        let Ok(eval) = evaluate_cr509_multi_blocker_line(ctx, &assignment) else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some((best_order, best_eval)) => {
                eval.ev_bps > best_eval.ev_bps
                    || (eval.ev_bps == best_eval.ev_bps && order < *best_order)
            }
        };
        if replace {
            best = Some((order, eval));
        }
    }
    best
}

/// Searches legal defensive blocking subsets (respecting Menace, Flying/Reach, and tap state)
/// and picks the subset minimizing attacker EV (assuming the attacker picks optimal blocker order).
#[must_use]
pub fn select_best_defensive_cr509_block(
    ctx: &Cr509CombatContext<'_>,
    attacker: ObjectId,
    target: CombatDefenderTarget,
    candidate_blockers: &[ObjectId],
) -> Option<(Vec<ObjectId>, Cr509CombatEvaluation)> {
    let mut pool = candidate_blockers.to_vec();
    pool.sort_unstable();
    pool.dedup();
    if pool.len() > MAX_CANDIDATE_BLOCKERS {
        pool.truncate(MAX_CANDIDATE_BLOCKERS);
    }

    let subset_count = 1usize << pool.len();
    let mut best: Option<(Vec<ObjectId>, Cr509CombatEvaluation)> = None;
    for mask in 0..subset_count {
        let mut chosen = Vec::new();
        for (idx, &oid) in pool.iter().enumerate() {
            if (mask & (1usize << idx)) != 0 {
                chosen.push(oid);
            }
        }
        let Some((best_order, eval)) =
            select_best_blocker_order_for_attacker(ctx, attacker, target, &chosen)
        else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some((best_order_prev, best_eval)) => {
                eval.ev_bps < best_eval.ev_bps
                    || (eval.ev_bps == best_eval.ev_bps && best_order < *best_order_prev)
            }
        };
        if replace {
            best = Some((best_order, eval));
        }
    }
    best
}

fn creature_material_value(creature: &CombatCreature) -> i64 {
    i64::from(creature.power.max(0))
        .saturating_add(i64::from(creature.toughness.max(0)))
        .max(1)
}

fn collect_permutations_capped(
    items: &mut [ObjectId],
    start: usize,
    cap: usize,
    out: &mut Vec<Vec<ObjectId>>,
) {
    if out.len() >= cap {
        return;
    }
    if start >= items.len() {
        out.push(items.to_vec());
        return;
    }
    for idx in start..items.len() {
        items.swap(start, idx);
        collect_permutations_capped(items, start + 1, cap, out);
        items.swap(start, idx);
        if out.len() >= cap {
            return;
        }
    }
}
