//! Wave T clean-room MTG/Commander mechanics kernel (`g175_combat_artifacts_graveyard_zones`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Combat Edge Cases** (First/Double Strike + Deathtouch/Lifelink, Menace/Skulk/Fear/
//!    Intimidate, Vigilance/Goad/Must-Attack, Regenerate & Combat Damage Prevention;
//!    CR 508, 509, 510, 702) reusing [`DurabilityState`], [`DestructionCause`],
//!    [`SurvivalOutcome`], and [`evaluate_durability`].
//! 2. **Artifact & Enchantment Subtypes** (Equipment Re-Equip/Detach/Animate, Aura
//!    Illegal-Attachment SBA, Food/Clue/Treasure/Blood/Map Tokens, Battles/Sieges Flip-Cast;
//!    CR 301.5, 303.4, 111.10, 310) reusing [`PredefinedTokenKind`],
//!    [`predefined_token_cost`], and [`predefined_token_effect`].
//! 3. **Graveyard Mechanics** (Unearth/Embalm/Eternalize/Encore, Delve/Escape/
//!    Collect-Evidence, Flashback/Jump-Start/Retrace/Aftermath Exile Replacement,
//!    Threshold/Delirium/Descend Recheck; CR 702.84, 702.128, 702.129, 702.141) reusing
//!    [`GraveyardBlitzKind`], [`GraveyardBlitzState`], and [`evaluate_zone_predicates`].
//! 4. **Zone Transitions, Tokens, Blink/Flicker New-Object Identity, Delayed
//!    Return-at-End-Step & Replacement-vs-Triggered Ordering** (CR 400.7, 111.7, 603.7, 614.6)
//!    reusing [`TargetBlink`], [`BlinkTiming`], and [`ZoneKind`].

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g150_blink_emblem_coin::{BlinkTiming, TargetBlink};
use crate::g160_suspect_dfc_tokens_evasion::{
    PredefinedTokenCost, PredefinedTokenEffect, PredefinedTokenKind, predefined_token_cost,
    predefined_token_effect,
};
use crate::g166_banding_splice_delirium_counters::{
    GraveyardCardRecord, ZonePredicateReport, evaluate_zone_predicates,
};
use crate::g167_devotion_dredge_cycling_regen::{
    DestructionCause, DurabilityState, GraveyardBlitzKind, GraveyardBlitzState, SurvivalOutcome,
    evaluate_durability,
};
use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Combat Edge Cases (CR 508, 509, 510, 702)
// ============================================================================

/// Combat keywords evaluated by Wave T combat helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveTCombatKeyword {
    /// Deals damage in first-strike step (CR 702.7).
    FirstStrike,
    /// Deals damage in both first-strike and regular steps (CR 702.4).
    DoubleStrike,
    /// Any nonzero damage is lethal to a creature (CR 702.2).
    Deathtouch,
    /// Damage dealt also gains its controller life (CR 702.15).
    Lifelink,
    /// Attacking does not tap (CR 702.20).
    Vigilance,
    /// Must be blocked by two or more creatures (CR 702.111).
    Menace,
    /// Cannot be blocked by creatures with greater power (CR 702.118).
    Skulk,
    /// Cannot be blocked except by artifact creatures and/or black creatures (CR 702.36).
    Fear,
    /// Cannot be blocked except by artifact creatures and/or creatures sharing a color (CR 702.13).
    Intimidate,
}

/// Blocker traits checked against Fear, Intimidate, and Skulk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockerTrait {
    /// Blocker is an artifact creature.
    Artifact,
    /// Blocker is black.
    Black,
    /// Blocker shares at least one color with the attacker.
    SharesColorWithAttacker,
}

/// Evaluates whether a single blocker may legally block an attacker under Skulk, Fear, and Intimidate.
#[must_use]
pub fn can_block_wave_t(
    attacker_power: i32,
    attacker_kws: &BTreeSet<WaveTCombatKeyword>,
    blocker_power: i32,
    blocker_traits: &BTreeSet<BlockerTrait>,
) -> bool {
    if attacker_kws.contains(&WaveTCombatKeyword::Skulk) && blocker_power > attacker_power {
        return false;
    }
    if attacker_kws.contains(&WaveTCombatKeyword::Fear)
        && !blocker_traits.contains(&BlockerTrait::Artifact)
        && !blocker_traits.contains(&BlockerTrait::Black)
    {
        return false;
    }
    if attacker_kws.contains(&WaveTCombatKeyword::Intimidate)
        && !blocker_traits.contains(&BlockerTrait::Artifact)
        && !blocker_traits.contains(&BlockerTrait::SharesColorWithAttacker)
    {
        return false;
    }
    true
}

