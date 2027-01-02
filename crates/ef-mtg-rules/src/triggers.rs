//! Triggered abilities with APNAP ordering (CR 603) and replacement effects (CR 614).
//!
//! Provides deterministic APNAP trigger queuing onto the LIFO [`Stack`] and
//! typed replacement/prevention effect application (including Commander death/exile
//! redirection to the command zone under CR 903.9a).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::combat::CommanderStatus;
use crate::ids::{AbilityId, ObjectId, PlayerId};
use crate::stack::{Stack, StackItem, StackItemKind};
use crate::state::GameState;
use crate::turn::TurnOrder;
use crate::zones::ZoneKind;

/// Event timing that caused a triggered ability to fire (CR 603.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerTiming {
    /// Permanent entered the battlefield.
    EntersBattlefield,
    /// Permanent died (moved from battlefield to graveyard).
    Dies,
    /// Creature was declared as an attacker.
    Attacks,
    /// Creature was declared as a blocker.
    Blocks,
    /// Creature dealt combat damage.
    DealsCombatDamage,
    /// Beginning of upkeep step.
    UpkeepStart,
    /// Beginning of end step.
    EndStepStart,
    /// A spell was cast.
    SpellCast,
    /// Named custom trigger event.
    Custom(String),
}

/// Triggered ability waiting to be placed on the stack in APNAP order (CR 603.3b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTrigger {
    /// Source permanent or card that triggered.
    pub source: ObjectId,
    /// Player who controls the triggered ability.
    pub controller: PlayerId,
    /// Identifier for the triggered ability definition.
    pub ability_id: AbilityId,
    /// Event that caused the trigger.
    pub timing: TriggerTiming,
    /// Controller-chosen deterministic ordering hint for simultaneous triggers.
    pub order_hint: u32,
}

/// Triggered ability ordered and wrapped as a [`StackItem`] ready for LIFO stack push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggeredEntry {
    /// Ready-to-push stack entry.
    pub stack_item: StackItem,
    /// Timing category that caused this trigger.
    pub timing: TriggerTiming,
}

/// Orders simultaneous triggered abilities in deterministic APNAP order (CR 603.3b).
///
/// The returned vector is ordered in **stack push order**: the active player's triggers
/// come first (bottom of the LIFO stack), followed by each non-active player's triggers
/// in clockwise seat order (so the last non-active player's trigger resolves first).
#[must_use]
pub fn queue_triggers_apnap(
    turn_order: &TurnOrder,
    active_player: PlayerId,
    triggers: Vec<PendingTrigger>,
) -> Vec<TriggeredEntry> {
    let seats = turn_order.seat_order();
    if seats.is_empty() {
        return Vec::new();
    }
    let start_idx = seats.iter().position(|&p| p == active_player).unwrap_or(0);
    let apnap: Vec<PlayerId> = (0..seats.len())
        .map(|offset| seats[(start_idx + offset) % seats.len()])
        .filter(|player| !turn_order.is_eliminated(*player))
        .collect();

    let mut indexed: Vec<(usize, PendingTrigger)> = triggers
        .into_iter()
        .filter_map(|trigger| {
            let seat_rank = apnap.iter().position(|&p| p == trigger.controller)?;
            Some((seat_rank, trigger))
        })
        .collect();

    indexed.sort_by_key(|(rank, trig)| (*rank, trig.order_hint, trig.source, trig.ability_id));

    indexed
        .into_iter()
        .enumerate()
        .map(|(idx, (_, trig))| {
            let stack_id = ObjectId(
                trig.source
                    .0
                    .saturating_mul(1000)
                    .saturating_add((idx as u64).saturating_add(1)),
            );
            TriggeredEntry {
                stack_item: StackItem {
                    id: stack_id,
                    kind: StackItemKind::TriggeredAbility {
                        source: trig.source,
                        controller: trig.controller,
                        ability_id: trig.ability_id,
                    },
                },
                timing: trig.timing,
            }
        })
        .collect()
}

