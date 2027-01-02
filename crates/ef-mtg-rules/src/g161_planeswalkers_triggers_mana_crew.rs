//! Wave G161.3 clean-room rules parity module covering:
//! - Planeswalker loyalty abilities, Chain Veil extra activations, combat damage,
//!   and CR 704.5i zero-loyalty SBAs (CR 306 / CR 606), reusing [`crate::planeswalker`].
//! - Triggered ability ordering, intervening-if checks at trigger and resolution, and
//!   LKI dies/LTB triggers across 4-player APNAP (CR 603.4 / CR 603.10), reusing
//!   [`crate::triggers`].
//! - Mana pool emptying, spend-restricted mana, non-emptying/converting pools, London
//!   Mulligan, and extra land drops (CR 106 / CR 103.5 / CR 305.2), reusing [`crate::mana`].
//! - Crew/Saddle Vehicles and Mounts, animated-Equipment detachment SBA, and Aura
//!   illegal-target/protection detachment SBA (CR 301.5c / CR 301.7 / CR 702.122 /
//!   CR 702.171 / CR 704.5m-n), reusing [`crate::zones`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{AbilityId, ObjectId, PlayerId};
use crate::mana::{Color, ManaCost, ManaError, ManaSymbol, ManaUnit};
use crate::stack::{Stack, StackItemKind};
use crate::state::GameState;
use crate::triggers::{
    InterveningIfCondition, InterveningIfResolution, PendingTrigger, TriggerTiming, TriggeredEntry,
    TurnWatchers, push_triggers_apnap, resolve_triggered_with_intervening_if,
    should_trigger_on_event,
};
use crate::turn::{Phase, TurnOrder};
use crate::zones::{
    AttachmentKind, AttachmentRegistry, AttachmentUnattachReason, UnattachSba, ZoneKind,
};

// Re-export existing planeswalker, trigger, mana, and attachment primitives.
pub use crate::planeswalker::{
    LoyaltyAbilitySpec, LoyaltyActivationContext, LoyaltyActivationError, LoyaltyChangeOutcome,
    PlaneswalkerState, PlaneswalkerZeroLoyaltySba, RULE_PLANESWALKER_ZERO_LOYALTY,
    apply_planeswalker_zero_loyalty_sbas, check_planeswalker_zero_loyalty_sbas,
};
pub use crate::triggers::{
    evaluate_intervening_if, filter_pending_triggers_with_intervening_if, queue_triggers_apnap,
};
pub use crate::zones::{AttachmentError, AttachmentRecord};

// ---------------------------------------------------------------------------
// 1. Planeswalker Loyalty, Chain Veil Extra Activation & 0-Loyalty SBA
// ---------------------------------------------------------------------------

/// Planeswalker wrapper adding Chain Veil / Oath of Teferi extra loyalty activation support
/// on top of [`PlaneswalkerState`] (CR 306, CR 606.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainVeilPlaneswalker {
    /// Underlying planeswalker loyalty state.
    pub inner: PlaneswalkerState,
    /// Number of loyalty activations performed so far this turn.
    pub activations_this_turn: u32,
    /// Extra loyalty activations granted this turn (e.g. The Chain Veil / Oath of Teferi).
    pub extra_activations_granted: u32,
}

impl ChainVeilPlaneswalker {
    /// Creates a new planeswalker starting with `starting_loyalty` counters.
    #[must_use]
    pub const fn new(starting_loyalty: u32) -> Self {
        Self {
            inner: PlaneswalkerState::new(starting_loyalty),
            activations_this_turn: 0,
            extra_activations_granted: 0,
        }
    }

    /// Grants `count` additional loyalty activations for the current turn.
    pub fn grant_extra_activations(&mut self, count: u32) {
        self.extra_activations_granted = self.extra_activations_granted.saturating_add(count);
    }

    /// Returns how many loyalty activations remain available this turn.
    #[must_use]
    pub const fn remaining_activations(&self) -> u32 {
        let allowance = 1u32.saturating_add(self.extra_activations_granted);
        allowance.saturating_sub(self.activations_this_turn)
    }

    /// Activates a loyalty ability honoring CR 306.5d, CR 606.3 (plus extra grants),
    /// and CR 606.6 affordability checks.
    pub fn activate_with_allowance(
        &mut self,
        ctx: LoyaltyActivationContext,
        delta: i32,
    ) -> Result<LoyaltyChangeOutcome, LoyaltyActivationError> {
        if ctx.actor != ctx.controller {
            return Err(LoyaltyActivationError::NotController {
                object_id: ctx.object_id,
                expected: ctx.controller,
                actual: ctx.actor,
            });
        }
        let is_main = matches!(ctx.phase, Phase::PrecombatMain | Phase::PostcombatMain);
        if ctx.actor != ctx.active_player || !is_main || !ctx.stack_empty {
            return Err(LoyaltyActivationError::NotSorcerySpeed {
                active_player: ctx.active_player,
                phase: ctx.phase,
                stack_empty: ctx.stack_empty,
            });
        }
        if self.remaining_activations() == 0 {
            return Err(LoyaltyActivationError::AlreadyActivatedThisTurn {
                object_id: ctx.object_id,
            });
        }
        // Temporarily clear inner single-use flag so PlaneswalkerState validates cost/overflow.
        let prev_flag = self.inner.loyalty_activated_this_turn;
        self.inner.loyalty_activated_this_turn = false;
        let outcome = self.inner.activate_loyalty(ctx, delta);
        match outcome {
            Ok(ok) => {
                self.activations_this_turn = self.activations_this_turn.saturating_add(1);
                Ok(ok)
            }
            Err(err) => {
                self.inner.loyalty_activated_this_turn = prev_flag;
                Err(err)
            }
        }
    }

