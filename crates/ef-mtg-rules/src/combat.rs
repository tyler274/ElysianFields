//! Combat keywords, attacker/blocker validation, and damage resolution (CR 508-510, CR 702).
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
        // CR 702.2b / CR 704.5h: deathtouch destruction checks damage dealt since the
        // last time SBAs were checked; surviving creatures reset before Regular damage.
        deathtouch_damaged.clear();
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

/// Compact bitmask of extended CR 509-510 combat flags that do not alter [`KeywordAbility`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ExtendedCombatKeywords(u8);

impl ExtendedCombatKeywords {
    /// No extended combat flags.
    pub const NONE: Self = Self(0);
    /// Double strike (CR 702.4): deals combat damage in both First Strike and Regular sub-steps.
    pub const DOUBLE_STRIKE: Self = Self(1 << 0);
    /// Indestructible (CR 702.12): cannot be destroyed by lethal or deathtouch damage.
    pub const INDESTRUCTIBLE: Self = Self(1 << 1);
    /// Protection from the attacking source (CR 702.16e): damage prevented while still
    /// capping lethal assignment for trample excess.
    pub const PROTECTION_FROM_ATTACKER: Self = Self(1 << 2);

    /// Returns the union of two flag masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if `flag` is set.
    #[must_use]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns `true` if double strike is enabled.
    #[must_use]
    pub const fn has_double_strike(self) -> bool {
        self.contains(Self::DOUBLE_STRIKE)
    }

    /// Returns `true` if indestructible is enabled.
    #[must_use]
    pub const fn is_indestructible(self) -> bool {
        self.contains(Self::INDESTRUCTIBLE)
    }

    /// Returns `true` if protection from the attacking creature is enabled.
    #[must_use]
    pub const fn has_protection_from_attacker(self) -> bool {
        self.contains(Self::PROTECTION_FROM_ATTACKER)
    }
}

/// Legal defending target for an attacking creature (CR 508.1b, CR 306, CR 310).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatDefenderTarget {
    /// Defending player.
    Player(PlayerId),
    /// Defending planeswalker permanent.
    Planeswalker(ObjectId),
    /// Defending battle permanent.
    Battle(ObjectId),
}

/// Extended combat participant profile pairing a [`CombatCreature`] with [`ExtendedCombatKeywords`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedCombatProfile {
    /// Core creature snapshot.
    pub creature: CombatCreature,
    /// Additional CR 509-510 keyword flags (Double Strike, Indestructible, Protection).
    pub extra: ExtendedCombatKeywords,
}

impl ExtendedCombatProfile {
    /// Wraps a [`CombatCreature`] with extended flags.
    #[must_use]
    pub const fn new(creature: CombatCreature, extra: ExtendedCombatKeywords) -> Self {
        Self { creature, extra }
    }

    /// Returns `true` if this creature deals damage during the first-strike sub-step.
    #[must_use]
    pub fn deals_first_strike_damage(&self) -> bool {
        self.creature.has_keyword(KeywordAbility::FirstStrike) || self.extra.has_double_strike()
    }

    /// Returns `true` if this creature deals damage during the regular sub-step.
    #[must_use]
    pub fn deals_regular_damage(&self) -> bool {
        self.extra.has_double_strike() || !self.creature.has_keyword(KeywordAbility::FirstStrike)
    }
}

/// Ordered multi-blocker damage assignment declaration (CR 509.2, CR 510.1c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedMultiBlockAssignment {
    /// Attacking creature object ID.
    pub attacker: ObjectId,
    /// Target player, planeswalker, or battle being attacked.
    pub target: CombatDefenderTarget,
    /// Blockers ordered in the attacker's chosen damage assignment sequence.
    pub ordered_blockers: Vec<ObjectId>,
}

