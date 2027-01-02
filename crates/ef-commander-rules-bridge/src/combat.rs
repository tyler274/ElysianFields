//! CR 508-510 multi-blocker combat resolution, extended keywords, and attachment tracking.
//!
//! Covers:
//! - Full keyword set: flying, reach, menace, trample, deathtouch, first strike,
//!   double strike, lifelink, vigilance, haste, defender, indestructible, hexproof, ward(N)
//! - Attacker & blocker legality checks (CR 508.1, CR 509.1)
//! - Multi-blocker damage assignment ordering with lethal damage & trample spillover (CR 510.1c)
//! - First-strike & double-strike two-substep combat damage (CR 510.4, CR 702.4)
//! - Indestructible surviving lethal damage while deathtouch still counts as 1 lethal for assignment
//! - Per-commander 21-combat-damage accumulation (CR 903.10a)
//! - Combat damage player-hit list for Monarch (CR 724.2) & Initiative (CR 725.2) transfer

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{CommanderTracker, ObjectId, PlayerId, TapState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Extended keyword abilities supported by the Commander rules bridge (CR 702).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatKeyword {
    /// CR 702.9: only blockable by flying or reach.
    Flying,
    /// CR 702.17: can block creatures with flying.
    Reach,
    /// CR 702.111: must be blocked by two or more creatures.
    Menace,
    /// CR 702.19: excess damage over lethal tramples onto defending player.
    Trample,
    /// CR 702.2: any nonzero damage dealt to a creature is lethal.
    Deathtouch,
    /// CR 702.7: deals combat damage in the first-strike sub-step.
    FirstStrike,
    /// CR 702.4: deals combat damage in both first-strike and regular sub-steps.
    DoubleStrike,
    /// CR 702.15: damage dealt gains its controller that much life.
    Lifelink,
    /// CR 702.20: attacking does not tap this creature.
    Vigilance,
    /// CR 702.10: ignores summoning sickness.
    Haste,
    /// CR 702.3: cannot attack.
    Defender,
    /// CR 702.12: cannot be destroyed by lethal damage or "destroy" effects.
    Indestructible,
    /// CR 702.11: cannot be the target of spells or abilities controlled by opponents.
    Hexproof,
    /// CR 702.21: opponent targeting this must pay `cost` generic mana or the spell/ability is countered.
    Ward(u32),
}

/// Snapshot of a creature participating in combat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatureCombatSnapshot {
    /// Object ID of the creature.
    pub object_id: ObjectId,
    /// Current controller.
    pub controller: PlayerId,
    /// Effective power (including equipment/aura bonuses).
    pub power: i32,
    /// Effective toughness (including equipment/aura bonuses).
    pub toughness: i32,
    /// Damage already marked this turn.
    pub marked_damage: u32,
    /// Current tap orientation.
    pub tapped: TapState,
    /// Whether summoning sickness prevents attacking without haste.
    pub summoning_sick: bool,
    /// Whether this creature is a commander (CR 903.3 / 903.10a).
    pub is_commander: bool,
    /// Active combat and targeting keywords.
    pub keywords: BTreeSet<CombatKeyword>,
}

impl CreatureCombatSnapshot {
    /// Returns `true` if the creature has `keyword`.
    #[must_use]
    pub fn has(&self, keyword: CombatKeyword) -> bool {
        self.keywords.contains(&keyword)
    }

    /// Returns the highest Ward generic tax on this creature, if any.
    #[must_use]
    pub fn ward_cost(&self) -> Option<u32> {
        self.keywords
            .iter()
            .filter_map(|k| match k {
                CombatKeyword::Ward(n) => Some(*n),
                _ => None,
            })
            .max()
    }

    /// Returns `true` if the creature deals damage in the first-strike sub-step.
    #[must_use]
    pub fn strikes_first(&self) -> bool {
        self.has(CombatKeyword::FirstStrike) || self.has(CombatKeyword::DoubleStrike)
    }

    /// Returns `true` if the creature deals damage in the regular sub-step.
    #[must_use]
    pub fn strikes_regular(&self) -> bool {
        !self.has(CombatKeyword::FirstStrike) || self.has(CombatKeyword::DoubleStrike)
    }
}

/// Attacker declaration (CR 508.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AttackerDecl {
    /// Attacking creature.
    pub attacker: ObjectId,
    /// Defending player.
    pub defender: PlayerId,
}