    /// Resets per-turn activation counters and extra grants for a new turn.
    pub const fn reset_turn_activations(&mut self) {
        self.inner.reset_turn_activation();
        self.activations_this_turn = 0;
        self.extra_activations_granted = 0;
    }

    /// Returns `true` when loyalty has dropped to zero (CR 704.5i).
    #[must_use]
    pub const fn is_zero_loyalty(&self) -> bool {
        self.inner.is_zero_loyalty()
    }
}

/// Summary returned when combat or noncombat damage is dealt to a planeswalker (CR 306.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerDamageOutcome {
    /// Planeswalker object ID.
    pub planeswalker_id: ObjectId,
    /// Damage applied (may saturate remaining loyalty to 0).
    pub damage_applied: u32,
    /// Loyalty counters remaining after damage.
    pub remaining_loyalty: u32,
    /// `true` when CR 704.5i requires moving the planeswalker to its owner's graveyard.
    pub triggers_zero_loyalty_sba: bool,
}

/// Applies combat or redirected damage to a planeswalker and reports CR 704.5i SBA status.
pub fn resolve_planeswalker_combat_damage(
    pw: &mut ChainVeilPlaneswalker,
    planeswalker_id: ObjectId,
    damage: u32,
) -> PlaneswalkerDamageOutcome {
    let remaining_loyalty = pw.inner.apply_damage(damage);
    PlaneswalkerDamageOutcome {
        planeswalker_id,
        damage_applied: damage,
        remaining_loyalty,
        triggers_zero_loyalty_sba: remaining_loyalty == 0,
    }
}

/// Evaluates whether a single planeswalker triggers CR 704.5i zero-loyalty SBA.
#[must_use]
pub fn check_single_planeswalker_sba(
    planeswalker_id: ObjectId,
    controller: PlayerId,
    pw: &ChainVeilPlaneswalker,
) -> Option<PlaneswalkerZeroLoyaltySba> {
    if pw.is_zero_loyalty() {
        Some(PlaneswalkerZeroLoyaltySba {
            object_id: planeswalker_id,
            controller,
            rule: RULE_PLANESWALKER_ZERO_LOYALTY,
        })
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// 2. Intervening-If, LKI Dies/LTB Triggers & 4-Player APNAP (CR 603.4, 603.10)
// ---------------------------------------------------------------------------

/// Last-known-information snapshot captured immediately before a permanent leaves play
/// (CR 603.10 / CR 608.2h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LkiPermanentSnapshot {
    /// Object ID of the permanent that moved zones.
    pub object_id: ObjectId,
    /// Owner of the card.
    pub owner: PlayerId,
    /// Controller immediately prior to leaving the battlefield.
    pub controller: PlayerId,
    /// Last known power on the battlefield (if creature).
    pub power: i32,
    /// Last known toughness on the battlefield (if creature).
    pub toughness: i32,
    /// Total counters present immediately before leaving the battlefield.
    pub counter_total: u32,
    /// Origin zone (normally `ZoneKind::Battlefield`).
    pub left_from: ZoneKind,
    /// Destination zone (`ZoneKind::Graveyard`, `ZoneKind::Exile`, etc.).
    pub entered_zone: ZoneKind,
}

/// Category of look-back-in-time triggered ability (CR 603.10a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LkiTriggerKind {
    /// Dies trigger (battlefield -> graveyard).
    Dies,
    /// Leaves-the-battlefield trigger (battlefield -> any other zone).
    LeavesBattlefield,
}

/// Event tying a look-back-in-time snapshot to a triggered ability definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LkiTriggerEvent {
    /// Captured last-known-information snapshot.
    pub snapshot: LkiPermanentSnapshot,
    /// LKI trigger classification.
    pub kind: LkiTriggerKind,
    /// Triggered ability identifier.
    pub ability_id: AbilityId,
    /// Deterministic controller ordering hint.
    pub order_hint: u32,
}