/// Orders triggers in APNAP sequence and pushes them onto `stack` with unique object IDs.
pub fn push_triggers_apnap(
    stack: &mut Stack,
    turn_order: &TurnOrder,
    active_player: PlayerId,
    triggers: Vec<PendingTrigger>,
    next_object_id: &mut u64,
) -> Vec<TriggeredEntry> {
    let mut entries = queue_triggers_apnap(turn_order, active_player, triggers);
    for entry in &mut entries {
        entry.stack_item.id = ObjectId(*next_object_id);
        *next_object_id = next_object_id.saturating_add(1);
        stack.push(entry.stack_item.clone());
    }
    entries
}

/// Tracks whether a one-shot replacement effect has already been consumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementState {
    /// Ready to intercept a matching event.
    #[default]
    Active,
    /// Already used and will not intercept again.
    Consumed,
}

/// Kind of replacement or prevention effect (CR 614, CR 615, CR 903.9a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementKind {
    /// Redirects a commander going to graveyard or exile into the command zone (CR 903.9a).
    CommanderDeathOrExileToCommandZone,
    /// Prevents up to `amount` damage dealt to the target.
    PreventDamage {
        /// Maximum damage points prevented.
        amount: u32,
    },
    /// Prevents all damage from a single event and is then consumed.
    ShieldPreventAllOnce,
}

/// Active replacement effect registered on the simulation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementEffect {
    /// Unique identifier of this replacement effect.
    pub id: u64,
    /// Source permanent or rule generating the effect.
    pub source: ObjectId,
    /// Object protected or watched by this replacement.
    pub target: ObjectId,
    /// Replacement behavior.
    pub kind: ReplacementKind,
    /// Active or consumed lifecycle state.
    pub state: ReplacementState,
}

/// Candidate game event eligible for replacement interception.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementEvent {
    /// An object attempts to change zones.
    ZoneChange {
        /// Object moving between zones.
        object_id: ObjectId,
        /// Whether the moving object is a commander.
        commander_status: CommanderStatus,
        /// Origin zone.
        from: ZoneKind,
        /// Intended destination zone.
        to: ZoneKind,
    },
    /// Damage is about to be dealt to an object.
    Damage {
        /// Damage recipient object ID.
        target: ObjectId,
        /// Incoming damage amount.
        amount: u32,
    },
}

/// Result of passing an event through [`apply_replacement`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementOutcome {
    /// No active replacement effect modified the event.
    Unchanged(ReplacementEvent),
    /// Event was rewritten by a replacement effect.
    Replaced {
        /// Modified event to apply instead.
        resulting_event: ReplacementEvent,
        /// Identifier of the replacement effect that applied.
        applied_effect_id: u64,
        /// Comprehensive Rules citation.
        rule_ref: String,
    },
    /// Entire damage event was prevented by a replacement/prevention shield.
    PreventedAll {
        /// Identifier of the shield effect that applied.
        applied_effect_id: u64,
        /// Comprehensive Rules citation.
        rule_ref: String,
    },
}

