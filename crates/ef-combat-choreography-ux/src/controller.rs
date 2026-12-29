//! Interactive MTG Arena-grade combat UX controller with one-click shortcuts.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::arrows::CombatArrowDescriptor;
use crate::error::CombatUxError;
use crate::predictor::{BlockerDamageSplit, CombatPrediction, predict_combat_outcomes};
use crate::types::{
    AttackTarget, COMMANDER_LETHAL_DAMAGE, CombatCreature, DefenderState, Keyword,
    PlaneswalkerState, SeatId,
};

/// Stateful combat choreography controller holding battlefield creatures,
/// defenders, planeswalkers, and pending attack/block declarations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatUxController {
    creatures: BTreeMap<String, CombatCreature>,
    defenders: BTreeMap<SeatId, DefenderState>,
    planeswalkers: BTreeMap<String, PlaneswalkerState>,
    attackers: BTreeMap<String, AttackTarget>,
    blockers: BTreeMap<String, Vec<String>>,
}

impl CombatUxController {
    /// Creates an empty combat UX controller.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or replaces a creature snapshot on the battlefield.
    pub fn register_creature(&mut self, creature: CombatCreature) {
        self.creatures.insert(creature.id.clone(), creature);
    }

    /// Registers or replaces a defending player seat snapshot.
    pub fn register_defender(&mut self, defender: DefenderState) {
        self.defenders.insert(defender.seat, defender);
    }

    /// Registers or replaces a planeswalker snapshot.
    pub fn register_planeswalker(&mut self, planeswalker: PlaneswalkerState) {
        self.planeswalkers
            .insert(planeswalker.id.clone(), planeswalker);
    }

    /// Returns a reference to all registered creatures.
    #[must_use]
    pub fn creatures(&self) -> &BTreeMap<String, CombatCreature> {
        &self.creatures
    }

    /// Returns the currently declared attackers and their targets.
    #[must_use]
    pub fn attackers(&self) -> &BTreeMap<String, AttackTarget> {
        &self.attackers
    }

    /// Returns the currently declared ordered blockers keyed by attacker ID.
    #[must_use]
    pub fn blockers(&self) -> &BTreeMap<String, Vec<String>> {
        &self.blockers
    }

    /// Declares a creature as attacking a player seat or planeswalker.
    pub fn declare_attacker(
        &mut self,
        attacker_id: &str,
        target: AttackTarget,
    ) -> Result<(), CombatUxError> {
        let Some(attacker) = self.creatures.get(attacker_id) else {
            return Err(CombatUxError::UnknownCreature(attacker_id.to_owned()));
        };
        if !attacker.can_attack() {
            return Err(CombatUxError::CreatureCannotAttack(attacker_id.to_owned()));
        }
        match &target {
            AttackTarget::Player { seat } => {
                if !self.defenders.contains_key(seat) {
                    return Err(CombatUxError::UnknownDefender(*seat));
                }
                if attacker.controller == *seat {
                    return Err(CombatUxError::CannotAttackSelf {
                        attacker_id: attacker_id.to_owned(),
                        seat: *seat,
                    });
                }
            }
            AttackTarget::Planeswalker {
                planeswalker_id, ..
            } => {
                let Some(pw) = self.planeswalkers.get(planeswalker_id) else {
                    return Err(CombatUxError::UnknownPlaneswalker(planeswalker_id.clone()));
                };
                if pw.controller == attacker.controller {
                    return Err(CombatUxError::CannotAttackOwnPlaneswalker {
                        attacker_id: attacker_id.to_owned(),
                        planeswalker_id: planeswalker_id.clone(),
                    });
                }
            }
        }
        // Remove creature from any blocking role if previously assigned.
        self.remove_blocker(attacker_id);
        self.attackers.insert(attacker_id.to_owned(), target);
        Ok(())
    }

    /// Removes an attacker declaration and clears any blockers assigned to it.
    pub fn remove_attacker(&mut self, attacker_id: &str) -> Result<(), CombatUxError> {
        if self.attackers.remove(attacker_id).is_none() {
            return Err(CombatUxError::NotAnAttacker(attacker_id.to_owned()));
        }
        self.blockers.remove(attacker_id);
        Ok(())
    }