/// Returns `true` when `blocker_count` satisfies Menace (CR 702.111).
#[must_use]
pub const fn validate_menace_blocker_count(has_menace: bool, blocker_count: usize) -> bool {
    !has_menace || blocker_count == 0 || blocker_count >= 2
}

/// Returns `true` when declaring an attacker taps it (CR 508.1f, CR 702.20).
#[must_use]
pub fn attacker_taps_on_attack(attacker_kws: &BTreeSet<WaveTCombatKeyword>) -> bool {
    !attacker_kws.contains(&WaveTCombatKeyword::Vigilance)
}

/// Attack requirement verdict for Goad and must-attack effects (CR 508.1d, CR 701.38).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MustAttackVerdict {
    /// Creature is free not to attack.
    MaySkip,
    /// Creature must attack any legal defender.
    MustAttackAny,
    /// Creature is goaded and must attack a player other than `goader` when possible.
    MustAttackOtherThan(PlayerId),
}

/// Evaluates Goad and must-attack obligations against available legal defenders.
#[must_use]
pub fn evaluate_must_attack_goad(
    goaded_by: Option<PlayerId>,
    legal_defenders: &[PlayerId],
    must_attack_any: bool,
) -> MustAttackVerdict {
    if legal_defenders.is_empty() {
        return MustAttackVerdict::MaySkip;
    }
    if let Some(goader) = goaded_by {
        let has_other = legal_defenders.iter().any(|&p| p != goader);
        if has_other {
            return MustAttackVerdict::MustAttackOtherThan(goader);
        }
        return MustAttackVerdict::MustAttackAny;
    }
    if must_attack_any {
        MustAttackVerdict::MustAttackAny
    } else {
        MustAttackVerdict::MaySkip
    }
}

/// Summary of first-strike and regular combat damage exchange against a blocker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrikeStepSummary {
    /// Damage dealt during the first-strike damage step.
    pub first_strike_damage: u32,
    /// Damage dealt during the regular combat damage step.
    pub regular_strike_damage: u32,
    /// Total life gained via Lifelink (CR 702.15).
    pub lifelink_gained: u32,
    /// True when the blocker took lethal damage (including Deathtouch rule).
    pub blocker_lethal: bool,
}

/// Resolves first/double-strike combat damage exchange with Deathtouch, Lifelink, and prevention.
#[must_use]
pub fn resolve_strike_exchange(
    attacker_power: u32,
    attacker_kws: &BTreeSet<WaveTCombatKeyword>,
    blocker_toughness: u32,
    prevented_damage: u32,
) -> StrikeStepSummary {
    let double = attacker_kws.contains(&WaveTCombatKeyword::DoubleStrike);
    let first = attacker_kws.contains(&WaveTCombatKeyword::FirstStrike) || double;
    let deathtouch = attacker_kws.contains(&WaveTCombatKeyword::Deathtouch);
    let lifelink = attacker_kws.contains(&WaveTCombatKeyword::Lifelink);

    let mut remaining_prev = prevented_damage;
    let first_raw = if first { attacker_power } else { 0 };
    let first_blocked = first_raw.min(remaining_prev);
    remaining_prev -= first_blocked;
    let first_damage = first_raw - first_blocked;

    let first_killed = if deathtouch {
        first_damage > 0
    } else {
        first_damage >= blocker_toughness && blocker_toughness > 0
    };

    // CR 510.1c / 510.4 / 704.5g-h: if first-strike damage killed the blocker
    // (and without Trample), no blocker remains in the regular combat damage step.
    let regular_raw = if (double && !first_killed) || !first {
        attacker_power
    } else {
        0
    };
    let regular_blocked = regular_raw.min(remaining_prev);
    let regular_damage = regular_raw - regular_blocked;

    let total_damage = first_damage.saturating_add(regular_damage);
    let lifelink_gained = if lifelink { total_damage } else { 0 };
    let blocker_lethal = first_killed
        || (if deathtouch {
            total_damage > 0
        } else {
            total_damage >= blocker_toughness && blocker_toughness > 0
        });

    StrikeStepSummary {
        first_strike_damage: first_damage,
        regular_strike_damage: regular_damage,
        lifelink_gained,
        blocker_lethal,
    }
}