/// Applies the first matching active replacement effect to `event` (CR 614.5).
pub fn apply_replacement(
    event: ReplacementEvent,
    replacements: &mut [ReplacementEffect],
) -> ReplacementOutcome {
    match event {
        ReplacementEvent::ZoneChange {
            object_id,
            commander_status,
            from,
            to,
        } => {
            if commander_status == CommanderStatus::Commander
                && matches!(to, ZoneKind::Graveyard | ZoneKind::Exile)
                && let Some(effect) = replacements.iter_mut().find(|eff| {
                    eff.state == ReplacementState::Active
                        && eff.target == object_id
                        && eff.kind == ReplacementKind::CommanderDeathOrExileToCommandZone
                })
            {
                return ReplacementOutcome::Replaced {
                    resulting_event: ReplacementEvent::ZoneChange {
                        object_id,
                        commander_status,
                        from,
                        to: ZoneKind::Command,
                    },
                    applied_effect_id: effect.id,
                    rule_ref: "CR 903.9a".to_owned(),
                };
            }
            ReplacementOutcome::Unchanged(event)
        }
        ReplacementEvent::Damage { target, amount } => {
            if amount == 0 {
                return ReplacementOutcome::Unchanged(event);
            }
            for effect in replacements.iter_mut() {
                if effect.state != ReplacementState::Active || effect.target != target {
                    continue;
                }
                match effect.kind {
                    ReplacementKind::ShieldPreventAllOnce => {
                        effect.state = ReplacementState::Consumed;
                        return ReplacementOutcome::PreventedAll {
                            applied_effect_id: effect.id,
                            rule_ref: "CR 614.1".to_owned(),
                        };
                    }
                    ReplacementKind::PreventDamage { amount: prevent } => {
                        if prevent == 0 {
                            continue;
                        }
                        if prevent >= amount {
                            return ReplacementOutcome::PreventedAll {
                                applied_effect_id: effect.id,
                                rule_ref: "CR 615.1".to_owned(),
                            };
                        }
                        return ReplacementOutcome::Replaced {
                            resulting_event: ReplacementEvent::Damage {
                                target,
                                amount: amount.saturating_sub(prevent),
                            },
                            applied_effect_id: effect.id,
                            rule_ref: "CR 615.1".to_owned(),
                        };
                    }
                    ReplacementKind::CommanderDeathOrExileToCommandZone => {}
                }
            }
            ReplacementOutcome::Unchanged(event)
        }
    }
}

/// Applies the optional CR 903.9b replacement effect redirecting a commander moving to its
/// owner's hand or library from anywhere into the command zone.
///
/// Unlike [`ReplacementKind::CommanderDeathOrExileToCommandZone`] (CR 903.9a, which intercepts
/// `Graveyard | Exile`), this helper leaves default `Graveyard | Exile` semantics untouched and
/// only redirects `Hand | Library` when `owner_opts_in` is `true`. Because no state is consumed,
/// it may be evaluated repeatedly across chained replacement events (CR 903.9b exception to
/// CR 614.5).
#[must_use]
pub fn apply_commander_hand_or_library_replacement(
    event: ReplacementEvent,
    owner_opts_in: bool,
    effect_id: u64,
) -> ReplacementOutcome {
    if !owner_opts_in {
        return ReplacementOutcome::Unchanged(event);
    }
    match event {
        ReplacementEvent::ZoneChange {
            object_id,
            commander_status: CommanderStatus::Commander,
            from,
            to: ZoneKind::Hand | ZoneKind::Library,
        } => ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                object_id,
                commander_status: CommanderStatus::Commander,
                from,
                to: ZoneKind::Command,
            },
            applied_effect_id: effect_id,
            rule_ref: "CR 903.9b".to_owned(),
        },
        _ => ReplacementOutcome::Unchanged(event),
    }
}

/// Deterministic turn-scoped event counters for CR 603 intervening-if checks,
/// Morbid, Raid, Storm count, and life-loss/damage-dealt watchers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnWatchers {
    /// Number of creatures that died this turn (CR 700.4; powers Morbid).
    pub creatures_died_this_turn: u32,
    /// Players who declared at least one attacker this turn (powers Raid).
    pub players_attacked_this_turn: BTreeSet<PlayerId>,
    /// Total spells cast across all players this turn (powers Storm count).
    pub spells_cast_total_this_turn: u32,
    /// Per-player spells cast this turn.
    pub spells_cast_by_player: BTreeMap<PlayerId, u32>,
    /// Per-player noncreature spells cast this turn (powers Prowess/Flurry).
    pub noncreature_spells_by_player: BTreeMap<PlayerId, u32>,
    /// Cumulative life lost per player this turn (powers Bloodthirst/Spectacle).
    pub life_lost_by_player: BTreeMap<PlayerId, u32>,
    /// Cumulative damage dealt to each player this turn.
    pub damage_dealt_to_player: BTreeMap<PlayerId, u32>,
}

