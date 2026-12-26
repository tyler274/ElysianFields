//! Combat keywords, attacker/blocker validation, and damage resolution (CR 508–510, CR 702).
//!
//! Covers flying, reach, first strike, trample, deathtouch, lifelink, vigilance,
//! haste, defender, and menace, and records commander combat damage automatically
//! through [`CommanderTracker`] (CR 903.10a).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::CommanderTracker;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{PlayerState, TapState};

/// Keyword abilities supported directly by the headless combat engine (CR 702).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywordAbility {
    /// Can only be blocked by creatures with flying or reach (CR 702.9).
    Flying,
    /// Can block creatures with flying (CR 702.17).
    Reach,
    /// Deals combat damage in the first-strike sub-step (CR 702.7).
    FirstStrike,
    /// Excess lethal damage to blockers spills over to the defending player (CR 702.19).
    Trample,
    /// Any nonzero damage dealt to a creature is lethal (CR 702.2).
    Deathtouch,
    /// Damage dealt also causes its controller to gain that much life (CR 702.15).
    Lifelink,
    /// Attacking does not cause this creature to tap (CR 702.20).
    Vigilance,
    /// Ignores summoning sickness when attacking or activating tap abilities (CR 702.10).
    Haste,
    /// Cannot attack (CR 702.3).
    Defender,
    /// Cannot be blocked except by two or more creatures (CR 702.111).
    Menace,
}

/// Tracks whether a creature is affected by summoning sickness (CR 302.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SummoningSickness {
    /// Creature has not been continuously controlled since its controller's turn began.
    Sick,
    /// Creature may attack and activate tap abilities normally.
    #[default]
    Ready,
}

/// Indicates whether a permanent is a designated commander (CR 903.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CommanderStatus {
    /// Non-commander permanent.
    #[default]
    Standard,
    /// Designated commander whose combat damage tracks toward 21 (CR 903.10a).
    Commander,
}

/// Snapshot of a creature participating in combat validation or damage resolution.
///
/// Callers must only populate combat maps with creature permanents (non-creatures
/// such as lands or non-creature artifacts may not attack or block per CR 508.1a / CR 509.1a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatCreature {
    /// Unique object identifier of the creature.
    pub object_id: ObjectId,
    /// Current controller of the creature.
    pub controller: PlayerId,
    /// Effective power.
    pub power: i32,
    /// Effective toughness.
    pub toughness: i32,
    /// Damage already marked on the creature this turn.
    pub marked_damage: u32,
    /// Current tapped or untapped state.
    pub tapped_state: TapState,
    /// Summoning sickness state (CR 302.6).
    pub summoning_sickness: SummoningSickness,
    /// Whether this creature counts as a commander (CR 903.3).
    pub commander_status: CommanderStatus,
    /// Active keyword abilities on this creature.
    pub keywords: BTreeSet<KeywordAbility>,
}

impl CombatCreature {
    /// Returns `true` if the creature currently has `keyword`.
    #[must_use]
    pub fn has_keyword(&self, keyword: KeywordAbility) -> bool {
        self.keywords.contains(&keyword)
    }

    /// Returns `true` if the creature is currently a commander.
    #[must_use]
    pub const fn is_commander(&self) -> bool {
        matches!(self.commander_status, CommanderStatus::Commander)
    }
}

/// Declares a single creature attacking a defending player (CR 508.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AttackerDeclaration {
    /// Attacking creature object ID.
    pub attacker: ObjectId,
    /// Defending player being attacked.
    pub defender: PlayerId,
}

/// Declares a single creature blocking an attacking creature (CR 509.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlockerDeclaration {
    /// Blocking creature object ID.
    pub blocker: ObjectId,
    /// Attacking creature being blocked.
    pub attacker: ObjectId,
}

/// Combat damage sub-step (CR 510.4, CR 702.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatDamageStep {
    /// First-strike damage sub-step.
    FirstStrike,
    /// Regular combat damage sub-step.
    Regular,
}