/// Builds a [`PendingTrigger`] from an LKI event, using the snapshot's controller rather
/// than post-change ownership (CR 603.10a). Returns `None` if the zone change does not match
/// the trigger kind.
#[must_use]
pub fn build_lki_trigger(event: &LkiTriggerEvent) -> Option<PendingTrigger> {
    let timing = match event.kind {
        LkiTriggerKind::Dies => {
            if event.snapshot.left_from != ZoneKind::Battlefield
                || event.snapshot.entered_zone != ZoneKind::Graveyard
            {
                return None;
            }
            TriggerTiming::Dies
        }
        LkiTriggerKind::LeavesBattlefield => {
            if event.snapshot.left_from != ZoneKind::Battlefield
                || event.snapshot.entered_zone == ZoneKind::Battlefield
            {
                return None;
            }
            TriggerTiming::Custom("leaves_battlefield".to_owned())
        }
    };
    Some(PendingTrigger {
        source: event.snapshot.object_id,
        controller: event.snapshot.controller,
        ability_id: event.ability_id,
        timing,
        order_hint: event.order_hint,
    })
}

/// Pending trigger optionally gated by a CR 603.4 intervening-if clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterveningIfTriggerSpec {
    /// Trigger candidate.
    pub pending: PendingTrigger,
    /// Optional intervening-if condition checked at trigger time and resolution.
    pub condition: Option<InterveningIfCondition>,
}

/// Result of popping and resolving one triggered ability from the LIFO stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnapResolutionOutcome {
    /// Stack item object ID popped.
    pub stack_item_id: ObjectId,
    /// Source permanent object ID.
    pub source: ObjectId,
    /// Controller of the triggered ability.
    pub controller: PlayerId,
    /// Ability identifier.
    pub ability_id: AbilityId,
    /// CR 603.4 resolution verdict.
    pub resolution: InterveningIfResolution,
}

/// Filters simultaneous triggers by their CR 603.4 intervening-if clauses at trigger time,
/// pushes surviving triggers in APNAP order onto `stack`, and returns the map of stack-item
/// conditions to re-check upon LIFO resolution.
pub fn stack_intervening_if_apnap(
    stack: &mut Stack,
    turn_order: &TurnOrder,
    active_player: PlayerId,
    specs: Vec<InterveningIfTriggerSpec>,
    state: &GameState,
    watchers: &TurnWatchers,
    next_object_id: &mut u64,
) -> (
    Vec<TriggeredEntry>,
    BTreeMap<ObjectId, InterveningIfCondition>,
) {
    type TriggerCondKey = (ObjectId, PlayerId, AbilityId);
    type TriggerCondEntry = (u32, Option<InterveningIfCondition>);
    let mut cond_lists: BTreeMap<TriggerCondKey, Vec<TriggerCondEntry>> = BTreeMap::new();
    let mut eligible = Vec::new();
    for spec in specs {
        let passes = spec
            .condition
            .as_ref()
            .is_none_or(|cond| should_trigger_on_event(cond, state, watchers));
        if passes {
            cond_lists
                .entry((
                    spec.pending.source,
                    spec.pending.controller,
                    spec.pending.ability_id,
                ))
                .or_default()
                .push((spec.pending.order_hint, spec.condition));
            eligible.push(spec.pending);
        }
    }

    // Sort stably per (source, controller, ability_id) so equal order_hint
    // triggers preserve distinct intervening-if conditions 1-to-1.
    for list in cond_lists.values_mut() {
        list.sort_by_key(|(hint, _)| *hint);
    }

    let entries = push_triggers_apnap(stack, turn_order, active_player, eligible, next_object_id);
    let mut by_stack_id = BTreeMap::new();
    let mut used_counts: BTreeMap<(ObjectId, PlayerId, AbilityId), usize> = BTreeMap::new();
    for entry in &entries {
        if let StackItemKind::TriggeredAbility {
            source,
            controller,
            ability_id,
        } = entry.stack_item.kind
        {
            let key = (source, controller, ability_id);
            let idx_slot = used_counts.entry(key).or_insert(0);
            let cond_opt = cond_lists
                .get(&key)
                .and_then(|v| v.get(*idx_slot))
                .and_then(|(_, cond)| cond.as_ref());
            *idx_slot = idx_slot.saturating_add(1);
            if let Some(cond) = cond_opt {
                let _ = by_stack_id.insert(entry.stack_item.id, cond.clone());
            }
        }
    }
    (entries, by_stack_id)
}

/// Pops the top triggered ability from the LIFO stack and re-checks its CR 603.4
/// intervening-if condition against live state and watchers.
pub fn resolve_next_apnap_trigger(
    stack: &mut Stack,
    conditions: &BTreeMap<ObjectId, InterveningIfCondition>,
    state: &GameState,
    watchers: &TurnWatchers,
) -> Option<ApnapResolutionOutcome> {
    let item = stack.pop()?;
    let StackItemKind::TriggeredAbility {
        source,
        controller,
        ability_id,
    } = item.kind
    else {
        return None;
    };
    let resolution = match conditions.get(&item.id) {
        Some(cond) => resolve_triggered_with_intervening_if(cond, state, watchers),
        None => InterveningIfResolution::Resolve,
    };
    Some(ApnapResolutionOutcome {
        stack_item_id: item.id,
        source,
        controller,
        ability_id,
        resolution,
    })
}