/// Helper delegating combat durability evaluation to [`evaluate_durability`].
pub fn apply_combat_durability(
    state: &mut DurabilityState,
    cause: DestructionCause,
) -> SurvivalOutcome {
    evaluate_durability(state, cause)
}

// ============================================================================
// 2. Artifact & Enchantment Subtypes (CR 301.5, 303.4, 111.10, 310)
// ============================================================================

/// Runtime attachment state for an Equipment permanent (CR 301.5, CR 702.151).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentState {
    /// Equipment object ID.
    pub object_id: ObjectId,
    /// Permanent this Equipment is currently attached to.
    pub attached_to: Option<ObjectId>,
    /// True when the Equipment is currently a creature (e.g., March of the Machines / Reconfigure).
    pub is_creature: bool,
    /// True when the Equipment has Reconfigure (CR 702.151).
    pub is_reconfigure: bool,
}

/// Errors emitted when attempting to equip a permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EquipError {
    /// An Equipment that is currently a creature cannot be attached (CR 301.5c).
    #[error("equipment {object_id} cannot attach while it is a creature")]
    CannotAttachWhileCreature {
        /// Equipment object ID.
        object_id: ObjectId,
    },
    /// Equip may only target a creature you control.
    #[error("target {target_id} is not a controlled creature")]
    InvalidEquipTarget {
        /// Invalid target object ID.
        target_id: ObjectId,
    },
}

/// Attaches or re-equips `equipment` to `target_id` if legal (CR 301.5c, 702.6).
pub fn try_equip(
    equipment: &mut EquipmentState,
    target_id: ObjectId,
    target_is_creature: bool,
    controlled_by_owner: bool,
) -> Result<(), EquipError> {
    if equipment.is_creature && !equipment.is_reconfigure {
        return Err(EquipError::CannotAttachWhileCreature {
            object_id: equipment.object_id,
        });
    }
    if !target_is_creature || !controlled_by_owner || target_id == equipment.object_id {
        return Err(EquipError::InvalidEquipTarget { target_id });
    }
    equipment.attached_to = Some(target_id);
    if equipment.is_reconfigure {
        equipment.is_creature = false;
    }
    Ok(())
}

/// Applies CR 704.5n: if an Equipment becomes a creature, it detaches (unless attached via Reconfigure).
pub fn detach_equipment_on_animate(equipment: &mut EquipmentState) -> bool {
    equipment.is_creature = true;
    if equipment.attached_to.is_some() {
        equipment.attached_to = None;
        true
    } else {
        false
    }
}

/// SBA verdict for an Aura attachment check (CR 303.4c, CR 704.5m).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuraSbaVerdict {
    /// Aura remains legally attached.
    RemainsAttached,
    /// Aura moves to its owner's graveyard due to illegal/missing host or protection.
    PutIntoGraveyardIllegalHost,
}

/// Evaluates whether an Aura remains attached under CR 704.5m.
#[must_use]
pub const fn evaluate_aura_attachment_sba(
    host_exists: bool,
    host_matches_filter: bool,
    host_has_protection: bool,
) -> AuraSbaVerdict {
    if host_exists && host_matches_filter && !host_has_protection {
        AuraSbaVerdict::RemainsAttached
    } else {
        AuraSbaVerdict::PutIntoGraveyardIllegalHost
    }
}

/// Returns `(cost, effect)` for a predefined artifact token kind (CR 111.10).
#[must_use]
pub const fn inspect_predefined_token(
    kind: &PredefinedTokenKind,
) -> (PredefinedTokenCost, PredefinedTokenEffect) {
    (predefined_token_cost(kind), predefined_token_effect(kind))
}

/// Outcome when a Siege battle reaches 0 defense counters (CR 310.7, CR 704.5v).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiegeFlipOutcome {
    /// Battle still has defense counters remaining.
    StaysOnBattlefield,
    /// Exiled and cast transformed without paying its mana cost.
    ExiledAndCastTransformed {
        /// True when cast without paying its mana cost.
        free_cast: bool,
    },
    /// Exiled and not cast (owner declined optional cast).
    ExiledNotCast,
}