/// Errors produced during attacker declaration validation (CR 508.1).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AttackValidationError {
    /// Declared attacker does not exist on the battlefield.
    #[error("attacker {0} is not on the battlefield")]
    UnknownAttacker(ObjectId),
    /// Active player does not control the declared attacker.
    #[error("player {actual} does not control attacker {attacker} (controlled by {expected})")]
    NotController {
        /// Attacker object ID.
        attacker: ObjectId,
        /// Actual controller.
        expected: PlayerId,
        /// Player attempting to declare the attack.
        actual: PlayerId,
    },
    /// Creature has summoning sickness and lacks haste.
    #[error("creature {0} has summoning sickness and cannot attack without haste")]
    SummoningSickness(ObjectId),
    /// Creature has defender and cannot attack.
    #[error("creature {0} has defender and cannot attack")]
    HasDefender(ObjectId),
    /// Creature is already tapped and cannot attack.
    #[error("creature {0} is already tapped and cannot attack")]
    AlreadyTapped(ObjectId),
    /// Same creature was declared more than once.
    #[error("creature {0} was declared as an attacker multiple times")]
    DuplicateAttacker(ObjectId),
    /// Defending player is invalid (not an active opponent).
    #[error("player {0} is not a valid defending opponent")]
    InvalidDefender(PlayerId),
}

/// Errors produced during blocker declaration validation (CR 509.1).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlockValidationError {
    /// Declared blocker does not exist on the battlefield.
    #[error("blocker {0} is not on the battlefield")]
    UnknownBlocker(ObjectId),
    /// Target attacker is not declared attacking the defending player.
    #[error("attacker {0} is not declared attacking this defender")]
    UnknownAttacker(ObjectId),
    /// Defending player does not control the declared blocker.
    #[error("player {actual} does not control blocker {blocker} (controlled by {expected})")]
    NotController {
        /// Blocker object ID.
        blocker: ObjectId,
        /// Actual controller.
        expected: PlayerId,
        /// Player attempting to declare the block.
        actual: PlayerId,
    },
    /// Blocker is already tapped.
    #[error("creature {0} is tapped and cannot block")]
    AlreadyTapped(ObjectId),
    /// Same blocker was declared more than once.
    #[error("creature {0} was declared as a blocker multiple times")]
    DuplicateBlocker(ObjectId),
    /// Non-flying, non-reach creature tried to block a flyer.
    #[error("blocker {blocker} cannot block flying attacker {attacker}")]
    FlyingCannotBeBlocked {
        /// Flying attacker.
        attacker: ObjectId,
        /// Ineligible blocker.
        blocker: ObjectId,
    },
    /// Menace attacker was assigned exactly one blocker.
    #[error("menace attacker {attacker} requires at least 2 blockers, got {blocker_count}")]
    MenaceRequiresTwoBlockers {
        /// Menace attacker.
        attacker: ObjectId,
        /// Number of assigned blockers.
        blocker_count: usize,
    },
}

/// Structured event recorded during combat damage resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatDamageEvent {
    /// Combat damage dealt to a creature.
    DealtToCreature {
        /// Damage source object ID.
        source: ObjectId,
        /// Damaged creature object ID.
        target: ObjectId,
        /// Amount of damage dealt.
        amount: u32,
        /// Whether the source had deathtouch.
        deathtouch: bool,
        /// Combat damage sub-step.
        step: CombatDamageStep,
    },
    /// Combat damage dealt directly to a player.
    DealtToPlayer {
        /// Damage source object ID.
        source: ObjectId,
        /// Damaged player.
        target: PlayerId,
        /// Amount of damage dealt.
        amount: u32,
        /// Whether this damage counted as commander damage.
        commander_status: CommanderStatus,
        /// Combat damage sub-step.
        step: CombatDamageStep,
    },
    /// Life gained from lifelink damage.
    LifeGained {
        /// Player gaining life.
        player: PlayerId,
        /// Lifelink source object ID.
        source: ObjectId,
        /// Amount of life gained.
        amount: u32,
        /// Combat damage sub-step.
        step: CombatDamageStep,
    },
}