    /// Declares a blocker against a declared attacker.
    ///
    /// Rule violations such as Flying/Reach or Menace single-blocking are preserved
    /// in state so [`Self::predict_combat_outcomes`] can surface live red illegal
    /// block badges prior to confirmation. Structural errors (unknown IDs, blocking
    /// your own attacker, or blocking with an attacking creature) fail fast.
    pub fn declare_blocker(
        &mut self,
        blocker_id: &str,
        attacker_id: &str,
    ) -> Result<(), CombatUxError> {
        let Some(blocker) = self.creatures.get(blocker_id) else {
            return Err(CombatUxError::UnknownCreature(blocker_id.to_owned()));
        };
        let Some(attacker) = self.creatures.get(attacker_id) else {
            return Err(CombatUxError::UnknownCreature(attacker_id.to_owned()));
        };
        if !self.attackers.contains_key(attacker_id) {
            return Err(CombatUxError::NotAnAttacker(attacker_id.to_owned()));
        }
        if blocker.controller == attacker.controller {
            return Err(CombatUxError::InvalidBlockerDeclaration {
                blocker_id: blocker_id.to_owned(),
                attacker_id: attacker_id.to_owned(),
                reason: "cannot block your own attacking creature".to_owned(),
            });
        }
        if self.attackers.contains_key(blocker_id) {
            return Err(CombatUxError::InvalidBlockerDeclaration {
                blocker_id: blocker_id.to_owned(),
                attacker_id: attacker_id.to_owned(),
                reason: "attacking creature cannot be declared as a blocker".to_owned(),
            });
        }

        // Move blocker cleanly from any prior attacker assignment.
        self.remove_blocker(blocker_id);
        self.blockers
            .entry(attacker_id.to_owned())
            .or_default()
            .push(blocker_id.to_owned());
        Ok(())
    }

    /// Removes a blocker from whichever attacker it is currently blocking.
    pub fn remove_blocker(&mut self, blocker_id: &str) {
        let mut empty_keys = Vec::new();
        for (atk_id, list) in &mut self.blockers {
            list.retain(|b| b != blocker_id);
            if list.is_empty() {
                empty_keys.push(atk_id.clone());
            }
        }
        for k in empty_keys {
            self.blockers.remove(&k);
        }
    }

    /// One-click shortcut: declares all legal attackers controlled by `attacker_seat`
    /// targeting `target_seat`, skipping Defender, tapped, and summoning-sick non-Haste
    /// creatures.
    pub fn attack_all_legal(&mut self, attacker_seat: SeatId, target_seat: SeatId) -> Vec<String> {
        if !self.defenders.contains_key(&target_seat) || attacker_seat == target_seat {
            return Vec::new();
        }
        let legal_ids: Vec<String> = self
            .creatures
            .values()
            .filter(|c| c.controller == attacker_seat && c.can_attack())
            .map(|c| c.id.clone())
            .collect();
        for id in &legal_ids {
            self.remove_blocker(id);
            self.attackers
                .insert(id.clone(), AttackTarget::Player { seat: target_seat });
        }
        legal_ids
    }

    /// One-click shortcut: clears all attack and block declarations.
    pub fn clear_all_assignments(&mut self) {
        self.attackers.clear();
        self.blockers.clear();
    }

    /// Reorders the multi-blocker damage assignment order for `attacker_id` and
    /// immediately returns the live [`BlockerDamageSplit`] preview.
    pub fn reorder_multi_blockers(
        &mut self,
        attacker_id: &str,
        ordered_blocker_ids: Vec<String>,
    ) -> Result<Vec<BlockerDamageSplit>, CombatUxError> {
        if !self.attackers.contains_key(attacker_id) {
            return Err(CombatUxError::NotAnAttacker(attacker_id.to_owned()));
        }
        let Some(current) = self.blockers.get(attacker_id) else {
            return Err(CombatUxError::InvalidBlockerReorder {
                attacker_id: attacker_id.to_owned(),
                reason: "attacker has no assigned blockers".to_owned(),
            });
        };

        let current_set: BTreeSet<&str> = current.iter().map(String::as_str).collect();
        let new_set: BTreeSet<&str> = ordered_blocker_ids.iter().map(String::as_str).collect();
        if ordered_blocker_ids.len() != current.len()
            || new_set.len() != ordered_blocker_ids.len()
            || new_set != current_set
        {
            return Err(CombatUxError::InvalidBlockerReorder {
                attacker_id: attacker_id.to_owned(),
                reason: "new order must be an exact permutation of current blockers".to_owned(),
            });
        }

        self.blockers
            .insert(attacker_id.to_owned(), ordered_blocker_ids);

        let prediction = self.predict_combat_outcomes();
        let splits = prediction
            .creatures
            .into_iter()
            .find(|c| c.creature_id == attacker_id)
            .map(|c| c.blocker_splits)
            .unwrap_or_default();
        Ok(splits)
    }