/// Evaluates Siege battle state when defense counters are updated (CR 310.7).
#[must_use]
pub const fn evaluate_siege_zero_defense(
    defense_counters: u32,
    controller_casts_back: bool,
) -> SiegeFlipOutcome {
    if defense_counters > 0 {
        SiegeFlipOutcome::StaysOnBattlefield
    } else if controller_casts_back {
        SiegeFlipOutcome::ExiledAndCastTransformed { free_cast: true }
    } else {
        SiegeFlipOutcome::ExiledNotCast
    }
}

// ============================================================================
// 3. Graveyard Mechanics (CR 702.84, 702.128, 702.129, 702.141)
// ============================================================================

/// Graveyard cast/return mechanics evaluated for exile replacement and token stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraveyardCastMechanic {
    /// Flashback (CR 702.34).
    Flashback,
    /// Jump-Start (CR 702.133).
    JumpStart,
    /// Retrace (CR 702.81).
    Retrace,
    /// Aftermath (CR 702.127).
    Aftermath,
    /// Embalm (CR 702.128).
    Embalm,
    /// Eternalize (CR 702.129).
    Eternalize,
    /// Escape (CR 702.138).
    Escape,
    /// Collect Evidence (CR 701.59).
    CollectEvidence,
}

/// Determines the final destination zone when a spell cast from a graveyard leaves the stack.
#[must_use]
pub const fn graveyard_cast_leave_replacement(
    mechanic: GraveyardCastMechanic,
    requested: ZoneKind,
) -> ZoneKind {
    match mechanic {
        GraveyardCastMechanic::Flashback
        | GraveyardCastMechanic::JumpStart
        | GraveyardCastMechanic::Aftermath => ZoneKind::Exile,
        GraveyardCastMechanic::Retrace
        | GraveyardCastMechanic::Escape
        | GraveyardCastMechanic::Embalm
        | GraveyardCastMechanic::Eternalize
        | GraveyardCastMechanic::CollectEvidence => requested,
    }
}

/// Returns token `(power, toughness, color_label)` created by Embalm or Eternalize (CR 702.128/129).
#[must_use]
pub const fn embalm_or_eternalize_token_stats(
    mechanic: GraveyardCastMechanic,
    original_pt: (i32, i32),
) -> Option<(i32, i32, &'static str)> {
    match mechanic {
        GraveyardCastMechanic::Embalm => Some((original_pt.0, original_pt.1, "white_zombie")),
        GraveyardCastMechanic::Eternalize => Some((4, 4, "black_zombie")),
        _ => None,
    }
}

/// Errors emitted when validating Collect Evidence exiled mana value (CR 701.59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CollectEvidenceError {
    /// Total mana value of exiled cards fell short of the required threshold.
    #[error("collect evidence requires mana value {required}, got {provided}")]
    InsufficientManaValue {
        /// Required total mana value.
        required: u32,
        /// Provided total mana value across exiled cards.
        provided: u32,
    },
}

/// Validates that exiled graveyard cards meet `required_mv` for Collect Evidence (CR 701.59).
pub fn validate_collect_evidence(
    required_mv: u32,
    exiled_card_mvs: &[u32],
) -> Result<u32, CollectEvidenceError> {
    let total = exiled_card_mvs
        .iter()
        .copied()
        .fold(0_u32, u32::saturating_add);
    if total < required_mv {
        Err(CollectEvidenceError::InsufficientManaValue {
            required: required_mv,
            provided: total,
        })
    } else {
        Ok(total)
    }
}

/// Helper checking Unearth leave-battlefield exile replacement (CR 702.84a) vs Encore
/// passthrough (CR 702.141a: Encore tokens have no LTB exile replacement).
#[must_use]
pub const fn blitz_graveyard_leave_zone(
    object_id: ObjectId,
    kind: GraveyardBlitzKind,
    owner: PlayerId,
    requested: ZoneKind,
) -> ZoneKind {
    GraveyardBlitzState::new(object_id, kind, owner).leave_battlefield_destination(requested)
}

/// Helper delegating Threshold/Delirium/Descend/Metalcraft evaluation to [`evaluate_zone_predicates`].
#[must_use]
pub fn recheck_graveyard_predicates(
    graveyard: &[GraveyardCardRecord],
    controlled_artifacts: usize,
) -> ZonePredicateReport {
    evaluate_zone_predicates(graveyard, controlled_artifacts)
}