/// Outcome summary produced by [`resolve_combat_damage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CombatResolutionSummary {
    /// Chronological damage and lifelink events.
    pub events: Vec<CombatDamageEvent>,
    /// Creatures marked with lethal damage or deathtouch damage (or <= 0 toughness).
    pub creatures_to_destroy: Vec<ObjectId>,
    /// Attacking creatures that tap on declaration (non-vigilance).
    pub attacker_tapped_ids: Vec<ObjectId>,
    /// Whether a first-strike damage sub-step occurred.
    pub used_first_strike_step: bool,
}

/// Validates attacker declarations against CR 508.1, summoning sickness, defender, and tap state.
///
/// `creatures` must contain only creature permanents (CR 508.1a); non-creatures are rejected
/// with [`AttackValidationError::UnknownAttacker`].
pub fn validate_attackers(
    active_player: PlayerId,
    declarations: &[AttackerDeclaration],
    creatures: &BTreeMap<ObjectId, CombatCreature>,
    valid_defenders: &BTreeSet<PlayerId>,
) -> Result<(), AttackValidationError> {
    let mut seen = BTreeSet::new();
    for decl in declarations {
        if !seen.insert(decl.attacker) {
            return Err(AttackValidationError::DuplicateAttacker(decl.attacker));
        }
        if decl.defender == active_player || !valid_defenders.contains(&decl.defender) {
            return Err(AttackValidationError::InvalidDefender(decl.defender));
        }
        let creature = creatures
            .get(&decl.attacker)
            .ok_or(AttackValidationError::UnknownAttacker(decl.attacker))?;
        if creature.controller != active_player {
            return Err(AttackValidationError::NotController {
                attacker: decl.attacker,
                expected: creature.controller,
                actual: active_player,
            });
        }
        if creature.tapped_state == TapState::Tapped {
            return Err(AttackValidationError::AlreadyTapped(decl.attacker));
        }
        if creature.has_keyword(KeywordAbility::Defender) {
            return Err(AttackValidationError::HasDefender(decl.attacker));
        }
        if creature.summoning_sickness == SummoningSickness::Sick
            && !creature.has_keyword(KeywordAbility::Haste)
        {
            return Err(AttackValidationError::SummoningSickness(decl.attacker));
        }
    }
    Ok(())
}

/// Validates blocker declarations against CR 509.1, flying/reach, menace, controller, and tap state.
///
/// `creatures` must contain only creature permanents (CR 509.1a); non-creatures are rejected
/// with [`BlockValidationError::UnknownBlocker`].
pub fn validate_blockers(
    defending_player: PlayerId,
    attackers: &[AttackerDeclaration],
    declarations: &[BlockerDeclaration],
    creatures: &BTreeMap<ObjectId, CombatCreature>,
) -> Result<(), BlockValidationError> {
    let attacker_targets: BTreeMap<ObjectId, PlayerId> = attackers
        .iter()
        .map(|decl| (decl.attacker, decl.defender))
        .collect();
    let mut seen_blockers = BTreeSet::new();
    let mut blocker_counts: BTreeMap<ObjectId, usize> = BTreeMap::new();

    for decl in declarations {
        if !seen_blockers.insert(decl.blocker) {
            return Err(BlockValidationError::DuplicateBlocker(decl.blocker));
        }
        let Some(&target_defender) = attacker_targets.get(&decl.attacker) else {
            return Err(BlockValidationError::UnknownAttacker(decl.attacker));
        };
        if target_defender != defending_player {
            return Err(BlockValidationError::UnknownAttacker(decl.attacker));
        }
        let blocker = creatures
            .get(&decl.blocker)
            .ok_or(BlockValidationError::UnknownBlocker(decl.blocker))?;
        if blocker.controller != defending_player {
            return Err(BlockValidationError::NotController {
                blocker: decl.blocker,
                expected: blocker.controller,
                actual: defending_player,
            });
        }
        if blocker.tapped_state == TapState::Tapped {
            return Err(BlockValidationError::AlreadyTapped(decl.blocker));
        }
        let attacker = creatures
            .get(&decl.attacker)
            .ok_or(BlockValidationError::UnknownAttacker(decl.attacker))?;
        if attacker.has_keyword(KeywordAbility::Flying)
            && !blocker.has_keyword(KeywordAbility::Flying)
            && !blocker.has_keyword(KeywordAbility::Reach)
        {
            return Err(BlockValidationError::FlyingCannotBeBlocked {
                attacker: decl.attacker,
                blocker: decl.blocker,
            });
        }
        let count = blocker_counts.entry(decl.attacker).or_insert(0);
        *count = count.saturating_add(1);
    }

    for (attacker_id, count) in blocker_counts {
        if let Some(attacker) = creatures.get(&attacker_id)
            && attacker.has_keyword(KeywordAbility::Menace)
            && count == 1
        {
            return Err(BlockValidationError::MenaceRequiresTwoBlockers {
                attacker: attacker_id,
                blocker_count: count,
            });
        }
    }

    Ok(())
}