    /// Deterministic greedy tactical blocker solver for `defender_seat`.
    ///
    /// Priority order:
    /// 1. Prevent lethal 21 commander damage or lethal player life damage.
    /// 2. Make favorable free kills (blocker survives while killing attacker).
    /// 3. Make favorable value trades (attacker mana value or power >= blocker).
    ///
    /// Always obeys Flying/Reach and Menace (pairs 2 blockers or skips Menace).
    pub fn auto_block_optimal(&mut self, defender_seat: SeatId) -> Vec<(String, String)> {
        let Some(defender) = self.defenders.get(&defender_seat).cloned() else {
            return Vec::new();
        };

        // Clear any previous blockers belonging to this defender seat.
        let defender_blocker_ids: BTreeSet<String> = self
            .creatures
            .values()
            .filter(|c| c.controller == defender_seat)
            .map(|c| c.id.clone())
            .collect();
        let mut empty_keys = Vec::new();
        for (atk_id, list) in &mut self.blockers {
            list.retain(|bid| !defender_blocker_ids.contains(bid));
            if list.is_empty() {
                empty_keys.push(atk_id.clone());
            }
        }
        for k in empty_keys {
            self.blockers.remove(&k);
        }

        // Gather all attackers threatening this defender (player or planeswalkers).
        let mut incoming: Vec<(String, bool)> = self
            .attackers
            .iter()
            .filter_map(|(atk_id, target)| {
                if target.defending_seat() == defender_seat {
                    let is_player = matches!(target, AttackTarget::Player { .. });
                    Some((atk_id.clone(), is_player))
                } else {
                    None
                }
            })
            .collect();

        if incoming.is_empty() {
            return Vec::new();
        }

        // Track available untapped, non-attacking blockers controlled by defender_seat.
        let mut available_blockers: BTreeSet<String> = self
            .creatures
            .values()
            .filter(|c| {
                c.controller == defender_seat && !c.tapped && !self.attackers.contains_key(&c.id)
            })
            .map(|c| c.id.clone())
            .collect();

        let mut assigned_pairs: Vec<(String, String)> = Vec::new();

        // Sort incoming attackers by threat: lethal commander > player attacks > damage > value > id.
        incoming.sort_by(|(id_a, is_p_a), (id_b, is_p_b)| {
            let a = &self.creatures[id_a];
            let b = &self.creatures[id_b];
            let cmdr_lethal_a = *is_p_a
                && a.is_commander
                && defender
                    .prior_commander_damage(&a.id)
                    .saturating_add(potential_damage(a))
                    >= COMMANDER_LETHAL_DAMAGE;
            let cmdr_lethal_b = *is_p_b
                && b.is_commander
                && defender
                    .prior_commander_damage(&b.id)
                    .saturating_add(potential_damage(b))
                    >= COMMANDER_LETHAL_DAMAGE;
            cmdr_lethal_b
                .cmp(&cmdr_lethal_a)
                .then_with(|| is_p_b.cmp(is_p_a))
                .then_with(|| potential_damage(b).cmp(&potential_damage(a)))
                .then_with(|| b.mana_value.cmp(&a.mana_value))
                .then_with(|| id_a.cmp(id_b))
        });

        let mut blocked_attackers: BTreeSet<String> = BTreeSet::new();

        // Phase 1: Prevent lethal commander damage (CR 903.10a).
        for (atk_id, is_player) in &incoming {
            if !*is_player || blocked_attackers.contains(atk_id) {
                continue;
            }
            let attacker = &self.creatures[atk_id];
            if !attacker.is_commander {
                continue;
            }
            let threatens_cmdr_lethal = defender
                .prior_commander_damage(&attacker.id)
                .saturating_add(potential_damage(attacker))
                >= COMMANDER_LETHAL_DAMAGE;
            if !threatens_cmdr_lethal {
                continue;
            }
            if let Some(chosen) = pick_best_emergency_group(
                attacker,
                defender_seat,
                &self.creatures,
                &available_blockers,
            ) {
                apply_block_group(
                    atk_id,
                    chosen,
                    &mut self.blockers,
                    &mut available_blockers,
                    &mut assigned_pairs,
                );
                blocked_attackers.insert(atk_id.clone());
            }
        }

        // Phase 2: Prevent lethal life damage to the defending player.
        let mut unblocked_player_damage: i64 = incoming
            .iter()
            .filter(|(id, is_player)| *is_player && !blocked_attackers.contains(id))
            .map(|(id, _)| i64::from(potential_damage(&self.creatures[id])))
            .fold(0_i64, i64::saturating_add);

        while unblocked_player_damage >= i64::from(defender.life) {
            // Find the highest-damage unblocked player attacker we can legally block.
            let next_target = incoming
                .iter()
                .filter(|(id, is_player)| *is_player && !blocked_attackers.contains(id))
                .filter_map(|(atk_id, _)| {
                    let attacker = &self.creatures[atk_id];
                    let group = pick_best_emergency_group(
                        attacker,
                        defender_seat,
                        &self.creatures,
                        &available_blockers,
                    )?;
                    Some((atk_id.clone(), group))
                })
                .next();

            let Some((atk_id, group)) = next_target else {
                break;
            };
            let attacker = &self.creatures[&atk_id];
            let dmg_prevented = if attacker.has(Keyword::Trample) {
                let absorbed = group
                    .iter()
                    .map(|bid| self.creatures[bid].toughness.max(0) as u32)
                    .fold(0_u32, u32::saturating_add);
                i64::from(potential_damage(attacker).min(absorbed))
            } else {
                i64::from(potential_damage(attacker))
            };
            apply_block_group(
                &atk_id,
                group,
                &mut self.blockers,
                &mut available_blockers,
                &mut assigned_pairs,
            );
            blocked_attackers.insert(atk_id);
            unblocked_player_damage = unblocked_player_damage.saturating_sub(dmg_prevented.max(1));
        }

        // Phase 3: Favorable free kills (blocker survives & attacker dies) and value trades.
        for (atk_id, _) in &incoming {
            if blocked_attackers.contains(atk_id) {
                continue;
            }
            let attacker = &self.creatures[atk_id];
            let needed = if attacker.has(Keyword::Menace) { 2 } else { 1 };
            let eligible = eligible_blockers_for(
                attacker,
                defender_seat,
                &self.creatures,
                &available_blockers,
            );
            if eligible.len() < needed {
                continue;
            }

            if needed == 1 {
                // Prefer free kill (blocker survives AND kills attacker), then pure favorable trade.
                let free_kill = eligible
                    .iter()
                    .filter(|b| {
                        blocker_kills_attacker(b, attacker) && blocker_survives(b, attacker)
                    })
                    .min_by_key(|b| (b.mana_value, b.effective_power(), &b.id));

                let chosen = if let Some(b) = free_kill {
                    Some(vec![b.id.clone()])
                } else {
                    // Favorable trade: kills attacker, and attacker is worth >= blocker.
                    let trade = eligible
                        .iter()
                        .filter(|b| {
                            blocker_kills_attacker(b, attacker)
                                && (attacker.mana_value >= b.mana_value
                                    && (attacker.mana_value > b.mana_value
                                        || attacker.effective_power() >= b.effective_power()))
                        })
                        .min_by_key(|b| (b.mana_value, b.effective_power(), &b.id));
                    trade.map(|b| vec![b.id.clone()])
                };

                if let Some(group) = chosen {
                    apply_block_group(
                        atk_id,
                        group,
                        &mut self.blockers,
                        &mut available_blockers,
                        &mut assigned_pairs,
                    );
                    blocked_attackers.insert(atk_id.clone());
                }
            } else {
                // Menace pair: look for two cheapest blockers that combine to kill attacker
                // for equal/better total mana value.
                let mut sorted = eligible;
                sorted.sort_by_key(|b| (b.mana_value, b.effective_power(), b.id.clone()));
                if sorted.len() >= 2 {
                    let b1 = sorted[0];
                    let b2 = sorted[1];
                    let combined_kills = b1.has(Keyword::Deathtouch)
                        || b2.has(Keyword::Deathtouch)
                        || i64::from(b1.effective_power().saturating_add(b2.effective_power()))
                            >= i64::from(attacker.toughness);
                    let worth_it = combined_kills
                        && !attacker.has(Keyword::Indestructible)
                        && (attacker.mana_value >= b1.mana_value.saturating_add(b2.mana_value));
                    if worth_it {
                        apply_block_group(
                            atk_id,
                            vec![b1.id.clone(), b2.id.clone()],
                            &mut self.blockers,
                            &mut available_blockers,
                            &mut assigned_pairs,
                        );
                        blocked_attackers.insert(atk_id.clone());
                    }
                }
            }
        }

        assigned_pairs.sort();
        assigned_pairs
    }