// ---------------------------------------------------------------------------
// 3. Mana Restrictions, Non-Emptying Pools, London Mulligan & Land Drops
// ---------------------------------------------------------------------------

/// Spending restriction attached to a unit of mana in a pool (CR 106.6).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ManaSpendRestriction {
    /// Usable on any spell or ability.
    #[default]
    Unrestricted,
    /// Usable only on creature spells (e.g. Cavern-style mana).
    CreaturesOnly,
    /// Usable only on artifact spells (e.g. Renowned Weaponsmith / Workshop mana).
    ArtifactsOnly,
    /// Usable only on instant or sorcery spells.
    InstantsAndSorceriesOnly,
    /// Usable only on colorless spells.
    ColorlessSpellsOnly,
}

/// Step-boundary emptying rule for a mana bucket (CR 500.4 / Kruphix / Horizon Stone).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ManaPersistence {
    /// Empties at the end of each step or phase (standard CR 500.4).
    #[default]
    EmptiesAtStepEnd,
    /// Retained across steps and phases (e.g. Omnath, Locus of Mana).
    PersistsAcrossSteps,
    /// Converts to colorless instead of emptying (e.g. Kruphix / Horizon Stone).
    ConvertsToColorlessAtStepEnd,
}

/// Category tag describing a spell being paid from [`ExtendedManaPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellCategory {
    /// Creature spell.
    Creature,
    /// Artifact spell.
    Artifact,
    /// Instant or sorcery spell.
    InstantOrSorcery,
    /// Colorless spell.
    ColorlessSpell,
    /// Other permanent spell (enchantment, planeswalker, battle).
    OtherPermanent,
}

impl ManaSpendRestriction {
    /// Returns `true` if mana with this restriction may be spent on a spell carrying `categories`.
    #[must_use]
    pub fn allows_spell(self, categories: &[SpellCategory]) -> bool {
        match self {
            Self::Unrestricted => true,
            Self::CreaturesOnly => categories.contains(&SpellCategory::Creature),
            Self::ArtifactsOnly => categories.contains(&SpellCategory::Artifact),
            Self::InstantsAndSorceriesOnly => categories.contains(&SpellCategory::InstantOrSorcery),
            Self::ColorlessSpellsOnly => categories.contains(&SpellCategory::ColorlessSpell),
        }
    }
}

/// Key identifying a merged mana bucket in [`ExtendedManaPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ManaBucketKey {
    /// Color or colorless unit (ordered explicitly via `unit_rank`).
    pub unit_rank: u8,
    /// Spending restriction.
    pub restriction: ManaSpendRestriction,
    /// Step-end persistence policy.
    pub persistence: ManaPersistence,
}

impl ManaBucketKey {
    /// Creates a deterministic bucket key.
    #[must_use]
    pub const fn new(
        unit: ManaUnit,
        restriction: ManaSpendRestriction,
        persistence: ManaPersistence,
    ) -> Self {
        let unit_rank = match unit {
            ManaUnit::Colored(Color::White) => 0,
            ManaUnit::Colored(Color::Blue) => 1,
            ManaUnit::Colored(Color::Black) => 2,
            ManaUnit::Colored(Color::Red) => 3,
            ManaUnit::Colored(Color::Green) => 4,
            ManaUnit::Colorless => 5,
        };
        Self {
            unit_rank,
            restriction,
            persistence,
        }
    }

    /// Converts the numeric rank back into a [`ManaUnit`].
    #[must_use]
    pub const fn unit(self) -> ManaUnit {
        match self.unit_rank {
            0 => ManaUnit::Colored(Color::White),
            1 => ManaUnit::Colored(Color::Blue),
            2 => ManaUnit::Colored(Color::Black),
            3 => ManaUnit::Colored(Color::Red),
            4 => ManaUnit::Colored(Color::Green),
            _ => ManaUnit::Colorless,
        }
    }
}

/// Single JSON-safe mana bucket entry for serialization and diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaBucketEntry {
    /// Mana unit.
    pub unit: ManaUnit,
    /// Available units in this bucket.
    pub amount: u32,
    /// Spending restriction.
    pub restriction: ManaSpendRestriction,
    /// Step-end persistence rule.
    pub persistence: ManaPersistence,
}

/// Extended mana pool supporting spend restrictions and non-emptying/converting mana.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedManaPool {
    entries: Vec<ManaBucketEntry>,
}

impl ExtendedManaPool {
    /// Creates an empty extended mana pool.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `amount` mana with the given restriction and persistence policy.
    pub fn add(
        &mut self,
        unit: ManaUnit,
        amount: u32,
        restriction: ManaSpendRestriction,
        persistence: ManaPersistence,
    ) {
        if amount == 0 {
            return;
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| {
            e.unit == unit && e.restriction == restriction && e.persistence == persistence
        }) {
            existing.amount = existing.amount.saturating_add(amount);
        } else {
            self.entries.push(ManaBucketEntry {
                unit,
                amount,
                restriction,
                persistence,
            });
            self.entries
                .sort_by_key(|e| ManaBucketKey::new(e.unit, e.restriction, e.persistence));
        }
    }

