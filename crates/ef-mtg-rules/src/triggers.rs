//! Triggered abilities with APNAP ordering (CR 603) and replacement effects (CR 614).
//!
//! Provides deterministic APNAP trigger queuing onto the LIFO [`Stack`] and
//! typed replacement/prevention effect application (including Commander death/exile
//! redirection to the command zone under CR 903.9a).

use serde::{Deserialize, Serialize};

use crate::combat::CommanderStatus;
use crate::ids::{AbilityId, ObjectId, PlayerId};
use crate::stack::{Stack, StackItem, StackItemKind};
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
