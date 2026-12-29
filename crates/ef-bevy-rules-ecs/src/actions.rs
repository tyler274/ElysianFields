#![forbid(unsafe_code)]
//! Action queue, CR 601.2 / CR 728 staging & atomic rollback, CR 614 replacement effects,
//! and action audit records.

use std::collections::{BTreeMap, VecDeque};

use bevy::prelude::*;
use ef_layer_dependency_solver::CounterKind as SolverCounterKind;
use ef_mtg_rules::{Color, ObjectId, PlayerId, ZoneKind};
use serde::{Deserialize, Serialize};

use crate::components::RulesTarget;
use crate::turn::TurnStep;

/// Typed action submitted to the single-threaded `RulesSchedule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesAction {
    /// Plays a land card from hand onto the battlefield (CR 305.2).
    PlayLand {
        /// Acting player.
        player: PlayerId,
        /// Stable external object ID of the land in hand.
        object_id: ObjectId,
    },
    /// Taps a controlled mana source permanent for mana (CR 605).
    TapForMana {
        /// Acting player.
        player: PlayerId,
        /// Permanent to tap.
        object_id: ObjectId,
        /// Color produced.
        color: Color,
    },
    /// Casts a spell from hand or the command zone (CR 601.2, CR 903.8).
    CastSpell {
        /// Acting player.
        player: PlayerId,
        /// Spell object ID.
        object_id: ObjectId,
        /// Declared targets.
        targets: Vec<RulesTarget>,
        /// Whether cast from the command zone (adds Commander tax).
        from_command_zone: bool,
    },
    /// Passes priority to the next player in APNAP order (CR 117.3d).
    PassPriority {
        /// Acting player.
        player: PlayerId,
    },
    /// Draws a card from `player`'s library into their hand (CR 121).
    DrawCard {
        /// Drawing player.
        player: PlayerId,
    },
    /// Deals combat or non-combat damage (CR 120).
    DealDamage {
        /// Optional source permanent/spell object ID.
        source: Option<ObjectId>,
        /// Target player (mutually optional with `target_permanent`).
        target_player: Option<PlayerId>,
        /// Target creature permanent.
        target_permanent: Option<ObjectId>,
        /// Damage amount before CR 614 replacements.
        amount: u32,
        /// Whether this is combat damage.
        is_combat: bool,
        /// Whether this is commander combat damage (CR 903.10a).
        is_commander: bool,
    },
    /// Places `+1/+1` or `-1/-1` counters on a permanent.
    AddCounters {
        /// Target permanent.
        target: ObjectId,
        /// Counter kind.
        kind: SolverCounterKind,
        /// Number of counters to add.
        amount: u32,
    },
    /// Attaches an Aura or Equipment to a target permanent.
    Attach {
        /// Aura or Equipment permanent.
        attachment: ObjectId,
        /// Target permanent.
        target: ObjectId,
    },
    /// Moves an object between zones (CR 400.7 fresh identity assigned).
    MoveZone {
        /// Target object ID.
        object_id: ObjectId,
        /// Destination zone kind.
        to_zone: ZoneKind,
        /// Optional zone owner (defaults to object owner).
        owner: Option<PlayerId>,
    },
    /// Resolves the top item of the LIFO stack (CR 405.5).
    ResolveTopOfStack,
    /// Advances the turn step explicitly (e.g., after all players passed on empty stack).
    AdvanceStep,
    /// Activates a planeswalker loyalty ability (CR 306.5d, CR 606).
    ActivateLoyalty {
        /// Controlling player activating the loyalty ability.
        player: PlayerId,
        /// Planeswalker object ID.
        object_id: ObjectId,
        /// Loyalty cost delta (`+N`, `0`, or `-N`).
        delta: i32,
    },
    /// Transforms a double-faced permanent in-place (CR 712.18).
    TransformPermanent {
        /// Transforming DFC object ID.
        object_id: ObjectId,
    },
    /// Adds lore counters to a Saga permanent and triggers matching chapters (CR 714.2b).
    AdvanceSagaLore {
        /// Saga object ID.
        object_id: ObjectId,
        /// Number of lore counters to add.
        amount: u32,
    },
    /// Concedes the match (CR 104.3a).
    Concede {
        /// Conceding player.
        player: PlayerId,
    },
}

/// Queue of pending [`RulesAction`]s drained strictly one-at-a-time by `RulesSchedule`.
#[derive(Resource, Debug, Default, Clone)]
pub struct ActionQueue {
    /// FIFO queue of submitted actions.
    pub pending: VecDeque<RulesAction>,
}