/// Resolves combat damage including first strike, deathtouch, trample, lifelink, vigilance,
/// and automatic [`CommanderTracker`] combat damage recording (CR 510, CR 903.10a).
pub fn resolve_combat_damage(
    attackers: &[AttackerDeclaration],
    blockers: &[BlockerDeclaration],
    creatures: &mut BTreeMap<ObjectId, CombatCreature>,
    players: &mut BTreeMap<PlayerId, PlayerState>,
    commander_tracker: &mut CommanderTracker,
) -> CombatResolutionSummary {
    let mut summary = CombatResolutionSummary::default();

    for decl in attackers {
        if let Some(attacker) = creatures.get(&decl.attacker)
            && !attacker.has_keyword(KeywordAbility::Vigilance)
        {
            summary.attacker_tapped_ids.push(decl.attacker);
        }
    }

    let mut blockers_by_attacker: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for decl in blockers {
        blockers_by_attacker
            .entry(decl.attacker)
            .or_default()
            .push(decl.blocker);
    }

    let participating_ids: BTreeSet<ObjectId> = attackers
        .iter()
        .map(|d| d.attacker)
        .chain(blockers.iter().map(|d| d.blocker))
        .collect();

    let has_first_strike = participating_ids.iter().any(|id| {
        creatures
            .get(id)
            .is_some_and(|c| c.has_keyword(KeywordAbility::FirstStrike))
    });

    let mut deathtouch_damaged: BTreeSet<ObjectId> = BTreeSet::new();
    let mut dead_creatures: BTreeSet<ObjectId> = BTreeSet::new();

    if has_first_strike {
        summary.used_first_strike_step = true;
        apply_combat_substep(
            CombatDamageStep::FirstStrike,
            attackers,
            &blockers_by_attacker,
            creatures,
            players,
            commander_tracker,
            &mut deathtouch_damaged,
            &dead_creatures,
            &mut summary.events,
        );
        collect_dead_creatures(
            &participating_ids,
            creatures,
            &deathtouch_damaged,
            &mut dead_creatures,
        );
    }

    apply_combat_substep(
        CombatDamageStep::Regular,
        attackers,
        &blockers_by_attacker,
        creatures,
        players,
        commander_tracker,
        &mut deathtouch_damaged,
        &dead_creatures,
        &mut summary.events,
    );
    collect_dead_creatures(
        &participating_ids,
        creatures,
        &deathtouch_damaged,
        &mut dead_creatures,
    );

    summary.creatures_to_destroy = dead_creatures.into_iter().collect();
    summary
}