/// Multi-blocker assignment for a single attacker with explicit damage assignment order (CR 509.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerOrder {
    /// Attacking creature being blocked.
    pub attacker: ObjectId,
    /// Ordered list of blocking creatures (attacker deals lethal damage to index 0 first, etc.).
    pub ordered_blockers: Vec<ObjectId>,
}

/// Combat legality errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CombatRuleError {
    /// Declared attacker is unknown or not a creature.
    #[error("unknown attacker {0}")]
    UnknownAttacker(ObjectId),
    /// Active player does not control attacker.
    #[error("player {actual} does not control attacker {attacker}")]
    AttackerNotControlled {
        /// Attacker ID.
        attacker: ObjectId,
        /// Acting player.
        actual: PlayerId,
    },
    /// Invalid defending opponent.
    #[error("invalid defending player {0}")]
    InvalidDefender(PlayerId),
    /// Attacker has defender.
    #[error("creature {0} has defender and cannot attack")]
    HasDefender(ObjectId),
    /// Attacker is summoning sick without haste.
    #[error("creature {0} has summoning sickness")]
    SummoningSick(ObjectId),
    /// Attacker or blocker is tapped.
    #[error("creature {0} is already tapped")]
    Tapped(ObjectId),
    /// Duplicate attacker declaration.
    #[error("attacker {0} declared more than once")]
    DuplicateAttacker(ObjectId),
    /// Unknown blocker.
    #[error("unknown blocker {0}")]
    UnknownBlocker(ObjectId),
    /// Defending player does not control blocker.
    #[error("player {actual} does not control blocker {blocker}")]
    BlockerNotControlled {
        /// Blocker ID.
        blocker: ObjectId,
        /// Acting player.
        actual: PlayerId,
    },
    /// Blocker assigned to multiple attackers.
    #[error("blocker {0} assigned to multiple attackers")]
    DuplicateBlocker(ObjectId),
    /// Ground creature attempting to block flyer.
    #[error("blocker {blocker} cannot block flying attacker {attacker}")]
    FlyingEvasion {
        /// Flying attacker.
        attacker: ObjectId,
        /// Non-flying, non-reach blocker.
        blocker: ObjectId,
    },
    /// Single blocker assigned to menace attacker.
    #[error("menace attacker {attacker} requires at least 2 blockers")]
    MenaceEvasion {
        /// Menace attacker.
        attacker: ObjectId,
    },
}

/// Player combat damage hit record for Monarch, Initiative, and triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCombatHit {
    /// Attacking creature.
    pub source: ObjectId,
    /// Attacking player.
    pub attacker_controller: PlayerId,
    /// Damaged defending player.
    pub defender: PlayerId,
    /// Total combat damage dealt in this sub-step.
    pub amount: u32,
    /// Whether the source is a commander.
    pub is_commander: bool,
}

/// Detailed result of resolving combat damage across first-strike and regular sub-steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MultiBlockerCombatResult {
    /// Attackers that tap on declaration (non-vigilance).
    pub attackers_to_tap: Vec<ObjectId>,
    /// Creatures destroyed by lethal or deathtouch combat damage (excludes indestructible).
    pub destroyed_creatures: Vec<ObjectId>,
    /// Damage marked on surviving creatures (added to permanent marked_damage).
    pub creature_damage_totals: BTreeMap<ObjectId, u32>,
    /// Total life lost per defending player.
    pub player_life_lost: BTreeMap<PlayerId, u32>,
    /// Total life gained per player via lifelink.
    pub player_life_gained: BTreeMap<PlayerId, u32>,
    /// All individual combat damage hits dealt to players (for Monarch/Initiative transfer).
    pub player_hits: Vec<PlayerCombatHit>,
    /// Whether a first-strike damage sub-step occurred.
    pub used_first_strike_step: bool,
}