    /// Returns total mana across all buckets.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.entries
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.amount))
    }

    /// Returns total mana of `unit` across all buckets.
    #[must_use]
    pub fn amount_of(&self, unit: ManaUnit) -> u32 {
        self.entries
            .iter()
            .filter(|e| e.unit == unit)
            .fold(0u32, |acc, e| acc.saturating_add(e.amount))
    }

    /// Applies step/phase boundary emptying rules (CR 500.4).
    pub fn on_step_end(&mut self) {
        let mut next = Self::new();
        for entry in &self.entries {
            match entry.persistence {
                ManaPersistence::EmptiesAtStepEnd => {}
                ManaPersistence::PersistsAcrossSteps => {
                    next.add(
                        entry.unit,
                        entry.amount,
                        entry.restriction,
                        entry.persistence,
                    );
                }
                ManaPersistence::ConvertsToColorlessAtStepEnd => {
                    next.add(
                        ManaUnit::Colorless,
                        entry.amount,
                        entry.restriction,
                        ManaPersistence::PersistsAcrossSteps,
                    );
                }
            }
        }
        *self = next;
    }

    /// Atomically pays `cost` for a spell carrying `categories`, spending matching restricted
    /// buckets before unrestricted buckets.
    pub fn spend_for_spell(
        &mut self,
        cost: &ManaCost,
        categories: &[SpellCategory],
    ) -> Result<(), ManaError> {
        let mut working = self.clone();
        // Keep only buckets eligible for this spell while paying; preserve ineligible buckets untouched.
        let mut required_colors: BTreeMap<Color, u32> = BTreeMap::new();
        let mut required_colorless = 0u32;
        let mut required_generic = 0u32;
        let mut hybrids = Vec::new();

        for &sym in &cost.symbols {
            match sym {
                ManaSymbol::Generic(n) => {
                    required_generic =
                        required_generic.checked_add(n).ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colorless => {
                    required_colorless = required_colorless
                        .checked_add(1)
                        .ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    let slot = required_colors.entry(c).or_insert(0);
                    *slot = slot.checked_add(1).ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Hybrid(a, b) => hybrids.push((a, b)),
                ManaSymbol::VariableX => {}
            }
        }

        // Pay colored symbols (restricted matching first, then unrestricted).
        for (color, req) in required_colors {
            let drained = drain_matching(
                &mut working.entries,
                Some(ManaUnit::Colored(color)),
                req,
                categories,
            );
            if drained < req {
                return Err(ManaError::InsufficientColored {
                    color,
                    required: req,
                    available: drained,
                });
            }
        }

        // Pay strictly colorless symbols.
        if required_colorless > 0 {
            let drained = drain_matching(
                &mut working.entries,
                Some(ManaUnit::Colorless),
                required_colorless,
                categories,
            );
            if drained < required_colorless {
                return Err(ManaError::InsufficientColorless {
                    required: required_colorless,
                    available: drained,
                });
            }
        }

        // Pay hybrid symbols deterministically.
        for (first, second) in hybrids {
            if drain_matching(
                &mut working.entries,
                Some(ManaUnit::Colored(first)),
                1,
                categories,
            ) == 1
            {
                continue;
            }
            if drain_matching(
                &mut working.entries,
                Some(ManaUnit::Colored(second)),
                1,
                categories,
            ) == 1
            {
                continue;
            }
            return Err(ManaError::InsufficientHybrid { first, second });
        }

        // Pay generic mana (restricted matching first, then unrestricted).
        if required_generic > 0 {
            let drained = drain_matching(&mut working.entries, None, required_generic, categories);
            if drained < required_generic {
                return Err(ManaError::InsufficientGeneric {
                    required: required_generic,
                    available: drained,
                });
            }
        }

        working.entries.retain(|e| e.amount > 0);
        *self = working;
        Ok(())
    }
}

fn drain_matching(
    entries: &mut [ManaBucketEntry],
    unit_filter: Option<ManaUnit>,
    needed: u32,
    categories: &[SpellCategory],
) -> u32 {
    let mut remaining = needed;
    // Pass 1: restricted buckets that allow this spell. Pass 2: unrestricted buckets.
    for want_restricted in [true, false] {
        for entry in entries.iter_mut() {
            if remaining == 0 {
                return needed;
            }
            if entry.amount == 0 {
                continue;
            }
            if let Some(target_unit) = unit_filter
                && entry.unit != target_unit
            {
                continue;
            }
            let is_restricted = entry.restriction != ManaSpendRestriction::Unrestricted;
            if is_restricted != want_restricted || !entry.restriction.allows_spell(categories) {
                continue;
            }
            let take = entry.amount.min(remaining);
            entry.amount -= take;
            remaining -= take;
        }
    }
    needed - remaining
}

/// Errors emitted during London Mulligan transitions (CR 103.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MulliganError {
    /// Opening hand has already been kept.
    #[error("hand has already been kept")]
    AlreadyKept,
    /// Hand has fewer than 7 cards required to draw, or library is empty.
    #[error("cannot mulligan after reaching zero library cards")]
    LibraryEmpty,
    /// Wrong number of cards selected to put on the bottom of the library.
    #[error("expected {expected} bottom cards for mulligan count, got {actual}")]
    WrongBottomCount { expected: usize, actual: usize },
    /// Duplicate or out-of-range hand index supplied to `keep_and_bottom`.
    #[error("invalid or duplicate hand index {index}")]
    InvalidHandIndex { index: usize },
}

