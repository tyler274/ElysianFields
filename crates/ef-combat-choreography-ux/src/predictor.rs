//! Pre-confirm MTG combat outcome predictor and Arena outcome badge emitter.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::arrows::{CombatArrowDescriptor, build_combat_arrows};
use crate::digest::json_digest;
use crate::types::{
    AttackTarget, COMMANDER_LETHAL_DAMAGE, CombatCreature, DefenderState, IllegalBlockReason,
    Keyword, PlaneswalkerState, SeatId,
};

/// Combat participation role of a creature in the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CombatRole {
    Attacker,
    Blocker,
    Idle,
}

/// Arena-grade pre-confirm outcome badge rendered on creatures.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum OutcomeBadge {
    DiesInCombat,
    SurvivesWithDamage(u32),
    TramplesFor(u32),
    LifelinkGain(u32),
    LethalToDefender,
    LethalCommanderDamage(u32),
    IllegalBlockReason(IllegalBlockReason),
    UnblockedFor(u32),
    PlaneswalkerDestroyed,
    VigilanceRemainsUntapped,
}

/// Live damage split preview for one blocker in an attacker's ordered blocker list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerDamageSplit {
    pub blocker_id: String,
    pub blocker_name: String,
    pub order_index: usize,
    pub assigned_first_strike: u32,
    pub assigned_regular: u32,
    pub total_assigned: u32,
    pub lethal_threshold: u32,
    pub counter_damage_dealt: u32,
    pub dies: bool,
}

/// Predicted combat outcome for a single creature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatureOutcome {
    pub creature_id: String,
    pub creature_name: String,
    pub controller: SeatId,
    pub role: CombatRole,
    pub damage_dealt_total: u32,
    pub damage_received_total: u32,
    pub damage_to_player: u32,
    pub damage_to_planeswalker: u32,
    pub trample_damage: u32,
    pub lifelink_gain: u32,
    pub commander_damage_dealt: u32,
    pub dies: bool,
    pub badges: Vec<OutcomeBadge>,
    pub blocker_splits: Vec<BlockerDamageSplit>,
}

/// Predicted combat outcome for a defending player seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefenderOutcome {
    pub seat: SeatId,
    pub starting_life: i32,
    pub projected_life: i32,
    pub combat_damage_taken: u32,
    pub commander_damage_totals: BTreeMap<String, u32>,
    pub lethal_by_life: bool,
    pub lethal_by_commander: bool,
    pub lethal_commander_sources: Vec<(String, u32)>,
}

/// Predicted combat outcome for an attacked planeswalker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerOutcome {
    pub planeswalker_id: String,
    pub name: String,
    pub starting_loyalty: u32,
    pub projected_loyalty: u32,
    pub damage_taken: u32,
    pub destroyed: bool,
}

/// Net life delta summary per seat accounting for Lifelink gains and combat damage taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatLifeDelta {
    pub seat: SeatId,
    pub lifelink_gained: u32,
    pub damage_taken: u32,
    pub net_delta: i32,
}

/// Audit entry for an illegal blocking assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IllegalAssignmentReport {
    pub attacker_id: String,
    pub blocker_id: Option<String>,
    pub reason: IllegalBlockReason,
}

/// Complete deterministic combat prediction emitted before confirm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatPrediction {
    pub creatures: Vec<CreatureOutcome>,
    pub defenders: Vec<DefenderOutcome>,
    pub planeswalkers: Vec<PlaneswalkerOutcome>,
    pub seat_life_deltas: Vec<SeatLifeDelta>,
    pub illegal_assignments: Vec<IllegalAssignmentReport>,
    pub arrows: Vec<CombatArrowDescriptor>,
    pub digest: String,
}

#[derive(Serialize)]
struct PredictionDigestPayload<'a> {
    creatures: &'a [CreatureOutcome],
    defenders: &'a [DefenderOutcome],
    planeswalkers: &'a [PlaneswalkerOutcome],
    seat_life_deltas: &'a [SeatLifeDelta],
    illegal_assignments: &'a [IllegalAssignmentReport],
    arrows: &'a [CombatArrowDescriptor],
}