/// Validates attacker declarations against CR 508.1 rules.
pub fn validate_attackers(
    active_player: PlayerId,
    attackers: &[AttackerDecl],
    creatures: &BTreeMap<ObjectId, CreatureCombatSnapshot>,
    valid_defenders: &BTreeSet<PlayerId>,
) -> Result<(), CombatRuleError> {
    let mut seen = BTreeSet::new();
    for decl in attackers {
        if !seen.insert(decl.attacker) {
            return Err(CombatRuleError::DuplicateAttacker(decl.attacker));
        }
        if decl.defender == active_player || !valid_defenders.contains(&decl.defender) {
            return Err(CombatRuleError::InvalidDefender(decl.defender));
        }
        let creature = creatures
            .get(&decl.attacker)
            .ok_or(CombatRuleError::UnknownAttacker(decl.attacker))?;
        if creature.controller != active_player {
            return Err(CombatRuleError::AttackerNotControlled {
                attacker: decl.attacker,
                actual: active_player,
            });
        }
        if creature.tapped == TapState::Tapped {
            return Err(CombatRuleError::Tapped(decl.attacker));
        }
        if creature.has(CombatKeyword::Defender) {
            return Err(CombatRuleError::HasDefender(decl.attacker));
        }
        if creature.summoning_sick && !creature.has(CombatKeyword::Haste) {
            return Err(CombatRuleError::SummoningSick(decl.attacker));
        }
    }
    Ok(())
}

/// Validates multi-blocker assignments against CR 509.1, flying/reach, and menace rules.
pub fn validate_blocker_orders(
    attackers: &[AttackerDecl],
    orders: &[BlockerOrder],
    creatures: &BTreeMap<ObjectId, CreatureCombatSnapshot>,
) -> Result<(), CombatRuleError> {
    let target_defender: BTreeMap<ObjectId, PlayerId> =
        attackers.iter().map(|d| (d.attacker, d.defender)).collect();
    let mut seen_attackers = BTreeSet::new();
    let mut seen_blockers = BTreeSet::new();

    for order in orders {
        if !seen_attackers.insert(order.attacker) {
            return Err(CombatRuleError::DuplicateAttacker(order.attacker));
        }
        let Some(&defender) = target_defender.get(&order.attacker) else {
            return Err(CombatRuleError::UnknownAttacker(order.attacker));
        };
        let attacker = creatures
            .get(&order.attacker)
            .ok_or(CombatRuleError::UnknownAttacker(order.attacker))?;
        if order.ordered_blockers.is_empty() {
            continue;
        }
        if attacker.has(CombatKeyword::Menace) && order.ordered_blockers.len() == 1 {
            return Err(CombatRuleError::MenaceEvasion {
                attacker: order.attacker,
            });
        }
        for &blocker_id in &order.ordered_blockers {
            if !seen_blockers.insert(blocker_id) {
                return Err(CombatRuleError::DuplicateBlocker(blocker_id));
            }
            let blocker = creatures
                .get(&blocker_id)
                .ok_or(CombatRuleError::UnknownBlocker(blocker_id))?;
            if blocker.controller != defender {
                return Err(CombatRuleError::BlockerNotControlled {
                    blocker: blocker_id,
                    actual: defender,
                });
            }
            if blocker.tapped == TapState::Tapped {
                return Err(CombatRuleError::Tapped(blocker_id));
            }
            if attacker.has(CombatKeyword::Flying)
                && !blocker.has(CombatKeyword::Flying)
                && !blocker.has(CombatKeyword::Reach)
            {
                return Err(CombatRuleError::FlyingEvasion {
                    attacker: order.attacker,
                    blocker: blocker_id,
                });
            }
        }
    }
    Ok(())
}