/// Deterministic London Mulligan state machine (CR 103.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LondonMulliganState {
    /// Current hand (top draw appends to end).
    pub hand: Vec<ObjectId>,
    /// Current library (index 0 is bottom, last element is top).
    pub library: Vec<ObjectId>,
    /// Number of mulligans taken so far.
    pub mulligans_taken: u32,
    /// Whether the player has finalized keeping their hand.
    pub kept: bool,
}

impl LondonMulliganState {
    /// Starts an opening hand by drawing up to 7 cards from the top of `library`.
    #[must_use]
    pub fn start(mut library: Vec<ObjectId>) -> Self {
        let mut hand = Vec::with_capacity(7);
        for _ in 0..7 {
            if let Some(card) = library.pop() {
                hand.push(card);
            }
        }
        Self {
            hand,
            library,
            mulligans_taken: 0,
            kept: false,
        }
    }

    /// Takes a London Mulligan: returns hand to library, performs a deterministic shuffle
    /// rotation keyed by mulligan count, and redraws up to 7 cards (CR 103.5).
    pub fn mulligan(&mut self) -> Result<u32, MulliganError> {
        if self.kept {
            return Err(MulliganError::AlreadyKept);
        }
        self.library.append(&mut self.hand);
        if self.library.is_empty() {
            return Err(MulliganError::LibraryEmpty);
        }
        self.mulligans_taken = self.mulligans_taken.saturating_add(1);
        let len = self.library.len();
        let rot = (self.mulligans_taken as usize).saturating_mul(3) % len;
        self.library.rotate_left(rot);
        for _ in 0..7 {
            if let Some(card) = self.library.pop() {
                self.hand.push(card);
            }
        }
        Ok(self.mulligans_taken)
    }

    /// Keeps the current hand and puts exactly `mulligans_taken` cards (capped at hand size)
    /// onto the bottom of the library in the provided order (CR 103.5).
    pub fn keep_and_bottom(&mut self, bottom_indices: &[usize]) -> Result<(), MulliganError> {
        if self.kept {
            return Err(MulliganError::AlreadyKept);
        }
        let expected = (self.mulligans_taken as usize).min(self.hand.len());
        if bottom_indices.len() != expected {
            return Err(MulliganError::WrongBottomCount {
                expected,
                actual: bottom_indices.len(),
            });
        }
        let mut seen = BTreeSet::new();
        for &idx in bottom_indices {
            if idx >= self.hand.len() || !seen.insert(idx) {
                return Err(MulliganError::InvalidHandIndex { index: idx });
            }
        }
        let mut bottomed = Vec::with_capacity(expected);
        for &idx in bottom_indices {
            bottomed.push(self.hand[idx]);
        }
        let mut kept_hand = Vec::with_capacity(self.hand.len() - expected);
        for (idx, card) in self.hand.iter().copied().enumerate() {
            if !seen.contains(&idx) {
                kept_hand.push(card);
            }
        }
        // Bottomed cards go to index 0 (bottom of library).
        let mut new_library = bottomed;
        new_library.append(&mut self.library);
        self.library = new_library;
        self.hand = kept_hand;
        self.kept = true;
        Ok(())
    }
}

/// Errors emitted when attempting to play a land (CR 305.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LandDropError {
    /// Land drops may only be taken by the active player at sorcery speed (CR 305.2).
    #[error("cannot play a land outside active player's sorcery-speed main phase")]
    NotSorcerySpeed,
    /// No land drops remain this turn.
    #[error("no land drops remaining this turn")]
    NoLandDropsRemaining,
}

/// Tracks base and extra per-turn land drop allowances (CR 305.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandDropTracker {
    /// Base per-turn allowance (normally `1`).
    pub base_allowance: u32,
    /// Extra land drops granted this turn (e.g. Exploration / Azusa).
    pub extra_allowance: u32,
    /// Land drops already consumed this turn.
    pub lands_played_this_turn: u32,
}