    /// Computes the full pre-confirm combat prediction, badges, illegal warnings,
    /// Bezier arrows, and deterministic FNV-1a digest.
    #[must_use]
    pub fn predict_combat_outcomes(&self) -> CombatPrediction {
        predict_combat_outcomes(
            &self.creatures,
            &self.defenders,
            &self.planeswalkers,
            &self.attackers,
            &self.blockers,
        )
    }

    /// Returns the deterministic quadratic Bezier combat arrows for the current state.
    #[must_use]
    pub fn arrows(&self) -> Vec<CombatArrowDescriptor> {
        self.predict_combat_outcomes().arrows
    }
}

fn potential_damage(attacker: &CombatCreature) -> u32 {
    let strikes = if attacker.has(Keyword::DoubleStrike) {
        2
    } else {
        1
    };
    attacker.effective_power().saturating_mul(strikes)
}

fn eligible_blockers_for<'a>(
    attacker: &CombatCreature,
    defending_seat: SeatId,
    creatures: &'a BTreeMap<String, CombatCreature>,
    available: &BTreeSet<String>,
) -> Vec<&'a CombatCreature> {
    available
        .iter()
        .filter_map(|bid| creatures.get(bid))
        .filter(|b| b.can_individually_block(attacker, defending_seat).is_none())
        .collect()
}