#[derive(Clone)]
struct LiveCreatureState {
    marked_damage: u32,
    deathtouch_since_sba: bool,
    alive: bool,
    damage_dealt: u32,
    damage_received: u32,
    damage_to_player: u32,
    damage_to_planeswalker: u32,
    trample_damage: u32,
    lifelink_gain: u32,
}

impl LiveCreatureState {
    fn from_creature(c: &CombatCreature) -> Self {
        Self {
            marked_damage: c.marked_damage,
            deathtouch_since_sba: false,
            alive: c.toughness > 0,
            damage_dealt: 0,
            damage_received: 0,
            damage_to_player: 0,
            damage_to_planeswalker: 0,
            trample_damage: 0,
            lifelink_gain: 0,
        }
    }

    fn apply_damage(&mut self, amount: u32, from_deathtouch: bool) {
        if amount == 0 {
            return;
        }
        self.marked_damage = self.marked_damage.saturating_add(amount);
        self.damage_received = self.damage_received.saturating_add(amount);
        if from_deathtouch {
            self.deathtouch_since_sba = true;
        }
    }

    fn check_sba(&mut self, creature: &CombatCreature) {
        if creature.toughness <= 0 {
            self.alive = false;
            return;
        }
        if !creature.has(Keyword::Indestructible) {
            let tough = creature.toughness as u32;
            if self.marked_damage >= tough || self.deathtouch_since_sba {
                self.alive = false;
            }
        }
        // CR 704.5h tracks deathtouch damage since the last SBA check.
        self.deathtouch_since_sba = false;
    }
}