/// Resolves CR 510 combat damage including double strike, deathtouch+trample multi-blocker
/// lethal assignment ordering, lifelink, indestructible, and CR 903.10a commander damage.
pub fn resolve_multi_blocker_combat(
    attackers: &[AttackerDecl],
    blocker_orders: &[BlockerOrder],
    creatures: &mut BTreeMap<ObjectId, CreatureCombatSnapshot>,
    commander_tracker: &mut CommanderTracker,
) -> MultiBlockerCombatResult {
    let mut result = MultiBlockerCombatResult::default();

    for decl in attackers {
        if let Some(c) = creatures.get(&decl.attacker)
            && !c.has(CombatKeyword::Vigilance)
        {
            result.attackers_to_tap.push(decl.attacker);
        }
    }

    let order_map: BTreeMap<ObjectId, Vec<ObjectId>> = blocker_orders
        .iter()
        .map(|o| (o.attacker, o.ordered_blockers.clone()))
        .collect();

    let participating: BTreeSet<ObjectId> = attackers
        .iter()
        .map(|d| d.attacker)
        .chain(
            blocker_orders
                .iter()
                .flat_map(|o| o.ordered_blockers.iter().copied()),
        )
        .collect();

    let any_first_strike = participating
        .iter()
        .any(|id| creatures.get(id).is_some_and(|c| c.strikes_first()));

    let mut deathtouch_damaged: BTreeSet<ObjectId> = BTreeSet::new();
    let mut dead_set: BTreeSet<ObjectId> = BTreeSet::new();

    if any_first_strike {
        result.used_first_strike_step = true;
        run_substep(
            true,
            attackers,
            &order_map,
            creatures,
            commander_tracker,
            &mut deathtouch_damaged,
            &dead_set,
            &mut result,
        );
        collect_destroyed(
            &participating,
            creatures,
            &deathtouch_damaged,
            &mut dead_set,
        );
    }

    run_substep(
        false,
        attackers,
        &order_map,
        creatures,
        commander_tracker,
        &mut deathtouch_damaged,
        &dead_set,
        &mut result,
    );
    collect_destroyed(
        &participating,
        creatures,
        &deathtouch_damaged,
        &mut dead_set,
    );

    result.destroyed_creatures = dead_set.into_iter().collect();
    result
}