#[allow(clippy::too_many_arguments)]
fn apply_combat_substep(
    step: CombatDamageStep,
    attackers: &[AttackerDeclaration],
    blockers_by_attacker: &BTreeMap<ObjectId, Vec<ObjectId>>,
    creatures: &mut BTreeMap<ObjectId, CombatCreature>,
    players: &mut BTreeMap<PlayerId, PlayerState>,
    commander_tracker: &mut CommanderTracker,
    deathtouch_damaged: &mut BTreeSet<ObjectId>,
    already_dead: &BTreeSet<ObjectId>,
    events: &mut Vec<CombatDamageEvent>,
) {
    let mut pending_creature_damage: Vec<(ObjectId, ObjectId, u32, bool, PlayerId, bool)> =
        Vec::new();
    let mut pending_player_damage: Vec<(ObjectId, PlayerId, u32, CommanderStatus, PlayerId, bool)> =
        Vec::new();

    for decl in attackers {
        if already_dead.contains(&decl.attacker) {
            continue;
        }
        let Some(attacker) = creatures.get(&decl.attacker) else {
            continue;
        };
        let eligible_step = match step {
            CombatDamageStep::FirstStrike => attacker.has_keyword(KeywordAbility::FirstStrike),
            CombatDamageStep::Regular => !attacker.has_keyword(KeywordAbility::FirstStrike),
        };
        if !eligible_step {
            continue;
        }
        let mut remaining_power = positive_power(attacker.power);
        if remaining_power == 0 {
            continue;
        }

        let has_deathtouch = attacker.has_keyword(KeywordAbility::Deathtouch);
        let has_trample = attacker.has_keyword(KeywordAbility::Trample);
        let has_lifelink = attacker.has_keyword(KeywordAbility::Lifelink);
        let attacker_controller = attacker.controller;
        let commander_status = attacker.commander_status;

        match blockers_by_attacker.get(&decl.attacker) {
            None => {
                pending_player_damage.push((
                    decl.attacker,
                    decl.defender,
                    remaining_power,
                    commander_status,
                    attacker_controller,
                    has_lifelink,
                ));
            }
            Some(assigned_blockers) => {
                let living_blockers: Vec<ObjectId> = assigned_blockers
                    .iter()
                    .copied()
                    .filter(|id| !already_dead.contains(id) && creatures.contains_key(id))
                    .collect();

                if living_blockers.is_empty() {
                    if has_trample {
                        pending_player_damage.push((
                            decl.attacker,
                            decl.defender,
                            remaining_power,
                            commander_status,
                            attacker_controller,
                            has_lifelink,
                        ));
                    }
                    continue;
                }

                for (idx, &blocker_id) in living_blockers.iter().enumerate() {
                    if remaining_power == 0 {
                        break;
                    }
                    let Some(blocker) = creatures.get(&blocker_id) else {
                        continue;
                    };
                    let lethal = if deathtouch_damaged.contains(&blocker_id) {
                        0
                    } else if has_deathtouch {
                        1
                    } else {
                        let tough = u32::try_from(blocker.toughness.max(0)).unwrap_or(0);
                        tough.saturating_sub(blocker.marked_damage)
                    };

                    let is_last = idx + 1 == living_blockers.len();
                    let assign = if is_last && !has_trample {
                        remaining_power
                    } else {
                        remaining_power.min(lethal)
                    };

                    if assign > 0 {
                        pending_creature_damage.push((
                            decl.attacker,
                            blocker_id,
                            assign,
                            has_deathtouch,
                            attacker_controller,
                            has_lifelink,
                        ));
                        remaining_power = remaining_power.saturating_sub(assign);
                    }
                }

                if remaining_power > 0 && has_trample {
                    pending_player_damage.push((
                        decl.attacker,
                        decl.defender,
                        remaining_power,
                        commander_status,
                        attacker_controller,
                        has_lifelink,
                    ));
                }
            }
        }
    }

    // Living blockers deal combat damage back to the attacker they blocked.
    for (&attacker_id, blocker_ids) in blockers_by_attacker {
        if already_dead.contains(&attacker_id) || !creatures.contains_key(&attacker_id) {
            continue;
        }
        for &blocker_id in blocker_ids {
            if already_dead.contains(&blocker_id) {
                continue;
            }
            let Some(blocker) = creatures.get(&blocker_id) else {
                continue;
            };
            let eligible_step = match step {
                CombatDamageStep::FirstStrike => blocker.has_keyword(KeywordAbility::FirstStrike),
                CombatDamageStep::Regular => !blocker.has_keyword(KeywordAbility::FirstStrike),
            };
            if !eligible_step {
                continue;
            }
            let damage = positive_power(blocker.power);
            if damage == 0 {
                continue;
            }
            pending_creature_damage.push((
                blocker_id,
                attacker_id,
                damage,
                blocker.has_keyword(KeywordAbility::Deathtouch),
                blocker.controller,
                blocker.has_keyword(KeywordAbility::Lifelink),
            ));
        }
    }

    // Apply all creature damage simultaneously within the sub-step.
    for (source, target, amount, deathtouch, source_controller, lifelink) in pending_creature_damage
    {
        if let Some(target_creature) = creatures.get_mut(&target) {
            target_creature.marked_damage = target_creature.marked_damage.saturating_add(amount);
        }
        if deathtouch && amount > 0 {
            let _ = deathtouch_damaged.insert(target);
        }
        events.push(CombatDamageEvent::DealtToCreature {
            source,
            target,
            amount,
            deathtouch,
            step,
        });
        if lifelink && amount > 0 {
            apply_lifelink(source_controller, source, amount, step, players, events);
        }
    }

    // Apply all player damage simultaneously within the sub-step.
    for (source, target, amount, commander_status, source_controller, lifelink) in
        pending_player_damage
    {
        if let Some(player) = players.get_mut(&target) {
            let loss = i32::try_from(amount).unwrap_or(i32::MAX);
            player.life = player.life.saturating_sub(loss);
        }
        if commander_status == CommanderStatus::Commander {
            let _ = commander_tracker.record_commander_combat_damage(target, source, amount);
        }
        events.push(CombatDamageEvent::DealtToPlayer {
            source,
            target,
            amount,
            commander_status,
            step,
        });
        if lifelink && amount > 0 {
            apply_lifelink(source_controller, source, amount, step, players, events);
        }
    }
}

