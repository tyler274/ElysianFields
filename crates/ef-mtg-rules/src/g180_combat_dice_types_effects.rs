//! Wave Y clean-room MTG/Commander mechanics kernel
//! (`g180_combat_dice_types_effects`).
//!
//! Covers 4 CR-cited mechanic pillars:
//! 1. **Combat Attackers, Combat Counters & Combat Modifier Actions (CR 508-510)**.
//! 2. **Dice Rolling (Farideh), 14+ Creature Types / Changeling & Payment Finalization
//!    (CR 706, 205.3m, 601.2f)**.
//! 3. **Return-From-Any-Zone, Continuous Effect Injection & Postcombat Main Progression
//!    (CR 400.7, 611, 505)**.
//! 4. **Rule Presence, Set-Inclusion, AI Control Handover & Multi-Target Enumeration
//!    (CR 100, 115, 718)**.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Combat Attackers, Combat Counters & Modifiers (CR 508-510)
// ============================================================================

/// Candidate creature checked for legal attack declaration (CR 508.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatAttackerSpec {
    /// Creature object ID.
    pub object_id: ObjectId,
    /// Power value.
    pub power: i32,
    /// True if currently tapped.
    pub tapped: bool,
    /// True if creature has Defender (cannot attack).
    pub has_defender: bool,
    /// True if creature is summoning sick and lacks Haste.
    pub sick_without_haste: bool,
}

/// Filters legal attackers from `specs` (CR 508.1a, 302.6, 702.3).
#[must_use]
pub fn collect_legal_attackers(specs: &[CombatAttackerSpec]) -> Vec<ObjectId> {
    specs
        .iter()
        .filter(|s| !s.tapped && !s.has_defender && !s.sick_without_haste)
        .map(|s| s.object_id)
        .collect()
}

/// Cumulative per-combat telemetry counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CombatCounterState {
    /// Total attackers declared.
    pub attackers_declared: u32,
    /// Total combat phases tracked.
    pub combat_phases: u32,
    /// Total combat damage recorded.
    pub total_combat_damage: u32,
}

impl CombatCounterState {
    /// Creates a zeroed combat counter state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            attackers_declared: 0,
            combat_phases: 0,
            total_combat_damage: 0,
        }
    }

    /// Records a combat phase batch with declared attacker count and damage dealt.
    pub fn record_combat(&mut self, attackers: u32, damage: u32) {
        self.combat_phases = self.combat_phases.saturating_add(1);
        self.attackers_declared = self.attackers_declared.saturating_add(attackers);
        self.total_combat_damage = self.total_combat_damage.saturating_add(damage);
    }
}

/// Named combat modifier archetypes modeled in Wave Y.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatModifierKind {
    /// Prowler-style combat damage trigger (draws 1 card on unblocked hit).
    ProwlerHit,
    /// Sacrifice creature for direct damage equal to its power.
    SacrificeForPowerDamage,
    /// Sacrifice creature to place +1/+1 counters.
    SacrificeForCounters,
    /// Attach/apply haste + power boost until end of turn.
    CoyoteHasteBoost,
}

/// Outcome of resolving a combat modifier action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatModifierOutcome {
    /// Bonus noncombat/combat damage emitted.
    pub bonus_damage: u32,
    /// `+1/+1` counters added.
    pub counters_added: u32,
    /// Cards drawn.
    pub cards_drawn: u32,
    /// True when haste was granted.
    pub granted_haste: bool,
}

/// Evaluates a Wave Y combat modifier action.
#[must_use]
pub fn resolve_combat_modifier(
    kind: CombatModifierKind,
    power: i32,
    triggered: bool,
) -> CombatModifierOutcome {
    let clamped_power = u32::try_from(power.max(0)).unwrap_or(0);
    match kind {
        CombatModifierKind::ProwlerHit => CombatModifierOutcome {
            bonus_damage: 0,
            counters_added: 0,
            cards_drawn: u32::from(triggered),
            granted_haste: false,
        },
        CombatModifierKind::SacrificeForPowerDamage => CombatModifierOutcome {
            bonus_damage: if triggered { clamped_power } else { 0 },
            counters_added: 0,
            cards_drawn: 0,
            granted_haste: false,
        },
        CombatModifierKind::SacrificeForCounters => CombatModifierOutcome {
            bonus_damage: 0,
            counters_added: if triggered { clamped_power } else { 0 },
            cards_drawn: 0,
            granted_haste: false,
        },
        CombatModifierKind::CoyoteHasteBoost => CombatModifierOutcome {
            bonus_damage: if triggered { 1 } else { 0 },
            counters_added: 0,
            cards_drawn: 0,
            granted_haste: triggered,
        },
    }
}

// ============================================================================
// 2. Dice Rolling (Farideh), Typal/Changeling & Payment Finalization (CR 706, 205.3m)
// ============================================================================