#[allow(clippy::too_many_arguments)]
fn run_substep(
    is_first_strike_step: bool,
    attackers: &[AttackerDecl],
    order_map: &BTreeMap<ObjectId, Vec<ObjectId>>,
    creatures: &mut BTreeMap<ObjectId, CreatureCombatSnapshot>,
    commander_tracker: &mut CommanderTracker,
    deathtouch_damaged: &mut BTreeSet<ObjectId>,
    already_dead: &BTreeSet<ObjectId>,
    result: &mut MultiBlockerCombatResult,
) {
    let mut creature_hits: Vec<(ObjectId, u32, bool, PlayerId, bool)> = Vec::new();
    let mut player_hits: Vec<PlayerCombatHit> = Vec::new();
    let mut lifelink_gains: Vec<(PlayerId, u32)> = Vec::new();

    // Attackers assign damage in declared blocker order.
    for decl in attackers {
        if already_dead.contains(&decl.attacker) {
            continue;
        }
        let Some(attacker) = creatures.get(&decl.attacker) else {
            continue;
        };
        let strikes = if is_first_strike_step {
            attacker.strikes_first()
        } else {
            attacker.strikes_regular()
        };
        if !strikes {
            continue;
        }
        let mut remaining = pos_power(attacker.power);
        if remaining == 0 {
            continue;
        }

        let deathtouch = attacker.has(CombatKeyword::Deathtouch);
        let trample = attacker.has(CombatKeyword::Trample);
        let lifelink = attacker.has(CombatKeyword::Lifelink);
        let controller = attacker.controller;
        let is_commander = attacker.is_commander;

        let blocked_list = order_map.get(&decl.attacker);
        match blocked_list {
            None => {
                player_hits.push(PlayerCombatHit {
                    source: decl.attacker,
                    attacker_controller: controller,
                    defender: decl.defender,
                    amount: remaining,
                    is_commander,
                });
                if lifelink {
                    lifelink_gains.push((controller, remaining));
                }
            }
            Some(list) if list.is_empty() => {
                player_hits.push(PlayerCombatHit {
                    source: decl.attacker,
                    attacker_controller: controller,
                    defender: decl.defender,
                    amount: remaining,
                    is_commander,
                });
                if lifelink {
                    lifelink_gains.push((controller, remaining));
                }
            }
            Some(list) => {
                let living: Vec<ObjectId> = list
                    .iter()
                    .copied()
                    .filter(|id| !already_dead.contains(id) && creatures.contains_key(id))
                    .collect();

                if living.is_empty() {
                    if trample {
                        player_hits.push(PlayerCombatHit {
                            source: decl.attacker,
                            attacker_controller: controller,
                            defender: decl.defender,
                            amount: remaining,
                            is_commander,
                        });
                        if lifelink {
                            lifelink_gains.push((controller, remaining));
                        }
                    }
                    continue;
                }

                for (idx, &blocker_id) in living.iter().enumerate() {
                    if remaining == 0 {
                        break;
                    }
                    let Some(blocker) = creatures.get(&blocker_id) else {
                        continue;
                    };
                    // CR 702.2c / CR 702.19b: deathtouch assigns 1 as lethal even vs indestructible,
                    // unless the blocker already has lethal damage or 0 toughness.
                    let tough = u32::try_from(blocker.toughness.max(0)).unwrap_or(0);
                    let rem_tough = tough.saturating_sub(blocker.marked_damage);
                    let lethal = if deathtouch_damaged.contains(&blocker_id) || rem_tough == 0 {
                        0
                    } else if deathtouch {
                        1
                    } else {
                        rem_tough
                    };

                    let is_last = idx + 1 == living.len();
                    let assigned = if is_last && !trample {
                        remaining
                    } else {
                        remaining.min(lethal)
                    };

                    if assigned > 0 {
                        creature_hits
                            .push((blocker_id, assigned, deathtouch, controller, lifelink));
                        remaining = remaining.saturating_sub(assigned);
                    }
                }

                if remaining > 0 && trample {
                    player_hits.push(PlayerCombatHit {
                        source: decl.attacker,
                        attacker_controller: controller,
                        defender: decl.defender,
                        amount: remaining,
                        is_commander,
                    });
                    if lifelink {
                        lifelink_gains.push((controller, remaining));
                    }
                }
            }
        }
    }

    // Living blockers deal combat damage back to the attacker they blocked.
    for (&attacker_id, blockers) in order_map {
        if already_dead.contains(&attacker_id) || !creatures.contains_key(&attacker_id) {
            continue;
        }
        for &blocker_id in blockers {
            if already_dead.contains(&blocker_id) {
                continue;
            }
            let Some(blocker) = creatures.get(&blocker_id) else {
                continue;
            };
            let strikes = if is_first_strike_step {
                blocker.strikes_first()
            } else {
                blocker.strikes_regular()
            };
            if !strikes {
                continue;
            }
            let dmg = pos_power(blocker.power);
            if dmg == 0 {
                continue;
            }
            creature_hits.push((
                attacker_id,
                dmg,
                blocker.has(CombatKeyword::Deathtouch),
                blocker.controller,
                blocker.has(CombatKeyword::Lifelink),
            ));
        }
    }

    // Apply creature damage simultaneously.
    for (target, amount, deathtouch, src_controller, lifelink) in creature_hits {
        if let Some(c) = creatures.get_mut(&target) {
            c.marked_damage = c.marked_damage.saturating_add(amount);
        }
        let total = result.creature_damage_totals.entry(target).or_insert(0);
        *total = total.saturating_add(amount);
        if deathtouch && amount > 0 {
            let _ = deathtouch_damaged.insert(target);
        }
        if lifelink && amount > 0 {
            lifelink_gains.push((src_controller, amount));
        }
    }

    // Apply player damage simultaneously and record commander damage (CR 903.10a).
    for hit in player_hits {
        let loss = result.player_life_lost.entry(hit.defender).or_insert(0);
        *loss = loss.saturating_add(hit.amount);
        if hit.is_commander {
            let _ = commander_tracker.record_commander_combat_damage(
                hit.defender,
                hit.source,
                hit.amount,
            );
        }
        result.player_hits.push(hit);
    }

    // Apply lifelink gains.
    for (player, amount) in lifelink_gains {
        let gain = result.player_life_gained.entry(player).or_insert(0);
        *gain = gain.saturating_add(amount);
    }
}

fn collect_destroyed(
    participating: &BTreeSet<ObjectId>,
    creatures: &BTreeMap<ObjectId, CreatureCombatSnapshot>,
    deathtouch_damaged: &BTreeSet<ObjectId>,
    dead_set: &mut BTreeSet<ObjectId>,
) {
    for &id in participating {
        let Some(c) = creatures.get(&id) else {
            continue;
        };
        if c.toughness <= 0 {
            let _ = dead_set.insert(id);
            continue;
        }
        if c.has(CombatKeyword::Indestructible) {
            continue;
        }
        if deathtouch_damaged.contains(&id) {
            let _ = dead_set.insert(id);
            continue;
        }
        let tough = u32::try_from(c.toughness).unwrap_or(u32::MAX);
        if c.marked_damage >= tough {
            let _ = dead_set.insert(id);
        }
    }
}

fn pos_power(power: i32) -> u32 {
    if power <= 0 {
        0
    } else {
        u32::try_from(power).unwrap_or(u32::MAX)
    }
}