// ============================================================================
// 4. Zone Transitions, Tokens, Blink Identity & Delayed Ordering (CR 400.7)
// ============================================================================

/// Outcome record for a CR 400.7 zone transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneTransitionRecord {
    /// Object ID prior to the transition.
    pub old_id: ObjectId,
    /// Fresh object ID in the destination zone (`None` if a token ceased to exist).
    pub new_id: Option<ObjectId>,
    /// Source zone.
    pub from: ZoneKind,
    /// Destination zone.
    pub to: ZoneKind,
    /// True when the transitioning object is a token.
    pub is_token: bool,
    /// True when the token ceases to exist in a non-battlefield zone (CR 111.7, 704.5d).
    pub ceases_to_exist: bool,
}

/// Models a CR 400.7 zone change creating a new object identity (or evaporating non-BF tokens).
#[must_use]
pub const fn transition_object_cr400_7(
    old_id: ObjectId,
    next_id: ObjectId,
    from: ZoneKind,
    to: ZoneKind,
    is_token: bool,
) -> ZoneTransitionRecord {
    let leaves_bf_token =
        is_token && matches!(from, ZoneKind::Battlefield) && !matches!(to, ZoneKind::Battlefield);
    let stranded_non_bf_token = is_token
        && matches!(
            from,
            ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Hand | ZoneKind::Library
        );
    if leaves_bf_token {
        ZoneTransitionRecord {
            old_id,
            new_id: None,
            from,
            to,
            is_token: true,
            ceases_to_exist: true,
        }
    } else if stranded_non_bf_token {
        // CR 111.8: a token that has left the battlefield cannot move to another zone
        // or return to the battlefield; it remains in its current zone and ceases to exist.
        ZoneTransitionRecord {
            old_id,
            new_id: None,
            from,
            to: from,
            is_token: true,
            ceases_to_exist: true,
        }
    } else {
        ZoneTransitionRecord {
            old_id,
            new_id: Some(next_id),
            from,
            to,
            is_token,
            ceases_to_exist: false,
        }
    }
}

/// Entry queued for a delayed end-step blink return trigger (CR 603.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedReturnEntry {
    /// Exiled object ID.
    pub object_id: ObjectId,
    /// Owner under whose control the card returns.
    pub owner: PlayerId,
    /// True when the blinked object was a token (never returns from exile).
    pub was_token: bool,
}

/// Builds a delayed return entry from a [`TargetBlink`] request if its timing is end-step.
#[must_use]
pub const fn schedule_delayed_blink_entry(
    request: TargetBlink,
    owner: PlayerId,
) -> Option<DelayedReturnEntry> {
    if matches!(request.timing, BlinkTiming::EndStep) && !request.is_token {
        Some(DelayedReturnEntry {
            object_id: request.target_id,
            owner,
            was_token: false,
        })
    } else {
        None
    }
}

/// Flushes delayed end-step returns, dropping any token entries (CR 111.7, CR 603.7).
pub fn flush_delayed_end_step_returns(
    entries: &mut Vec<DelayedReturnEntry>,
) -> Vec<(ObjectId, PlayerId)> {
    let mut returned = Vec::new();
    for entry in entries.drain(..) {
        if !entry.was_token {
            returned.push((entry.object_id, entry.owner));
        }
    }
    returned
}

/// Verdict comparing a replacement effect against a triggered ability watching the original event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementVsTriggerOutcome {
    /// Replacement prevented the original event from occurring (e.g. Rest in Peace blocks "dies").
    ReplacedNoTrigger,
    /// Replacement modified the event but the original event still occurred.
    ReplacedAndTriggered,
    /// No replacement intervened; original event occurred and fired triggers normally.
    OriginalAndTriggered,
}

/// Evaluates whether a watched trigger fires after checking replacement effects (CR 614.6).
#[must_use]
pub const fn evaluate_replacement_vs_trigger(
    replaced_event: bool,
    original_event_occurred: bool,
) -> ReplacementVsTriggerOutcome {
    if replaced_event && !original_event_occurred {
        ReplacementVsTriggerOutcome::ReplacedNoTrigger
    } else if replaced_event {
        ReplacementVsTriggerOutcome::ReplacedAndTriggered
    } else {
        ReplacementVsTriggerOutcome::OriginalAndTriggered
    }
}