/// Outcome of evaluating a Farideh-style d20 roll trigger (CR 706).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaridehRollOutcome {
    /// Die result clamped to `1..=20`.
    pub roll: u8,
    /// True when creature gains flying and menace (rolls 1..=20).
    pub gains_flying_and_menace: bool,
    /// True when controller also draws a card (rolls 10..=20).
    pub draws_card: bool,
}

/// Evaluates Farideh's d20 roll trigger (CR 706).
#[must_use]
pub const fn evaluate_farideh_die_roll(raw_roll: u8) -> FaridehRollOutcome {
    let roll = if raw_roll == 0 {
        1
    } else if raw_roll > 20 {
        20
    } else {
        raw_roll
    };
    FaridehRollOutcome {
        roll,
        gains_flying_and_menace: true,
        draws_card: roll >= 10,
    }
}

/// Result of inspecting creature types including Changeling (CR 205.3m).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypalCountOutcome {
    /// Explicit distinct creature types listed (case-insensitive).
    pub explicit_count: usize,
    /// True when Changeling grants all creature types.
    pub is_changeling: bool,
    /// True when the permanent counts as matching any queried creature type.
    pub matches_any_type: bool,
}

/// Evaluates distinct creature types and Changeling status (CR 205.3m).
#[must_use]
pub fn evaluate_creature_type_count(subtypes: &[&str], has_changeling: bool) -> TypalCountOutcome {
    let unique: BTreeSet<String> = subtypes.iter().map(|s| s.to_ascii_lowercase()).collect();
    TypalCountOutcome {
        explicit_count: unique.len(),
        is_changeling: has_changeling,
        matches_any_type: has_changeling,
    }
}

/// Result of finalizing generic mana payment under CR 601.2f.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentFinalization {
    /// Base generic cost before adjustments.
    pub base_generic: u32,
    /// Additional cost increases / taxes.
    pub taxes: u32,
    /// Cost reductions / discounts.
    pub discounts: u32,
    /// Final generic cost floored at zero (`base + taxes - discounts`).
    pub final_generic: u32,
    /// True when `available_generic >= final_generic`.
    pub paid_ok: bool,
}

/// Computes CR 601.2f finalized generic payment and checks affordability.
#[must_use]
pub const fn finalize_spell_payment(
    base_generic: u32,
    taxes: u32,
    discounts: u32,
    available_generic: u32,
) -> PaymentFinalization {
    let final_generic = base_generic.saturating_add(taxes).saturating_sub(discounts);
    PaymentFinalization {
        base_generic,
        taxes,
        discounts,
        final_generic,
        paid_ok: available_generic >= final_generic,
    }
}

// ============================================================================
// 3. Return-From-Any-Zone, Effect Injection & Postcombat Main (CR 400.7, 611, 505)
// ============================================================================

/// Outcome of returning an object from any zone to its owner's hand (CR 400.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReturnToHandOutcome {
    /// Object ID moved (or kept in hand).
    pub object_id: ObjectId,
    /// Source zone prior to resolution.
    pub from_zone: ZoneKind,
    /// Always `ZoneKind::Hand`.
    pub to_zone: ZoneKind,
    /// True when an actual zone change occurred.
    pub zone_changed: bool,
}

/// Returns `object_id` from any zone to its owner's hand (CR 400.7).
#[must_use]
pub fn return_from_any_zone_to_hand(
    object_id: ObjectId,
    from_zone: ZoneKind,
) -> ReturnToHandOutcome {
    ReturnToHandOutcome {
        object_id,
        from_zone,
        to_zone: ZoneKind::Hand,
        zone_changed: from_zone != ZoneKind::Hand,
    }
}

/// Registry of injected continuous effects (CR 611).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InjectedEffectRegistry {
    effects: BTreeMap<u64, (u8, String)>,
}

impl InjectedEffectRegistry {
    /// Creates an empty continuous-effect registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a continuous effect with ID, layer number, and label.
    pub fn register_effect(&mut self, effect_id: u64, layer: u8, label: &str) {
        self.effects.insert(effect_id, (layer, label.to_owned()));
    }

    /// Returns `true` when `effect_id` is currently active.
    #[must_use]
    pub fn has_effect(&self, effect_id: u64) -> bool {
        self.effects.contains_key(&effect_id)
    }

    /// Count of active injected effects.
    #[must_use]
    pub fn effect_count(&self) -> usize {
        self.effects.len()
    }

    /// Clears all active effects (e.g. cleanup step expiration).
    pub fn clear_all(&mut self) {
        self.effects.clear();
    }
}

/// Coarse turn phase sequence for postcombat-main advancement (CR 505).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnProgressionStep {
    /// Untap step.
    Untap,
    /// Upkeep step.
    Upkeep,
    /// Draw step.
    Draw,
    /// Precombat main phase.
    PrecombatMain,
    /// Combat phase.
    Combat,
    /// Postcombat main phase.
    PostcombatMain,
    /// Ending phase.
    Ending,
}