impl TurnWatchers {
    /// Creates an empty watcher state for a new turn.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all turn-scoped counters when advancing to the next turn.
    pub fn reset_for_new_turn(&mut self) {
        self.creatures_died_this_turn = 0;
        self.players_attacked_this_turn.clear();
        self.spells_cast_total_this_turn = 0;
        self.spells_cast_by_player.clear();
        self.noncreature_spells_by_player.clear();
        self.life_lost_by_player.clear();
        self.damage_dealt_to_player.clear();
    }

    /// Records a creature dying (battlefield -> graveyard) this turn.
    pub fn record_creature_died(&mut self) {
        self.creatures_died_this_turn = self.creatures_died_this_turn.saturating_add(1);
    }

    /// Records a player declaring an attacker this turn.
    pub fn record_player_attacked(&mut self, player: PlayerId) {
        let _ = self.players_attacked_this_turn.insert(player);
    }

    /// Records a spell cast by `caster` this turn.
    pub fn record_spell_cast(&mut self, caster: PlayerId, is_creature: bool) {
        self.spells_cast_total_this_turn = self.spells_cast_total_this_turn.saturating_add(1);
        let entry = self.spells_cast_by_player.entry(caster).or_insert(0);
        *entry = entry.saturating_add(1);
        if !is_creature {
            let nc = self.noncreature_spells_by_player.entry(caster).or_insert(0);
            *nc = nc.saturating_add(1);
        }
    }

    /// Records `amount` life lost by `player` this turn.
    pub fn record_life_lost(&mut self, player: PlayerId, amount: u32) {
        if amount == 0 {
            return;
        }
        let entry = self.life_lost_by_player.entry(player).or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Records `amount` damage dealt to `player` this turn.
    pub fn record_damage_dealt(&mut self, player: PlayerId, amount: u32) {
        if amount == 0 {
            return;
        }
        let entry = self.damage_dealt_to_player.entry(player).or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Returns `true` if at least one creature died this turn (Morbid).
    #[must_use]
    pub const fn morbid_met(&self) -> bool {
        self.creatures_died_this_turn > 0
    }

    /// Returns `true` if `player` attacked with a creature this turn (Raid).
    #[must_use]
    pub fn raid_met(&self, player: PlayerId) -> bool {
        self.players_attacked_this_turn.contains(&player)
    }

    /// Returns Storm copy count for a spell currently being cast (`total_cast - 1`).
    #[must_use]
    pub const fn storm_copies_for_cast(&self) -> u32 {
        self.spells_cast_total_this_turn.saturating_sub(1)
    }

    /// Returns total spells cast by `player` this turn.
    #[must_use]
    pub fn spells_cast_by(&self, player: PlayerId) -> u32 {
        self.spells_cast_by_player
            .get(&player)
            .copied()
            .unwrap_or(0)
    }

    /// Returns cumulative life lost by `player` this turn.
    #[must_use]
    pub fn life_lost_by(&self, player: PlayerId) -> u32 {
        self.life_lost_by_player.get(&player).copied().unwrap_or(0)
    }

    /// Returns cumulative damage dealt to `player` this turn.
    #[must_use]
    pub fn damage_dealt_to(&self, player: PlayerId) -> u32 {
        self.damage_dealt_to_player
            .get(&player)
            .copied()
            .unwrap_or(0)
    }
}

/// Composable intervening-if predicate checked at trigger creation and resolution (CR 603.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterveningIfCondition {
    /// True iff at least one creature died this turn (Morbid).
    Morbid,
    /// True iff `player` attacked with at least one creature this turn (Raid).
    Raid { player: PlayerId },
    /// True iff total spells cast this turn is at least `min_spells`.
    MinSpellsCastThisTurn(u32),
    /// True iff `player` lost at least `min_amount` life this turn.
    PlayerLostLifeThisTurn { player: PlayerId, min_amount: u32 },
    /// True iff `player` currently has life `>= min_life`.
    PlayerLifeAtLeast { player: PlayerId, min_life: i32 },
    /// True iff `player` currently has life `<= max_life`.
    PlayerLifeAtMost { player: PlayerId, max_life: i32 },
    /// True iff `object_id` is still on the battlefield.
    PermanentStillOnBattlefield(ObjectId),
    /// Logical conjunction of all nested conditions.
    All(Vec<InterveningIfCondition>),
    /// Logical disjunction of nested conditions.
    Any(Vec<InterveningIfCondition>),
}

/// Resolution verdict when checking an intervening-if trigger on resolution (CR 603.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterveningIfResolution {
    /// Condition still holds on resolution; execute trigger effect.
    Resolve,
    /// Condition ceased to hold before resolution; remove trigger without effect.
    FizzledOnResolution,
}