impl ActionQueue {
    /// Enqueues a new action for the next `RulesSchedule` run.
    pub fn push(&mut self, action: RulesAction) {
        self.pending.push_back(action);
    }

    /// Pops the next queued action.
    pub fn pop(&mut self) -> Option<RulesAction> {
        self.pending.pop_front()
    }
}

/// Replacement rule evaluated in `RulesSet::ApplyReplacements` (CR 614).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementRule {
    /// Multiplies incoming damage by `factor` (e.g., Furnace of Rath = 2).
    MultiplyDamage {
        /// Multiplier factor.
        factor: u32,
        /// Optional filter restricting target player.
        target_player: Option<PlayerId>,
    },
    /// Prevents up to `amount` damage from the next damage event (consumed if `one_shot`).
    PreventDamage {
        /// Damage prevented.
        amount: u32,
        /// Optional filter restricting target player.
        target_player: Option<PlayerId>,
        /// Whether this shield disappears once used.
        one_shot: bool,
    },
    /// Redirects a commander heading to Graveyard/Exile into the Command Zone (CR 903.9a).
    CommanderRedirectToCommandZone,
    /// Optionally redirects a commander heading to Hand or Library into the Command Zone (CR 903.9b).
    CommanderRedirectHandOrLibrary {
        /// Optional filter restricting the rule to a specific commander owner.
        owner: Option<PlayerId>,
        /// Whether the commander's owner opts in to the redirect.
        owner_opts_in: bool,
    },
}

/// Player-chosen permanent to keep when resolving CR 704.5j legend-rule conflicts.
///
/// Keyed by `(controller, legendary_name)`. When absent or invalid, `sba_fixed_point_loop_system`
/// falls back deterministically to keeping the colliding permanent with the newest CR 613.7
/// timestamp.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct LegendRuleChoices {
    /// External [`ObjectId`] chosen to remain on the battlefield per `(controller, name)`.
    pub keep_by_name: BTreeMap<(PlayerId, String), ObjectId>,
}

/// Active CR 614 replacement effects registry.
#[derive(Resource, Debug, Default, Clone)]
pub struct ReplacementRegistry {
    /// Ordered replacement rules applied in registration order.
    pub rules: Vec<ReplacementRule>,
    /// Count of replacements applied this session.
    pub applications: u64,
}

/// In-flight action staging context passed between `ValidateAction` -> `ApplyReplacements` -> `CommitAction`.
#[derive(Resource, Debug, Default, Clone)]
pub struct StagedAction {
    /// Action currently being processed (cleared if validation failed and rolled back).
    pub current: Option<RulesAction>,
    /// Whether the staged action was rejected during CR 601.2 / 728 validation.
    pub rejected_reason: Option<String>,
    /// Number of replacements applied to the current action.
    pub replacements_applied: u32,
    /// Pre-action player snapshot used to guarantee zero mutation on illegal-cast rollback.
    pub rollback_snapshot: Option<StagingRollbackSnapshot>,
}

/// Minimal atomic snapshot captured prior to CR 601.2 casting validation so illegal casts
/// roll back cleanly per CR 728.1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagingRollbackSnapshot {
    /// Mana pool snapshots per player.
    pub mana_pools: BTreeMap<PlayerId, ef_mtg_rules::ManaPool>,
    /// Life totals per player.
    pub life_totals: BTreeMap<PlayerId, i32>,
    /// Land drops used per player.
    pub land_drops_used: BTreeMap<PlayerId, u32>,
    /// Commander tax values per external object ID.
    pub commander_taxes: BTreeMap<ObjectId, u32>,
    /// Step before action.
    pub step: TurnStep,
    /// Priority holder before action.
    pub priority_holder: Option<PlayerId>,
    /// Consecutive passes before action.
    pub consecutive_passes: usize,
}

/// Outcome record appended to [`ActionAuditLog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAuditEntry {
    /// Whether the action was committed (`true`) or rolled back (`false`).
    pub accepted: bool,
    /// Action description.
    pub action: RulesAction,
    /// Comprehensive Rules citation when rejected.
    pub citation: Option<String>,
    /// Human-readable failure explanation when rejected.
    pub reason: Option<String>,
    /// Number of CR 614 replacements applied when accepted.
    pub replacements_applied: u32,
}

/// Audit log of all accepted and rejected actions processed by `RulesSchedule`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAuditLog {
    /// Ordered history of action outcomes.
    pub entries: Vec<ActionAuditEntry>,
    /// Total count of illegal actions rolled back per CR 728.1.
    pub rollbacks: u64,
}