/// Detailed outcome produced by [`resolve_multi_blocker_combat_cr509_510`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ExtendedCombatOutcome {
    /// Standard combat resolution summary (events, destroyed creatures, tapped attackers).
    pub summary: CombatResolutionSummary,
    /// Whether the first-strike combat damage sub-step ran.
    pub first_strike_step_ran: bool,
    /// Whether the regular combat damage sub-step ran.
    pub regular_step_ran: bool,
    /// Hits dealt by double-strike creatures as `(attacker_or_blocker, step, total_amount)`.
    pub double_strike_hits: Vec<(ObjectId, CombatDamageStep, u32)>,
    /// Excess trample damage routed past blockers as `(attacker, target, amount)`.
    pub excess_trample_to_target: Vec<(ObjectId, CombatDefenderTarget, u32)>,
    /// Total combat damage dealt to each planeswalker.
    pub planeswalker_damage: BTreeMap<ObjectId, u32>,
    /// Total combat damage dealt to each battle.
    pub battle_damage: BTreeMap<ObjectId, u32>,
    /// Damage prevented by protection as `(source, target, amount)`.
    pub prevented_by_protection: Vec<(ObjectId, ObjectId, u32)>,
    /// Creatures that absorbed lethal/deathtouch damage but survived due to Indestructible.
    pub survivors_with_indestructible: Vec<ObjectId>,
}

/// Computes minimum lethal combat damage that must be assigned to `blocker` (CR 510.1c, CR 702.2c, CR 702.19b).
///
/// Deathtouch always caps lethal assignment at `1` (or `0` if already damaged by deathtouch),
/// even when the blocker has Indestructible or Protection.
#[must_use]
pub fn lethal_assignment_for_blocker(
    blocker: &CombatCreature,
    attacker_has_deathtouch: bool,
    already_deathtouch_damaged: bool,
) -> u32 {
    if already_deathtouch_damaged {
        return 0;
    }
    if attacker_has_deathtouch {
        return 1;
    }
    let tough = u32::try_from(blocker.toughness.max(0)).unwrap_or(0);
    tough.saturating_sub(blocker.marked_damage)
}

/// Resolves CR 509-510 multi-blocker combat with ordered lethal assignment, Trample + Deathtouch,
/// First Strike / Double Strike sub-steps, Indestructible/Protection interactions, Lifelink, and Menace.
pub fn resolve_multi_blocker_combat_cr509_510(
    assignments: &[OrderedMultiBlockAssignment],
    profiles: &mut BTreeMap<ObjectId, ExtendedCombatProfile>,
    players: &mut BTreeMap<PlayerId, PlayerState>,
    commander_tracker: &mut CommanderTracker,
) -> Result<ExtendedCombatOutcome, BlockValidationError> {
    // Validate menace (>= 2 blockers if blocked) and flying/reach across all assignments.
    let mut seen_blockers = BTreeSet::new();
    for entry in assignments {
        let Some(attacker_prof) = profiles.get(&entry.attacker) else {
            return Err(BlockValidationError::UnknownAttacker(entry.attacker));
        };
        if attacker_prof.creature.has_keyword(KeywordAbility::Menace)
            && entry.ordered_blockers.len() == 1
        {
            return Err(BlockValidationError::MenaceRequiresTwoBlockers {
                attacker: entry.attacker,
                blocker_count: 1,
            });
        }
        for &blocker_id in &entry.ordered_blockers {
            if !seen_blockers.insert(blocker_id) {
                return Err(BlockValidationError::DuplicateBlocker(blocker_id));
            }
            let Some(blocker_prof) = profiles.get(&blocker_id) else {
                return Err(BlockValidationError::UnknownBlocker(blocker_id));
            };
            if blocker_prof.creature.tapped_state == TapState::Tapped {
                return Err(BlockValidationError::AlreadyTapped(blocker_id));
            }
            if attacker_prof.creature.has_keyword(KeywordAbility::Flying)
                && !blocker_prof.creature.has_keyword(KeywordAbility::Flying)
                && !blocker_prof.creature.has_keyword(KeywordAbility::Reach)
            {
                return Err(BlockValidationError::FlyingCannotBeBlocked {
                    attacker: entry.attacker,
                    blocker: blocker_id,
                });
            }
        }
    }

    let mut outcome = ExtendedCombatOutcome::default();
    let mut participating_ids = BTreeSet::new();
    for entry in assignments {
        let _ = participating_ids.insert(entry.attacker);
        if let Some(prof) = profiles.get(&entry.attacker)
            && !prof.creature.has_keyword(KeywordAbility::Vigilance)
        {
            outcome.summary.attacker_tapped_ids.push(entry.attacker);
        }
        for &blocker_id in &entry.ordered_blockers {
            let _ = participating_ids.insert(blocker_id);
        }
    }

    let needs_first_strike = participating_ids.iter().any(|id| {
        profiles
            .get(id)
            .is_some_and(ExtendedCombatProfile::deals_first_strike_damage)
    });

    let mut deathtouch_damaged = BTreeSet::new();
    let mut dead_creatures = BTreeSet::new();
    let mut indestruct_survivors = BTreeSet::new();

    if needs_first_strike {
        outcome.first_strike_step_ran = true;
        outcome.summary.used_first_strike_step = true;
        let mut ctx = ExtendedSubstepState {
            profiles,
            players,
            commander_tracker,
            deathtouch_damaged: &mut deathtouch_damaged,
            already_dead: &dead_creatures,
            outcome: &mut outcome,
        };
        apply_extended_substep(CombatDamageStep::FirstStrike, assignments, &mut ctx);
        collect_extended_deaths(
            &participating_ids,
            profiles,
            &deathtouch_damaged,
            &mut dead_creatures,
            &mut indestruct_survivors,
        );
        // CR 702.2b / CR 704.5h: deathtouch destruction checks damage dealt since the
        // last time SBAs were checked; surviving indestructible blockers reset before Regular.
        deathtouch_damaged.clear();
    }

    outcome.regular_step_ran = true;
    {
        let mut ctx = ExtendedSubstepState {
            profiles,
            players,
            commander_tracker,
            deathtouch_damaged: &mut deathtouch_damaged,
            already_dead: &dead_creatures,
            outcome: &mut outcome,
        };
        apply_extended_substep(CombatDamageStep::Regular, assignments, &mut ctx);
    }
    collect_extended_deaths(
        &participating_ids,
        profiles,
        &deathtouch_damaged,
        &mut dead_creatures,
        &mut indestruct_survivors,
    );

    outcome.summary.creatures_to_destroy = dead_creatures.into_iter().collect();
    outcome.survivors_with_indestructible = indestruct_survivors.into_iter().collect();
    Ok(outcome)
}