fn apply_lifelink(
    controller: PlayerId,
    source: ObjectId,
    amount: u32,
    step: CombatDamageStep,
    players: &mut BTreeMap<PlayerId, PlayerState>,
    events: &mut Vec<CombatDamageEvent>,
) {
    if let Some(player) = players.get_mut(&controller) {
        let gain = i32::try_from(amount).unwrap_or(i32::MAX);
        player.life = player.life.saturating_add(gain);
    }
    events.push(CombatDamageEvent::LifeGained {
        player: controller,
        source,
        amount,
        step,
    });
}

fn collect_dead_creatures(
    participating_ids: &BTreeSet<ObjectId>,
    creatures: &BTreeMap<ObjectId, CombatCreature>,
    deathtouch_damaged: &BTreeSet<ObjectId>,
    dead_creatures: &mut BTreeSet<ObjectId>,
) {
    for &id in participating_ids {
        let Some(creature) = creatures.get(&id) else {
            continue;
        };
        if creature.toughness <= 0 {
            let _ = dead_creatures.insert(id);
            continue;
        }
        if deathtouch_damaged.contains(&id) {
            let _ = dead_creatures.insert(id);
            continue;
        }
        let lethal = u32::try_from(creature.toughness).unwrap_or(u32::MAX);
        if creature.marked_damage >= lethal {
            let _ = dead_creatures.insert(id);
        }
    }
}

fn positive_power(power: i32) -> u32 {
    if power <= 0 {
        0
    } else {
        u32::try_from(power).unwrap_or(u32::MAX)
    }
}