/// Evaluates an intervening-if condition against live game state and turn watchers.
#[must_use]
pub fn evaluate_intervening_if(
    condition: &InterveningIfCondition,
    state: &GameState,
    watchers: &TurnWatchers,
) -> bool {
    match condition {
        InterveningIfCondition::Morbid => watchers.morbid_met(),
        InterveningIfCondition::Raid { player } => watchers.raid_met(*player),
        InterveningIfCondition::MinSpellsCastThisTurn(min_spells) => {
            watchers.spells_cast_total_this_turn >= *min_spells
        }
        InterveningIfCondition::PlayerLostLifeThisTurn { player, min_amount } => {
            watchers.life_lost_by(*player) >= *min_amount
        }
        InterveningIfCondition::PlayerLifeAtLeast { player, min_life } => state
            .players
            .get(player)
            .is_some_and(|p| p.life >= *min_life),
        InterveningIfCondition::PlayerLifeAtMost { player, max_life } => state
            .players
            .get(player)
            .is_some_and(|p| p.life <= *max_life),
        InterveningIfCondition::PermanentStillOnBattlefield(obj) => {
            state.permanents.contains_key(obj)
        }
        InterveningIfCondition::All(items) => items
            .iter()
            .all(|item| evaluate_intervening_if(item, state, watchers)),
        InterveningIfCondition::Any(items) => items
            .iter()
            .any(|item| evaluate_intervening_if(item, state, watchers)),
    }
}

/// CR 603.4 trigger-creation check: returns `true` iff the trigger should be put on the stack.
#[must_use]
pub fn should_trigger_on_event(
    condition: &InterveningIfCondition,
    state: &GameState,
    watchers: &TurnWatchers,
) -> bool {
    evaluate_intervening_if(condition, state, watchers)
}

/// CR 603.4 trigger-resolution check: returns [`InterveningIfResolution::Resolve`] iff
/// the intervening-if condition still holds when the trigger attempts to resolve.
#[must_use]
pub fn resolve_triggered_with_intervening_if(
    condition: &InterveningIfCondition,
    state: &GameState,
    watchers: &TurnWatchers,
) -> InterveningIfResolution {
    if evaluate_intervening_if(condition, state, watchers) {
        InterveningIfResolution::Resolve
    } else {
        InterveningIfResolution::FizzledOnResolution
    }
}

/// Filters simultaneous pending triggers through optional CR 603.4 intervening-if conditions.
///
/// Triggers with no matching entry in `conditions` pass through unconditionally.
#[must_use]
pub fn filter_pending_triggers_with_intervening_if(
    triggers: Vec<PendingTrigger>,
    conditions: &BTreeMap<AbilityId, InterveningIfCondition>,
    state: &GameState,
    watchers: &TurnWatchers,
) -> Vec<PendingTrigger> {
    triggers
        .into_iter()
        .filter(|trig| {
            conditions
                .get(&trig.ability_id)
                .is_none_or(|cond| should_trigger_on_event(cond, state, watchers))
        })
        .collect()
}