struct ExtendedSubstepState<'a> {
    profiles: &'a mut BTreeMap<ObjectId, ExtendedCombatProfile>,
    players: &'a mut BTreeMap<PlayerId, PlayerState>,
    commander_tracker: &'a mut CommanderTracker,
    deathtouch_damaged: &'a mut BTreeSet<ObjectId>,
    already_dead: &'a BTreeSet<ObjectId>,
    outcome: &'a mut ExtendedCombatOutcome,
}

fn apply_extended_substep(
    step: CombatDamageStep,
    assignments: &[OrderedMultiBlockAssignment],
    ctx: &mut ExtendedSubstepState<'_>,
) {
    struct PendingCreatureHit {
        source: ObjectId,
        target: ObjectId,
        amount: u32,
        deathtouch: bool,
        controller: PlayerId,
        lifelink: bool,
        source_double_strike: bool,
    }
    struct PendingTargetHit {
        source: ObjectId,
        target: CombatDefenderTarget,
        amount: u32,
        commander_status: CommanderStatus,
        controller: PlayerId,
        lifelink: bool,
        source_double_strike: bool,
        from_trample_over_blockers: bool,
    }

    let mut creature_hits = Vec::<PendingCreatureHit>::new();
    let mut target_hits = Vec::<PendingTargetHit>::new();

    for entry in assignments {
        if ctx.already_dead.contains(&entry.attacker) {
            continue;
        }
        let Some(att_prof) = ctx.profiles.get(&entry.attacker) else {
            continue;
        };
        let eligible = match step {
            CombatDamageStep::FirstStrike => att_prof.deals_first_strike_damage(),
            CombatDamageStep::Regular => att_prof.deals_regular_damage(),
        };
        if !eligible {
            continue;
        }
        let mut remaining_power = positive_power(att_prof.creature.power);
        if remaining_power == 0 {
            continue;
        }

        let has_deathtouch = att_prof.creature.has_keyword(KeywordAbility::Deathtouch);
        let has_trample = att_prof.creature.has_keyword(KeywordAbility::Trample);
        let has_lifelink = att_prof.creature.has_keyword(KeywordAbility::Lifelink);
        let has_double_strike = att_prof.extra.has_double_strike();
        let controller = att_prof.creature.controller;
        let commander_status = att_prof.creature.commander_status;

        let living_blockers: Vec<ObjectId> = entry
            .ordered_blockers
            .iter()
            .copied()
            .filter(|id| !ctx.already_dead.contains(id) && ctx.profiles.contains_key(id))
            .collect();

        if entry.ordered_blockers.is_empty() {
            target_hits.push(PendingTargetHit {
                source: entry.attacker,
                target: entry.target,
                amount: remaining_power,
                commander_status,
                controller,
                lifelink: has_lifelink,
                source_double_strike: has_double_strike,
                from_trample_over_blockers: false,
            });
            continue;
        }
        if living_blockers.is_empty() {
            if has_trample {
                target_hits.push(PendingTargetHit {
                    source: entry.attacker,
                    target: entry.target,
                    amount: remaining_power,
                    commander_status,
                    controller,
                    lifelink: has_lifelink,
                    source_double_strike: has_double_strike,
                    from_trample_over_blockers: true,
                });
            }
            continue;
        }

        for (idx, &blocker_id) in living_blockers.iter().enumerate() {
            if remaining_power == 0 {
                break;
            }
            let Some(blocker_prof) = ctx.profiles.get(&blocker_id) else {
                continue;
            };
            let lethal = lethal_assignment_for_blocker(
                &blocker_prof.creature,
                has_deathtouch,
                ctx.deathtouch_damaged.contains(&blocker_id),
            );
            let is_last = idx + 1 == living_blockers.len();
            let assign = if is_last && !has_trample {
                remaining_power
            } else {
                remaining_power.min(lethal)
            };
            if assign > 0 {
                creature_hits.push(PendingCreatureHit {
                    source: entry.attacker,
                    target: blocker_id,
                    amount: assign,
                    deathtouch: has_deathtouch,
                    controller,
                    lifelink: has_lifelink,
                    source_double_strike: has_double_strike,
                });
                remaining_power = remaining_power.saturating_sub(assign);
            }
        }

        if remaining_power > 0 && has_trample {
            target_hits.push(PendingTargetHit {
                source: entry.attacker,
                target: entry.target,
                amount: remaining_power,
                commander_status,
                controller,
                lifelink: has_lifelink,
                source_double_strike: has_double_strike,
                from_trample_over_blockers: true,
            });
        }
    }

    // Living blockers deal combat damage back to the attacker they blocked.
    for entry in assignments {
        if ctx.already_dead.contains(&entry.attacker) || !ctx.profiles.contains_key(&entry.attacker)
        {
            continue;
        }
        for &blocker_id in &entry.ordered_blockers {
            if ctx.already_dead.contains(&blocker_id) {
                continue;
            }
            let Some(blocker_prof) = ctx.profiles.get(&blocker_id) else {
                continue;
            };
            let eligible = match step {
                CombatDamageStep::FirstStrike => blocker_prof.deals_first_strike_damage(),
                CombatDamageStep::Regular => blocker_prof.deals_regular_damage(),
            };
            if !eligible {
                continue;
            }
            let dmg = positive_power(blocker_prof.creature.power);
            if dmg == 0 {
                continue;
            }
            creature_hits.push(PendingCreatureHit {
                source: blocker_id,
                target: entry.attacker,
                amount: dmg,
                deathtouch: blocker_prof
                    .creature
                    .has_keyword(KeywordAbility::Deathtouch),
                controller: blocker_prof.creature.controller,
                lifelink: blocker_prof.creature.has_keyword(KeywordAbility::Lifelink),
                source_double_strike: blocker_prof.extra.has_double_strike(),
            });
        }
    }

    let mut double_strike_totals: BTreeMap<ObjectId, u32> = BTreeMap::new();

    for hit in creature_hits {
        let protected = ctx
            .profiles
            .get(&hit.target)
            .is_some_and(|p| p.extra.has_protection_from_attacker());
        if protected && hit.amount > 0 {
            ctx.outcome
                .prevented_by_protection
                .push((hit.source, hit.target, hit.amount));
            continue;
        }
        if let Some(target_prof) = ctx.profiles.get_mut(&hit.target) {
            target_prof.creature.marked_damage = target_prof
                .creature
                .marked_damage
                .saturating_add(hit.amount);
        }
        if hit.deathtouch && hit.amount > 0 {
            let _ = ctx.deathtouch_damaged.insert(hit.target);
        }
        if hit.source_double_strike && hit.amount > 0 {
            let total = double_strike_totals.entry(hit.source).or_insert(0);
            *total = total.saturating_add(hit.amount);
        }
        ctx.outcome
            .summary
            .events
            .push(CombatDamageEvent::DealtToCreature {
                source: hit.source,
                target: hit.target,
                amount: hit.amount,
                deathtouch: hit.deathtouch,
                step,
            });
        if hit.lifelink && hit.amount > 0 {
            apply_lifelink(
                hit.controller,
                hit.source,
                hit.amount,
                step,
                ctx.players,
                &mut ctx.outcome.summary.events,
            );
        }
    }

    for hit in target_hits {
        if hit.from_trample_over_blockers && hit.amount > 0 {
            ctx.outcome
                .excess_trample_to_target
                .push((hit.source, hit.target, hit.amount));
        }
        if hit.source_double_strike && hit.amount > 0 {
            let total = double_strike_totals.entry(hit.source).or_insert(0);
            *total = total.saturating_add(hit.amount);
        }
        match hit.target {
            CombatDefenderTarget::Player(pid) => {
                if let Some(player) = ctx.players.get_mut(&pid) {
                    let loss = i32::try_from(hit.amount).unwrap_or(i32::MAX);
                    player.life = player.life.saturating_sub(loss);
                }
                if hit.commander_status == CommanderStatus::Commander {
                    let _ = ctx
                        .commander_tracker
                        .record_commander_combat_damage(pid, hit.source, hit.amount);
                }
                ctx.outcome
                    .summary
                    .events
                    .push(CombatDamageEvent::DealtToPlayer {
                        source: hit.source,
                        target: pid,
                        amount: hit.amount,
                        commander_status: hit.commander_status,
                        step,
                    });
            }
            CombatDefenderTarget::Planeswalker(pw_id) => {
                let entry = ctx.outcome.planeswalker_damage.entry(pw_id).or_insert(0);
                *entry = entry.saturating_add(hit.amount);
            }
            CombatDefenderTarget::Battle(b_id) => {
                let entry = ctx.outcome.battle_damage.entry(b_id).or_insert(0);
                *entry = entry.saturating_add(hit.amount);
            }
        }
        if hit.lifelink && hit.amount > 0 {
            apply_lifelink(
                hit.controller,
                hit.source,
                hit.amount,
                step,
                ctx.players,
                &mut ctx.outcome.summary.events,
            );
        }
    }

    for (source, total) in double_strike_totals {
        ctx.outcome.double_strike_hits.push((source, step, total));
    }
}

fn collect_extended_deaths(
    participating_ids: &BTreeSet<ObjectId>,
    profiles: &BTreeMap<ObjectId, ExtendedCombatProfile>,
    deathtouch_damaged: &BTreeSet<ObjectId>,
    dead_creatures: &mut BTreeSet<ObjectId>,
    indestructible_survivors: &mut BTreeSet<ObjectId>,
) {
    for &id in participating_ids {
        let Some(prof) = profiles.get(&id) else {
            continue;
        };
        if prof.creature.toughness <= 0 {
            // CR 704.5f: zero or less toughness kills even indestructible creatures.
            let _ = dead_creatures.insert(id);
            continue;
        }
        let lethal = u32::try_from(prof.creature.toughness).unwrap_or(u32::MAX);
        let would_die = deathtouch_damaged.contains(&id) || prof.creature.marked_damage >= lethal;
        if would_die {
            if prof.extra.is_indestructible() {
                let _ = indestructible_survivors.insert(id);
            } else {
                let _ = dead_creatures.insert(id);
            }
        }
    }
}