impl Default for LandDropTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl LandDropTracker {
    /// Creates a standard tracker with 1 base land drop per turn.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            base_allowance: 1,
            extra_allowance: 0,
            lands_played_this_turn: 0,
        }
    }

    /// Grants `count` additional land drops for the current turn.
    pub fn grant_extra(&mut self, count: u32) {
        self.extra_allowance = self.extra_allowance.saturating_add(count);
    }

    /// Returns total remaining land drops for this turn.
    #[must_use]
    pub const fn remaining(&self) -> u32 {
        self.base_allowance
            .saturating_add(self.extra_allowance)
            .saturating_sub(self.lands_played_this_turn)
    }

    /// Attempts to consume one land drop under CR 305.2 timing and allowance guards.
    pub fn try_play_land(
        &mut self,
        is_active_player: bool,
        sorcery_speed: bool,
    ) -> Result<u32, LandDropError> {
        if !is_active_player || !sorcery_speed {
            return Err(LandDropError::NotSorcerySpeed);
        }
        if self.remaining() == 0 {
            return Err(LandDropError::NoLandDropsRemaining);
        }
        self.lands_played_this_turn = self.lands_played_this_turn.saturating_add(1);
        Ok(self.remaining())
    }

    /// Resets turn-scoped land drop counters (retains `base_allowance`).
    pub const fn reset_for_new_turn(&mut self) {
        self.extra_allowance = 0;
        self.lands_played_this_turn = 0;
    }
}

// ---------------------------------------------------------------------------
// 4. Crew / Saddle Vehicles & Mounts, Animated-Equipment & Aura Detach SBAs
// ---------------------------------------------------------------------------

/// Candidate creature inspected for Crew (CR 702.122) or Saddle (CR 702.171) payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewCandidate {
    /// Creature object ID.
    pub object_id: ObjectId,
    /// Current effective power (negative values contribute `0`, CR 107.1b).
    pub power: i32,
    /// Whether the candidate is currently tapped.
    pub tapped: bool,
    /// Whether the candidate is currently a creature.
    pub is_creature: bool,
    /// Whether the candidate has summoning sickness (allowed for Crew/Saddle!).
    pub summoning_sick: bool,
}

/// Errors emitted when activating Crew (CR 702.122) or Saddle (CR 702.171).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CrewError {
    /// Saddle may only be activated as a sorcery (CR 702.171a).
    #[error("saddle may only be activated by the active player at sorcery speed")]
    NotSorcerySpeed,
    /// Duplicate creature supplied in the tap payment list.
    #[error("duplicate creature {object_id} supplied")]
    DuplicateCandidate { object_id: ObjectId },
    /// Vehicle or Mount cannot tap itself to pay its own Crew or Saddle cost (CR 702.122a / 702.171a).
    #[error("permanent {object_id} cannot tap itself to pay its own cost")]
    SelfTap { object_id: ObjectId },
    /// Candidate is not a creature.
    #[error("object {object_id} is not a creature")]
    NotCreature { object_id: ObjectId },
    /// Candidate is already tapped and cannot be tapped as a cost.
    #[error("creature {object_id} is already tapped")]
    AlreadyTapped { object_id: ObjectId },
    /// Total positive power of supplied creatures is below the required threshold.
    #[error("insufficient power: required {required}, provided {provided}")]
    InsufficientPower { required: u32, provided: u32 },
}

fn validate_tap_power_cost(
    source_id: ObjectId,
    candidates: &[CrewCandidate],
    required_power: u32,
) -> Result<Vec<ObjectId>, CrewError> {
    let mut seen = BTreeSet::new();
    let mut total_power = 0u32;
    let mut tapped_ids = Vec::with_capacity(candidates.len());

    for cand in candidates {
        if cand.object_id == source_id {
            return Err(CrewError::SelfTap {
                object_id: source_id,
            });
        }
        if !seen.insert(cand.object_id) {
            return Err(CrewError::DuplicateCandidate {
                object_id: cand.object_id,
            });
        }
        if !cand.is_creature {
            return Err(CrewError::NotCreature {
                object_id: cand.object_id,
            });
        }
        if cand.tapped {
            return Err(CrewError::AlreadyTapped {
                object_id: cand.object_id,
            });
        }
        if cand.power > 0 {
            total_power = total_power.saturating_add(cand.power as u32);
        }
        tapped_ids.push(cand.object_id);
    }

    if total_power < required_power {
        return Err(CrewError::InsufficientPower {
            required: required_power,
            provided: total_power,
        });
    }
    Ok(tapped_ids)
}

/// Runtime state for a Vehicle artifact with Crew N (CR 301.7, CR 702.122).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VehicleState {
    /// Vehicle object ID.
    pub object_id: ObjectId,
    /// Required total power to crew.
    pub crew_value: u32,
    /// Whether the Vehicle is currently an artifact creature until end of turn.
    pub crewed_this_turn: bool,
}

impl VehicleState {
    /// Creates an uncrewed Vehicle requiring `crew_value` total power.
    #[must_use]
    pub const fn new(object_id: ObjectId, crew_value: u32) -> Self {
        Self {
            object_id,
            crew_value,
            crewed_this_turn: false,
        }
    }

    /// Activates Crew at instant speed (summoning-sick creatures may tap, CR 702.122a).
    pub fn crew(&mut self, candidates: &[CrewCandidate]) -> Result<Vec<ObjectId>, CrewError> {
        let tapped = validate_tap_power_cost(self.object_id, candidates, self.crew_value)?;
        self.crewed_this_turn = true;
        Ok(tapped)
    }