/// Computes the exact pre-confirm combat prediction across First Strike and Regular
/// combat damage steps, emitting outcome badges, blocker splits, defender/planeswalker
/// projections, illegal block warnings, Bezier arrows, and an FNV-1a digest.
#[must_use]
pub fn predict_combat_outcomes(
    creatures: &BTreeMap<String, CombatCreature>,
    defenders: &BTreeMap<SeatId, DefenderState>,
    planeswalkers: &BTreeMap<String, PlaneswalkerState>,
    attackers: &BTreeMap<String, AttackTarget>,
    blockers: &BTreeMap<String, Vec<String>>,
) -> CombatPrediction {
    let mut live: BTreeMap<String, LiveCreatureState> = creatures
        .iter()
        .map(|(id, c)| (id.clone(), LiveCreatureState::from_creature(c)))
        .collect();

    let mut blocker_roles: BTreeSet<String> = BTreeSet::new();
    for list in blockers.values() {
        for bid in list {
            blocker_roles.insert(bid.clone());
        }
    }

    // Track illegal block assignments for badges & reports.
    let mut illegal_assignments = Vec::new();
    let mut illegal_by_creature: BTreeMap<String, Vec<IllegalBlockReason>> = BTreeMap::new();

    for (attacker_id, assigned) in blockers {
        let Some(attacker) = creatures.get(attacker_id) else {
            illegal_assignments.push(IllegalAssignmentReport {
                attacker_id: attacker_id.clone(),
                blocker_id: None,
                reason: IllegalBlockReason::UnknownAttacker,
            });
            continue;
        };
        let target_seat = attackers.get(attacker_id).map(AttackTarget::defending_seat);

        if attacker.has(Keyword::Menace) && assigned.len() == 1 {
            let reason = IllegalBlockReason::MenaceRequiresTwoBlockers;
            illegal_assignments.push(IllegalAssignmentReport {
                attacker_id: attacker_id.clone(),
                blocker_id: Some(assigned[0].clone()),
                reason,
            });
            illegal_by_creature
                .entry(attacker_id.clone())
                .or_default()
                .push(reason);
            illegal_by_creature
                .entry(assigned[0].clone())
                .or_default()
                .push(reason);
        }

        let mut seen = BTreeSet::new();
        for bid in assigned {
            if !seen.insert(bid.as_str()) {
                let reason = IllegalBlockReason::DuplicateBlocker;
                illegal_assignments.push(IllegalAssignmentReport {
                    attacker_id: attacker_id.clone(),
                    blocker_id: Some(bid.clone()),
                    reason,
                });
                illegal_by_creature
                    .entry(bid.clone())
                    .or_default()
                    .push(reason);
                continue;
            }
            let Some(blocker) = creatures.get(bid) else {
                illegal_assignments.push(IllegalAssignmentReport {
                    attacker_id: attacker_id.clone(),
                    blocker_id: Some(bid.clone()),
                    reason: IllegalBlockReason::UnknownBlocker,
                });
                continue;
            };
            if attackers.contains_key(bid) {
                let reason = IllegalBlockReason::BlockerIsAttacking;
                illegal_assignments.push(IllegalAssignmentReport {
                    attacker_id: attacker_id.clone(),
                    blocker_id: Some(bid.clone()),
                    reason,
                });
                illegal_by_creature
                    .entry(bid.clone())
                    .or_default()
                    .push(reason);
            } else if let Some(seat) = target_seat
                && let Some(reason) = blocker.can_individually_block(attacker, seat)
            {
                illegal_assignments.push(IllegalAssignmentReport {
                    attacker_id: attacker_id.clone(),
                    blocker_id: Some(bid.clone()),
                    reason,
                });
                illegal_by_creature
                    .entry(attacker_id.clone())
                    .or_default()
                    .push(reason);
                illegal_by_creature
                    .entry(bid.clone())
                    .or_default()
                    .push(reason);
            }
        }
    }

    // Track per-attacker per-blocker splits across both combat damage steps.
    let mut split_fs: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut split_reg: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut split_threshold: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut player_dmg_by_seat: BTreeMap<SeatId, u32> = BTreeMap::new();
    let mut cmdr_dmg_added: BTreeMap<(SeatId, String), u32> = BTreeMap::new();
    let mut pw_dmg_by_id: BTreeMap<String, u32> = BTreeMap::new();
    let mut lifelink_by_seat: BTreeMap<SeatId, u32> = BTreeMap::new();

    for (attacker_id, assigned) in blockers {
        if let Some(attacker) = creatures.get(attacker_id) {
            let deathtouch = attacker.has(Keyword::Deathtouch);
            for bid in assigned {
                if let Some(blocker) = creatures.get(bid) {
                    let threshold =
                        lethal_assignment_needed(blocker, blocker.marked_damage, deathtouch);
                    split_threshold.insert((attacker_id.clone(), bid.clone()), threshold);
                }
            }
        }
    }

    // Execute First Strike step, SBA check, Regular step, SBA check.
    for is_first_strike_step in [true, false] {
        let mut pending_damage: Vec<(String, u32, bool)> = Vec::new();

        for (attacker_id, target) in attackers {
            let Some(attacker) = creatures.get(attacker_id) else {
                continue;
            };
            let attacker_alive = live.get(attacker_id).is_some_and(|s| s.alive);
            if !attacker_alive {
                continue;
            }

            let declared_blockers: Vec<&str> = blockers
                .get(attacker_id)
                .map(|v| {
                    v.iter()
                        .filter(|bid| creatures.contains_key(*bid))
                        .map(String::as_str)
                        .collect()
                })
                .unwrap_or_default();
            let was_blocked = !declared_blockers.is_empty();

            let attacker_strikes_now = if is_first_strike_step {
                attacker.strikes_first()
            } else {
                attacker.strikes_regular()
            };

            if attacker_strikes_now {
                let mut remaining = attacker.effective_power();
                let atk_deathtouch = attacker.has(Keyword::Deathtouch);
                let atk_trample = attacker.has(Keyword::Trample);
                let atk_lifelink = attacker.has(Keyword::Lifelink);
                let mut total_dealt_this_step = 0u32;

                if !was_blocked {
                    if remaining > 0 {
                        total_dealt_this_step = remaining;
                        apply_defender_damage(
                            attacker_id,
                            attacker.is_commander,
                            target,
                            remaining,
                            false,
                            &mut live,
                            &mut player_dmg_by_seat,
                            &mut cmdr_dmg_added,
                            &mut pw_dmg_by_id,
                        );
                    }
                } else {
                    let live_blockers: Vec<&str> = declared_blockers
                        .iter()
                        .copied()
                        .filter(|bid| live.get(*bid).is_some_and(|s| s.alive))
                        .collect();

                    if live_blockers.is_empty() {
                        // CR 509.1h / 702.19c: blocked attacker with no live blockers only deals damage with Trample.
                        if atk_trample && remaining > 0 {
                            total_dealt_this_step = remaining;
                            apply_defender_damage(
                                attacker_id,
                                attacker.is_commander,
                                target,
                                remaining,
                                true,
                                &mut live,
                                &mut player_dmg_by_seat,
                                &mut cmdr_dmg_added,
                                &mut pw_dmg_by_id,
                            );
                        }
                    } else {
                        let last_idx = live_blockers.len() - 1;
                        for (idx, bid) in live_blockers.iter().enumerate() {
                            if remaining == 0 {
                                break;
                            }
                            let Some(blocker) = creatures.get(*bid) else {
                                continue;
                            };
                            let prior_marked = live.get(*bid).map_or(0, |s| s.marked_damage);
                            let lethal =
                                lethal_assignment_needed(blocker, prior_marked, atk_deathtouch);
                            let assigned = if idx == last_idx && !atk_trample {
                                remaining
                            } else {
                                remaining.min(lethal)
                            };
                            if assigned > 0 {
                                pending_damage.push(((*bid).to_owned(), assigned, atk_deathtouch));
                                remaining -= assigned;
                                total_dealt_this_step =
                                    total_dealt_this_step.saturating_add(assigned);
                                let map = if is_first_strike_step {
                                    &mut split_fs
                                } else {
                                    &mut split_reg
                                };
                                let split_entry = map
                                    .entry((attacker_id.clone(), (*bid).to_owned()))
                                    .or_insert(0);
                                *split_entry = split_entry.saturating_add(assigned);
                            }
                        }

                        if remaining > 0 && atk_trample {
                            total_dealt_this_step = total_dealt_this_step.saturating_add(remaining);
                            apply_defender_damage(
                                attacker_id,
                                attacker.is_commander,
                                target,
                                remaining,
                                true,
                                &mut live,
                                &mut player_dmg_by_seat,
                                &mut cmdr_dmg_added,
                                &mut pw_dmg_by_id,
                            );
                        }
                    }
                }

                if total_dealt_this_step > 0 {
                    if let Some(state) = live.get_mut(attacker_id) {
                        state.damage_dealt =
                            state.damage_dealt.saturating_add(total_dealt_this_step);
                        if atk_lifelink {
                            state.lifelink_gain =
                                state.lifelink_gain.saturating_add(total_dealt_this_step);
                        }
                    }
                    if atk_lifelink {
                        let ll = lifelink_by_seat.entry(attacker.controller).or_insert(0);
                        *ll = ll.saturating_add(total_dealt_this_step);
                    }
                }
            }

            // Blockers deal counter-damage to the attacker.
            for bid in declared_blockers {
                let Some(blocker) = creatures.get(bid) else {
                    continue;
                };
                let blocker_alive = live.get(bid).is_some_and(|s| s.alive);
                if !blocker_alive {
                    continue;
                }
                let blocker_strikes_now = if is_first_strike_step {
                    blocker.strikes_first()
                } else {
                    blocker.strikes_regular()
                };
                if !blocker_strikes_now {
                    continue;
                }
                let dmg = blocker.effective_power();
                if dmg > 0 {
                    let blk_deathtouch = blocker.has(Keyword::Deathtouch);
                    let blk_lifelink = blocker.has(Keyword::Lifelink);
                    pending_damage.push((attacker_id.clone(), dmg, blk_deathtouch));
                    if let Some(b_state) = live.get_mut(bid) {
                        b_state.damage_dealt = b_state.damage_dealt.saturating_add(dmg);
                        if blk_lifelink {
                            b_state.lifelink_gain = b_state.lifelink_gain.saturating_add(dmg);
                        }
                    }
                    if blk_lifelink {
                        let ll = lifelink_by_seat.entry(blocker.controller).or_insert(0);
                        *ll = ll.saturating_add(dmg);
                    }
                }
            }
        }

        // Apply all combat damage simultaneously for this step.
        for (target_id, amount, from_deathtouch) in pending_damage {
            if let Some(state) = live.get_mut(&target_id) {
                state.apply_damage(amount, from_deathtouch);
            }
        }

        // State-based actions at the end of this combat damage step.
        for (id, creature) in creatures {
            if let Some(state) = live.get_mut(id) {
                state.check_sba(creature);
            }
        }
    }

    // Build DefenderOutcome map first so creature badges can reference lethal player/commander status.
    let mut defender_outcomes_map: BTreeMap<SeatId, DefenderOutcome> = BTreeMap::new();
    for (seat, defender) in defenders {
        let taken = player_dmg_by_seat.get(seat).copied().unwrap_or(0);
        let projected_life = i64::from(defender.life)
            .saturating_sub(i64::from(taken))
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;

        let mut commander_damage_totals = defender.commander_damage_received.clone();
        for ((d_seat, cmdr_id), &added) in &cmdr_dmg_added {
            if d_seat == seat && added > 0 {
                let entry = commander_damage_totals.entry(cmdr_id.clone()).or_insert(0);
                *entry = entry.saturating_add(added);
            }
        }

        let lethal_commander_sources: Vec<(String, u32)> = commander_damage_totals
            .iter()
            .filter(|&(_, &total)| total >= COMMANDER_LETHAL_DAMAGE)
            .map(|(id, &total)| (id.clone(), total))
            .collect();

        let lethal_by_commander = !lethal_commander_sources.is_empty();
        let lethal_by_life = projected_life <= 0;

        defender_outcomes_map.insert(
            *seat,
            DefenderOutcome {
                seat: *seat,
                starting_life: defender.life,
                projected_life,
                combat_damage_taken: taken,
                commander_damage_totals,
                lethal_by_life,
                lethal_by_commander,
                lethal_commander_sources,
            },
        );
    }

    // Build PlaneswalkerOutcome list.
    let mut planeswalker_outcomes = Vec::new();
    let mut destroyed_pws = BTreeSet::new();
    for (pw_id, pw) in planeswalkers {
        let taken = pw_dmg_by_id.get(pw_id).copied().unwrap_or(0);
        let projected_loyalty = pw.loyalty.saturating_sub(taken);
        let destroyed = taken > 0 && projected_loyalty == 0;
        if destroyed {
            destroyed_pws.insert(pw_id.clone());
        }
        planeswalker_outcomes.push(PlaneswalkerOutcome {
            planeswalker_id: pw_id.clone(),
            name: pw.name.clone(),
            starting_loyalty: pw.loyalty,
            projected_loyalty,
            damage_taken: taken,
            destroyed,
        });
    }

    // Build CreatureOutcome map with Arena badges and multi-blocker damage splits.
    let mut creature_outcomes_map: BTreeMap<String, CreatureOutcome> = BTreeMap::new();
    for (id, creature) in creatures {
        let Some(state) = live.get(id) else {
            continue;
        };
        let target = attackers.get(id);
        let role = if target.is_some() {
            CombatRole::Attacker
        } else if blocker_roles.contains(id) {
            CombatRole::Blocker
        } else {
            CombatRole::Idle
        };

        let dies = !state.alive;
        let mut badges = Vec::new();

        if let Some(reasons) = illegal_by_creature.get(id) {
            let mut dedup = BTreeSet::new();
            for r in reasons {
                if dedup.insert(*r) {
                    badges.push(OutcomeBadge::IllegalBlockReason(*r));
                }
            }
        }

        if role != CombatRole::Idle {
            if dies {
                badges.push(OutcomeBadge::DiesInCombat);
            } else if state.damage_received > 0 {
                badges.push(OutcomeBadge::SurvivesWithDamage(state.damage_received));
            }
        }

        if state.trample_damage > 0 {
            badges.push(OutcomeBadge::TramplesFor(state.trample_damage));
        }

        if state.lifelink_gain > 0 {
            badges.push(OutcomeBadge::LifelinkGain(state.lifelink_gain));
        }

        let commander_damage_dealt = if creature.is_commander {
            state.damage_to_player
        } else {
            0
        };

        if let Some(atk_target) = target {
            if creature.has(Keyword::Vigilance) {
                badges.push(OutcomeBadge::VigilanceRemainsUntapped);
            }

            let is_blocked = blockers
                .get(id)
                .is_some_and(|list| list.iter().any(|bid| creatures.contains_key(bid)));

            match atk_target {
                AttackTarget::Player { seat } => {
                    if !is_blocked && state.damage_to_player > 0 {
                        badges.push(OutcomeBadge::UnblockedFor(state.damage_to_player));
                    }
                    if let Some(def_out) = defender_outcomes_map.get(seat) {
                        if def_out.lethal_by_life && state.damage_to_player > 0 {
                            badges.push(OutcomeBadge::LethalToDefender);
                        }
                        if creature.is_commander
                            && let Some(&total_cmdr) = def_out.commander_damage_totals.get(id)
                            && total_cmdr >= COMMANDER_LETHAL_DAMAGE
                        {
                            badges.push(OutcomeBadge::LethalCommanderDamage(total_cmdr));
                        }
                    }
                }
                AttackTarget::Planeswalker {
                    planeswalker_id, ..
                } => {
                    if !is_blocked && state.damage_to_planeswalker > 0 {
                        badges.push(OutcomeBadge::UnblockedFor(state.damage_to_planeswalker));
                    }
                    if destroyed_pws.contains(planeswalker_id) && state.damage_to_planeswalker > 0 {
                        badges.push(OutcomeBadge::PlaneswalkerDestroyed);
                    }
                }
            }
        }

        let blocker_splits = if let Some(assigned) = blockers.get(id) {
            assigned
                .iter()
                .enumerate()
                .filter_map(|(order_index, bid)| {
                    let b_creature = creatures.get(bid)?;
                    let b_state = live.get(bid)?;
                    let key = (id.clone(), bid.clone());
                    let assigned_first_strike = split_fs.get(&key).copied().unwrap_or(0);
                    let assigned_regular = split_reg.get(&key).copied().unwrap_or(0);
                    let total_assigned = assigned_first_strike.saturating_add(assigned_regular);
                    let lethal_threshold = split_threshold.get(&key).copied().unwrap_or(0);
                    Some(BlockerDamageSplit {
                        blocker_id: bid.clone(),
                        blocker_name: b_creature.name.clone(),
                        order_index,
                        assigned_first_strike,
                        assigned_regular,
                        total_assigned,
                        lethal_threshold,
                        counter_damage_dealt: b_state.damage_dealt,
                        dies: !b_state.alive,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        creature_outcomes_map.insert(
            id.clone(),
            CreatureOutcome {
                creature_id: id.clone(),
                creature_name: creature.name.clone(),
                controller: creature.controller,
                role,
                damage_dealt_total: state.damage_dealt,
                damage_received_total: state.damage_received,
                damage_to_player: state.damage_to_player,
                damage_to_planeswalker: state.damage_to_planeswalker,
                trample_damage: state.trample_damage,
                lifelink_gain: state.lifelink_gain,
                commander_damage_dealt,
                dies,
                badges,
                blocker_splits,
            },
        );
    }

    // Build per-seat net life deltas.
    let mut seats: BTreeSet<SeatId> = defenders.keys().copied().collect();
    seats.extend(creatures.values().map(|c| c.controller));
    let seat_life_deltas: Vec<SeatLifeDelta> = seats
        .into_iter()
        .map(|seat| {
            let lifelink_gained = lifelink_by_seat.get(&seat).copied().unwrap_or(0);
            let damage_taken = player_dmg_by_seat.get(&seat).copied().unwrap_or(0);
            let net_delta = i64::from(lifelink_gained)
                .saturating_sub(i64::from(damage_taken))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            SeatLifeDelta {
                seat,
                lifelink_gained,
                damage_taken,
                net_delta,
            }
        })
        .collect();

    let arrows = build_combat_arrows(
        creatures,
        defenders,
        planeswalkers,
        attackers,
        blockers,
        &creature_outcomes_map,
        &defender_outcomes_map,
    );

    let creatures_vec: Vec<CreatureOutcome> = creature_outcomes_map.into_values().collect();
    let defenders_vec: Vec<DefenderOutcome> = defender_outcomes_map.into_values().collect();

    let digest = json_digest(&PredictionDigestPayload {
        creatures: &creatures_vec,
        defenders: &defenders_vec,
        planeswalkers: &planeswalker_outcomes,
        seat_life_deltas: &seat_life_deltas,
        illegal_assignments: &illegal_assignments,
        arrows: &arrows,
    });

    CombatPrediction {
        creatures: creatures_vec,
        defenders: defenders_vec,
        planeswalkers: planeswalker_outcomes,
        seat_life_deltas,
        illegal_assignments,
        arrows,
        digest,
    }
}

fn lethal_assignment_needed(
    blocker: &CombatCreature,
    marked_damage_so_far: u32,
    attacker_has_deathtouch: bool,
) -> u32 {
    if blocker.toughness <= 0 {
        return 0;
    }
    if attacker_has_deathtouch {
        // CR 702.2c / 702.19b: 1 damage from deathtouch is lethal for assignment,
        // even against Indestructible blockers.
        return 1;
    }
    (blocker.toughness as u32).saturating_sub(marked_damage_so_far)
}

#[allow(clippy::too_many_arguments)]
fn apply_defender_damage(
    attacker_id: &str,
    is_commander: bool,
    target: &AttackTarget,
    amount: u32,
    is_trample: bool,
    live: &mut BTreeMap<String, LiveCreatureState>,
    player_dmg_by_seat: &mut BTreeMap<SeatId, u32>,
    cmdr_dmg_added: &mut BTreeMap<(SeatId, String), u32>,
    pw_dmg_by_id: &mut BTreeMap<String, u32>,
) {
    match target {
        AttackTarget::Player { seat } => {
            let entry = player_dmg_by_seat.entry(*seat).or_insert(0);
            *entry = entry.saturating_add(amount);
            if is_commander {
                let cmdr_entry = cmdr_dmg_added
                    .entry((*seat, attacker_id.to_owned()))
                    .or_insert(0);
                *cmdr_entry = cmdr_entry.saturating_add(amount);
            }
            if let Some(state) = live.get_mut(attacker_id) {
                state.damage_to_player = state.damage_to_player.saturating_add(amount);
                if is_trample {
                    state.trample_damage = state.trample_damage.saturating_add(amount);
                }
            }
        }
        AttackTarget::Planeswalker {
            planeswalker_id, ..
        } => {
            let pw_entry = pw_dmg_by_id.entry(planeswalker_id.clone()).or_insert(0);
            *pw_entry = pw_entry.saturating_add(amount);
            if let Some(state) = live.get_mut(attacker_id) {
                state.damage_to_planeswalker = state.damage_to_planeswalker.saturating_add(amount);
                if is_trample {
                    state.trample_damage = state.trample_damage.saturating_add(amount);
                }
            }
        }
    }
}