fn blocker_kills_attacker(blocker: &CombatCreature, attacker: &CombatCreature) -> bool {
    if attacker.has(Keyword::Indestructible) {
        return false;
    }
    let dmg = potential_damage(blocker);
    if dmg == 0 {
        return false;
    }
    if blocker.has(Keyword::Deathtouch) {
        return true;
    }
    (attacker.marked_damage.saturating_add(dmg)) as i32 >= attacker.toughness
}

fn blocker_survives(blocker: &CombatCreature, attacker: &CombatCreature) -> bool {
    if blocker.has(Keyword::Indestructible) {
        return true;
    }
    // First-strike blocker killing a non-first-strike attacker takes zero counter-damage.
    if blocker.has(Keyword::FirstStrike)
        && !attacker.strikes_first()
        && blocker_kills_attacker(blocker, attacker)
    {
        return true;
    }
    let incoming = potential_damage(attacker);
    if incoming == 0 {
        return true;
    }
    if attacker.has(Keyword::Deathtouch) {
        return false;
    }
    i64::from(blocker.marked_damage.saturating_add(incoming)) < i64::from(blocker.toughness)
}

fn pick_best_emergency_group(
    attacker: &CombatCreature,
    defending_seat: SeatId,
    creatures: &BTreeMap<String, CombatCreature>,
    available: &BTreeSet<String>,
) -> Option<Vec<String>> {
    let needed = if attacker.has(Keyword::Menace) { 2 } else { 1 };
    let mut eligible = eligible_blockers_for(attacker, defending_seat, creatures, available);
    if eligible.len() < needed {
        return None;
    }
    // Prefer surviving blockers first, then cheapest mana value, then deterministic ID.
    eligible.sort_by_key(|b| {
        let survives = blocker_survives(b, attacker);
        let kills = blocker_kills_attacker(b, attacker);
        (
            !survives,
            !kills,
            b.mana_value,
            b.effective_power(),
            b.id.clone(),
        )
    });
    Some(
        eligible
            .into_iter()
            .take(needed)
            .map(|b| b.id.clone())
            .collect(),
    )
}

fn apply_block_group(
    attacker_id: &str,
    group: Vec<String>,
    blockers: &mut BTreeMap<String, Vec<String>>,
    available: &mut BTreeSet<String>,
    assigned_pairs: &mut Vec<(String, String)>,
) {
    for bid in &group {
        available.remove(bid);
        assigned_pairs.push((bid.clone(), attacker_id.to_owned()));
    }
    blockers.insert(attacker_id.to_owned(), group);
}