    /// Clears crewed status at the cleanup step.
    pub const fn clear_end_of_turn(&mut self) {
        self.crewed_this_turn = false;
    }
}

/// Runtime state for a Mount creature with Saddle N (CR 702.171).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountState {
    /// Mount object ID.
    pub object_id: ObjectId,
    /// Required total power to saddle.
    pub saddle_value: u32,
    /// Whether the Mount is currently saddled until end of turn.
    pub saddled_this_turn: bool,
}

impl MountState {
    /// Creates an unsaddled Mount requiring `saddle_value` total power.
    #[must_use]
    pub const fn new(object_id: ObjectId, saddle_value: u32) -> Self {
        Self {
            object_id,
            saddle_value,
            saddled_this_turn: false,
        }
    }

    /// Activates Saddle at sorcery speed (summoning-sick creatures may tap, CR 702.171a).
    pub fn saddle(
        &mut self,
        candidates: &[CrewCandidate],
        is_active_player: bool,
        sorcery_speed: bool,
    ) -> Result<Vec<ObjectId>, CrewError> {
        if !is_active_player || !sorcery_speed {
            return Err(CrewError::NotSorcerySpeed);
        }
        let tapped = validate_tap_power_cost(self.object_id, candidates, self.saddle_value)?;
        self.saddled_this_turn = true;
        Ok(tapped)
    }

    /// Clears saddled status at the cleanup step.
    pub const fn clear_end_of_turn(&mut self) {
        self.saddled_this_turn = false;
    }
}

/// Bundled battlefield snapshot for Wave I attachment SBA evaluation (CR 301.5c, CR 704.5m-n).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentSbaSnapshot {
    /// Attachment permanents currently on the battlefield.
    pub present_attachments: BTreeSet<ObjectId>,
    /// Valid host permanents currently on the battlefield.
    pub valid_hosts: BTreeSet<ObjectId>,
    /// Host permanents currently having type Creature.
    pub creature_hosts: BTreeSet<ObjectId>,
    /// Equipment permanents currently animated as Creatures (must detach per CR 301.5c).
    pub animated_equipment: BTreeSet<ObjectId>,
    /// Host permanents currently phased out (CR 702.26b).
    pub phased_out_hosts: BTreeSet<ObjectId>,
    /// Attachments currently illegal because their host gained protection (CR 702.16c/d).
    pub protected_attachments: BTreeSet<ObjectId>,
}

/// Outcome of evaluating animated-Equipment detachment and CR 704.5m-n attachment SBAs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveIAttachmentSbaOutcome {
    /// Equipment object IDs detached while remaining on the battlefield.
    pub detached_equipment: Vec<ObjectId>,
    /// Aura object IDs detached and routed to their owners' graveyards (CR 704.5m).
    pub auras_to_graveyard: Vec<ObjectId>,
    /// Underlying [`UnattachSba`] records reported by [`AttachmentRegistry`].
    pub unattach_sbas: Vec<UnattachSba>,
}

/// Evaluates and applies animated-Equipment detachment (CR 301.5c / CR 704.5n) plus standard
/// [`AttachmentRegistry`] illegal-host/phased-out/protection SBAs (CR 704.5m-n).
pub fn evaluate_wave_i_attachment_sbas(
    registry: &mut AttachmentRegistry,
    snapshot: &AttachmentSbaSnapshot,
) -> WaveIAttachmentSbaOutcome {
    let mut unattach_sbas = registry.check_illegal_attachments(
        &snapshot.present_attachments,
        &snapshot.valid_hosts,
        &snapshot.creature_hosts,
        &snapshot.phased_out_hosts,
        &snapshot.protected_attachments,
    );

    // Check animated Equipment currently attached (CR 301.5c: Equipment that becomes a creature
    // cannot remain attached to anything and unattaches onto the battlefield).
    let mut already_flagged: BTreeSet<ObjectId> =
        unattach_sbas.iter().map(|s| s.attachment_id).collect();
    for &equip_id in &snapshot.animated_equipment {
        if already_flagged.contains(&equip_id) {
            continue;
        }
        if let Some(host_id) = registry.host_of(equip_id) {
            let _ = already_flagged.insert(equip_id);
            unattach_sbas.push(UnattachSba {
                attachment_id: equip_id,
                former_host_id: host_id,
                kind: AttachmentKind::Equipment,
                reason: AttachmentUnattachReason::HostNotCreature,
                move_aura_to_graveyard: false,
            });
        }
    }

    let detached_equipment = unattach_sbas
        .iter()
        .filter(|s| s.kind == AttachmentKind::Equipment)
        .map(|s| s.attachment_id)
        .collect();
    let auras_to_graveyard = registry.apply_unattach_sbas(&unattach_sbas);

    WaveIAttachmentSbaOutcome {
        detached_equipment,
        auras_to_graveyard,
        unattach_sbas,
    }
}