/// Advances deterministically from `current` through `PostcombatMain`, returning visited steps.
#[must_use]
pub fn advance_to_postcombat_main(current: TurnProgressionStep) -> Vec<TurnProgressionStep> {
    const ORDER: [TurnProgressionStep; 6] = [
        TurnProgressionStep::Untap,
        TurnProgressionStep::Upkeep,
        TurnProgressionStep::Draw,
        TurnProgressionStep::PrecombatMain,
        TurnProgressionStep::Combat,
        TurnProgressionStep::PostcombatMain,
    ];
    if current > TurnProgressionStep::PostcombatMain {
        return Vec::new();
    }
    ORDER
        .iter()
        .copied()
        .filter(|&step| step >= current)
        .collect()
}

// ============================================================================
// 4. Rule Presence, Set-Inclusion, AI Handover & Multi-Target Options (CR 100, 115)
// ============================================================================

/// Set of active custom/format rule tags.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleTagSet {
    tags: BTreeSet<String>,
}

impl RuleTagSet {
    /// Creates an empty rule set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a rule tag (case-insensitive normalized).
    pub fn add_rule(&mut self, tag: &str) {
        self.tags.insert(tag.to_ascii_lowercase());
    }

    /// Returns `true` when `tag` exists in the rule set.
    #[must_use]
    pub fn has_rule(&self, tag: &str) -> bool {
        self.tags.contains(&tag.to_ascii_lowercase())
    }
}

/// Returns `true` when every item in `subset` is contained in `superset` (case-insensitive).
#[must_use]
pub fn set_fully_includes(superset: &[&str], subset: &[&str]) -> bool {
    let super_set: BTreeSet<String> = superset.iter().map(|s| s.to_ascii_lowercase()).collect();
    subset
        .iter()
        .all(|item| super_set.contains(&item.to_ascii_lowercase()))
}

/// Tracks AI takeover state and queued player actions for a seat (CR 718).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiControlHandover {
    /// Target seat player ID.
    pub seat: PlayerId,
    /// True while controlled by AI.
    pub ai_controlled: bool,
    /// Ordered actions queued on the seat.
    pub queued_actions: Vec<String>,
}

impl AiControlHandover {
    /// Creates a human-controlled seat record.
    #[must_use]
    pub const fn new(seat: PlayerId) -> Self {
        Self {
            seat,
            ai_controlled: false,
            queued_actions: Vec::new(),
        }
    }

    /// Toggles AI control handover.
    pub const fn set_ai_control(&mut self, enabled: bool) {
        self.ai_controlled = enabled;
    }

    /// Queues an action tag for execution on this seat.
    pub fn enqueue_action(&mut self, action: &str) {
        self.queued_actions.push(action.to_owned());
    }
}

/// Enumerates bounded combinations of `choose_count` distinct targets from `pool` (cap 64 results).
#[must_use]
pub fn enumerate_target_combinations(pool: &[ObjectId], choose_count: usize) -> Vec<Vec<ObjectId>> {
    const MAX_RESULTS: usize = 64;
    let mut results = Vec::new();
    let mut current = Vec::new();
    if choose_count == 0 {
        results.push(current);
        return results;
    }
    if choose_count > pool.len() {
        return results;
    }
    fn backtrack(
        pool: &[ObjectId],
        start: usize,
        remaining: usize,
        current: &mut Vec<ObjectId>,
        results: &mut Vec<Vec<ObjectId>>,
        max_results: usize,
    ) {
        if results.len() >= max_results {
            return;
        }
        if remaining == 0 {
            results.push(current.clone());
            return;
        }
        if pool.len() - start < remaining {
            return;
        }
        for i in start..pool.len() {
            current.push(pool[i]);
            backtrack(pool, i + 1, remaining - 1, current, results, max_results);
            let _ = current.pop();
            if results.len() >= max_results {
                return;
            }
        }
    }
    backtrack(
        pool,
        0,
        choose_count,
        &mut current,
        &mut results,
        MAX_RESULTS,
    );
    results
}

/// Selects the highest-scoring legal option index deterministically (first wins ties).
#[must_use]
pub fn choose_ai_resolve_option(scores: &[i32]) -> Option<usize> {
    let mut best_idx = None;
    let mut best_score = i32::MIN;
    for (idx, &score) in scores.iter().enumerate() {
        if best_idx.is_none() || score > best_score {
            best_idx = Some(idx);
            best_score = score;
        }
    }
    best_idx
}

/// Computes boosted `(power, toughness)` from experience/enchantment counters (`assertDaxosBoost`).
#[must_use]
pub const fn daxos_boost_pt(base_pt: (i32, i32), boost: i32) -> (i32, i32) {
    (
        base_pt.0.saturating_add(boost),
        base_pt.1.saturating_add(boost),
    )
}
