//! Wave U clean-room MTG/Commander mechanics kernel
//! (`g176_targets_layers67_protection_planeswalker`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Spell Fizzle, Illegal Targets, Partial-Target Resolution, Deflect/Redirect &
//!    Modal-Target Legality** (CR 608.2b, 115.7, 700.2a).
//! 2. **Layer 6 Ability-Adding/Removing & Layer 7a-7d P/T CDA / Set / Modify / Counters /
//!    Switch Ordering** (CR 613.1f-g, 613.4a-d) reusing [`Layer6Layer7Trace`] and
//!    [`evaluate_layer6_layer7_ordered`].
//! 3. **Protection (DEBT), Hexproof, Shroud, Ward (incl. Uncounterable-vs-Ward),
//!    Indestructible vs Exile/Sacrifice/-X/-X** (CR 702.16, 702.11, 702.18, 702.21, 702.12)
//!    reusing [`ProtectionDomain`], [`DebtVerdict`], [`evaluate_protection_debt`],
//!    [`HexproofFilter`], [`hexproof_blocks_targeting`], [`WardOutcome`], and
//!    [`resolve_ward`].
//! 4. **Planeswalker Loyalty / Emblem / Saga-vs-Blood-Moon / Static-Ability Interactions
//!    & Combat-Damage-Redirection** (CR 306.5, 114, 714.4, 613).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g158_morph_mutate_classes_split::{
    DebtVerdict, HexproofFilter, ProtectionDomain, WardOutcome, evaluate_protection_debt,
    hexproof_blocks_targeting, resolve_ward,
};
use crate::g163_monarch_emblems_companion_kicker::{
    Layer6Layer7Trace, evaluate_layer6_layer7_ordered,
};
use crate::ids::ObjectId;
use crate::layers::{BaseCharacteristics, ContinuousEffect, LayerDependencyEdge};
use crate::mana::ColorIdentity;

// ============================================================================
// 1. Spell Fizzle, Partial Targets, Redirect & Modal Legality (CR 608.2b, 115.7)
// ============================================================================

/// Outcome of checking a spell's targets upon resolution (CR 608.2b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetResolutionVerdict {
    /// Spell has no targets and resolves normally.
    ResolvedTargetless,
    /// All declared targets are still legal.
    ResolvedAll,
    /// At least one target became illegal, but at least one remains legal.
    ResolvedPartially,
    /// Every declared target is illegal; the spell fails to resolve (fizzles).
    FizzledAllIllegal,
}

/// Evaluates CR 608.2b target legality flags upon resolution.
#[must_use]
pub fn resolve_spell_targets_cr608_2b(legal_flags: &[bool]) -> TargetResolutionVerdict {
    if legal_flags.is_empty() {
        return TargetResolutionVerdict::ResolvedTargetless;
    }
    let legal_count = legal_flags.iter().filter(|&&ok| ok).count();
    if legal_count == 0 {
        TargetResolutionVerdict::FizzledAllIllegal
    } else if legal_count == legal_flags.len() {
        TargetResolutionVerdict::ResolvedAll
    } else {
        TargetResolutionVerdict::ResolvedPartially
    }
}

/// Errors emitted when redirecting a single-target spell or ability (CR 115.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TargetRedirectError {
    /// Redirection requires a spell/ability with strictly one target.
    #[error("expected single target, found {target_count}")]
    NotSingleTarget {
        /// Number of targets on the spell.
        target_count: usize,
    },
    /// Candidate new target is not legal for the spell/ability.
    #[error("new target {target_id} is not legal")]
    IllegalNewTarget {
        /// Illegal candidate target ID.
        target_id: ObjectId,
    },
    /// Candidate target matches the current target (CR 115.7a forbids changing to same target).
    #[error("new target {target_id} equals current target")]
    SameTargetNoChange {
        /// Duplicate target ID.
        target_id: ObjectId,
    },
}

/// Validates and executes a CR 115.7 single-target redirection (e.g. Deflecting Swat / Redirect).
pub fn redirect_single_target_cr115_7(
    target_count: usize,
    current_target: ObjectId,
    new_target: ObjectId,
    new_target_legal: bool,
) -> Result<ObjectId, TargetRedirectError> {
    if target_count != 1 {
        return Err(TargetRedirectError::NotSingleTarget { target_count });
    }
    if new_target == current_target {
        return Err(TargetRedirectError::SameTargetNoChange {
            target_id: new_target,
        });
    }
    if !new_target_legal {
        return Err(TargetRedirectError::IllegalNewTarget {
            target_id: new_target,
        });
    }
    Ok(new_target)
}

/// Outcome of validating legal modes for a modal spell or ability (CR 700.2a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModalTargetLegality {
    /// Enough modes have legal targets; lists valid mode indices.
    Legal {
        /// Zero-based indices of modes that currently have legal targets.
        valid_modes: Vec<usize>,
    },
    /// Zero modes have legal targets; spell cannot be cast or triggered ability is removed.
    IllegalNoTargets,
    /// Fewer modes have legal targets than required to cast/put on stack.
    InsufficientLegalModes {
        /// Modes required.
        required: usize,
        /// Modes with legal targets.
        available: usize,
    },
}

/// Validates modal target legality given per-mode legality flags (CR 700.2a, CR 608.2b).
#[must_use]
pub fn validate_modal_targets(
    mode_has_legal_target: &[bool],
    required_modes: usize,
) -> ModalTargetLegality {
    let valid_modes: Vec<usize> = mode_has_legal_target
        .iter()
        .enumerate()
        .filter_map(|(idx, &ok)| ok.then_some(idx))
        .collect();
    if valid_modes.is_empty() && required_modes > 0 {
        return ModalTargetLegality::IllegalNoTargets;
    }
    if valid_modes.len() < required_modes {
        return ModalTargetLegality::InsufficientLegalModes {
            required: required_modes,
            available: valid_modes.len(),
        };
    }
    ModalTargetLegality::Legal { valid_modes }
}

// ============================================================================
// 2. Layer 6 & Layer 7a-7d Ordering (CR 613.1f-g, 613.4a-d)
// ============================================================================

/// Helper delegating Layer 6 and Layer 7a-7d dependency evaluation to
/// [`evaluate_layer6_layer7_ordered`].
#[must_use]
pub fn evaluate_wave_u_layers67(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
    explicit_edges: &[LayerDependencyEdge],
    skip_if_source_stripped: bool,
) -> Layer6Layer7Trace {
    evaluate_layer6_layer7_ordered(base, effects, explicit_edges, skip_if_source_stripped)
}

/// Applies Layer 7c `+1/+1` and `-1/-1` counter modifiers to `(power, toughness)` (CR 613.4c).
#[must_use]
pub const fn apply_layer7c_counters(
    pt: (i32, i32),
    plus_one_counters: i32,
    minus_one_counters: i32,
) -> (i32, i32) {
    let net = plus_one_counters.saturating_sub(minus_one_counters);
    (pt.0.saturating_add(net), pt.1.saturating_add(net))
}

/// Swaps power and toughness in Layer 7d (CR 613.4d).
#[must_use]
pub const fn apply_layer7d_switch(pt: (i32, i32)) -> (i32, i32) {
    (pt.1, pt.0)
}

// ============================================================================
// 3. Protection (DEBT), Hexproof, Shroud, Ward & Indestructible (CR 702)
// ============================================================================

/// Verdict for targeting a permanent with Shroud (CR 702.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShroudVerdict {
    /// Targeting proceeds normally.
    Allowed,
    /// Blocked because Shroud forbids targeting by both opponents and the controller.
    BlockedByShroud,
}

/// Evaluates Shroud targeting legality (CR 702.18).
#[must_use]
pub const fn shroud_blocks_targeting(has_shroud: bool) -> ShroudVerdict {
    if has_shroud {
        ShroudVerdict::BlockedByShroud
    } else {
        ShroudVerdict::Allowed
    }
}

/// Removal event kind tested against Indestructible (CR 702.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndestructibleRemovalKind {
    /// Destroy effect (e.g. Murder, Wrath of God).
    Destroy,
    /// Lethal combat or noncombat damage (CR 704.5g).
    LethalDamage,
    /// Exile effect (e.g. Swords to Plowshares).
    Exile,
    /// Sacrifice effect (e.g. Edict).
    Sacrifice,
    /// Toughness reduced to 0 or less (CR 704.5f).
    MinusToughnessToZero,
}

/// Verdict for whether a permanent survives an attempted removal event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndestructibleVerdict {
    /// Permanent stays on the battlefield.
    Survives,
    /// Permanent leaves the battlefield despite Indestructible (or because it lacks it).
    LeavesBattlefield,
}

/// Evaluates Indestructible against destruction, damage, exile, sacrifice, and 0 toughness.
#[must_use]
pub const fn evaluate_indestructible_removal(
    has_indestructible: bool,
    kind: IndestructibleRemovalKind,
) -> IndestructibleVerdict {
    match kind {
        IndestructibleRemovalKind::Destroy | IndestructibleRemovalKind::LethalDamage => {
            if has_indestructible {
                IndestructibleVerdict::Survives
            } else {
                IndestructibleVerdict::LeavesBattlefield
            }
        }
        IndestructibleRemovalKind::Exile
        | IndestructibleRemovalKind::Sacrifice
        | IndestructibleRemovalKind::MinusToughnessToZero => {
            IndestructibleVerdict::LeavesBattlefield
        }
    }
}

/// Re-exports [`evaluate_protection_debt`] for Wave U DEBT scenarios (CR 702.16).
#[must_use]
pub const fn check_protection_debt_wave_u(
    protected_from_source: bool,
    domain: ProtectionDomain,
) -> DebtVerdict {
    evaluate_protection_debt(protected_from_source, domain)
}

/// Re-exports [`hexproof_blocks_targeting`] for Wave U Hexproof scenarios (CR 702.11).
#[must_use]
pub fn check_hexproof_wave_u(
    filter: &HexproofFilter,
    is_opponent: bool,
    source_colors: ColorIdentity,
    source_types: &[&str],
) -> bool {
    hexproof_blocks_targeting(filter, is_opponent, source_colors, source_types)
}

/// Re-exports [`resolve_ward`] for Wave U Ward scenarios (CR 702.21).
#[must_use]
pub const fn check_ward_wave_u(ward_paid: bool, spell_uncounterable: bool) -> WardOutcome {
    resolve_ward(ward_paid, spell_uncounterable)
}

// ============================================================================
// 4. Planeswalker Loyalty, Emblems, Saga-vs-Blood-Moon & Redirect (CR 306, 114, 714)
// ============================================================================

/// Outcome of activating a planeswalker loyalty ability (CR 306.5d, CR 606.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoyaltyActivationOutcome {
    /// Activated cleanly with updated loyalty counters.
    Activated {
        /// Loyalty counters remaining after paying the cost.
        new_loyalty: u32,
    },
    /// Rejected because loyalty counters are below the negative cost magnitude.
    RejectedInsufficientLoyalty,
    /// Rejected because a loyalty ability on this permanent was already activated this turn.
    RejectedAlreadyActivated,
}

/// Evaluates activating a planeswalker loyalty ability (supports Chain Veil extra activation).
#[must_use]
pub const fn activate_pw_loyalty_ability(
    current_loyalty: u32,
    cost: i32,
    already_activated_this_turn: bool,
    has_chain_veil_bonus: bool,
) -> LoyaltyActivationOutcome {
    if already_activated_this_turn && !has_chain_veil_bonus {
        return LoyaltyActivationOutcome::RejectedAlreadyActivated;
    }
    if cost >= 0 {
        let add = cost as u32;
        LoyaltyActivationOutcome::Activated {
            new_loyalty: current_loyalty.saturating_add(add),
        }
    } else {
        let sub = cost.unsigned_abs();
        if current_loyalty < sub {
            LoyaltyActivationOutcome::RejectedInsufficientLoyalty
        } else {
            LoyaltyActivationOutcome::Activated {
                new_loyalty: current_loyalty - sub,
            }
        }
    }
}

/// Command-zone emblem durability verdict (CR 114.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmblemInteractionVerdict {
    /// Emblems are not permanents and cannot be destroyed, exiled, or bounced by sweeps.
    ImmuneInCommandZone,
}

/// Emblems always persist in the command zone regardless of battlefield sweeps (CR 114.4).
#[must_use]
pub const fn emblem_survives_board_wipe() -> EmblemInteractionVerdict {
    EmblemInteractionVerdict::ImmuneInCommandZone
}

/// Verdict for Urza's Saga interacting with Blood Moon (CR 305.7, CR 714.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SagaBloodMoonVerdict {
    /// Saga retains its chapter abilities and remains on the battlefield.
    RemainsOnBattlefield,
    /// Blood Moon strips abilities from Urza's Saga so max chapter becomes 0;
    /// SBA sacrifices it immediately with zero chapters left.
    SacrificedZeroFinalChapter,
}

/// Evaluates whether a Saga is sacrificed by SBA when Blood Moon applies (CR 305.7, 714.4).
#[must_use]
pub const fn evaluate_saga_under_blood_moon(
    is_land_saga: bool,
    is_nonbasic: bool,
    blood_moon_active: bool,
) -> SagaBloodMoonVerdict {
    if is_land_saga && is_nonbasic && blood_moon_active {
        SagaBloodMoonVerdict::SacrificedZeroFinalChapter
    } else {
        SagaBloodMoonVerdict::RemainsOnBattlefield
    }
}

/// Outcome of redirecting combat damage from a player to a planeswalker (CR 510.1a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatRedirectOutcome {
    /// Part or all of combat damage redirected to a planeswalker.
    RedirectedToPlaneswalker {
        /// Damage dealt to the planeswalker (loyalty removed).
        pw_damage: u32,
        /// Remainder dealt to the player.
        player_damage: u32,
    },
    /// No redirect occurred; full damage dealt to the player.
    DealtToPlayer {
        /// Damage dealt to the player.
        player_damage: u32,
    },
}

/// Applies a combat-damage redirection to a planeswalker if one exists.
#[must_use]
pub const fn redirect_combat_damage_to_pw(
    damage: u32,
    redirect_amount: u32,
    pw_exists: bool,
) -> CombatRedirectOutcome {
    if !pw_exists || redirect_amount == 0 || damage == 0 {
        return CombatRedirectOutcome::DealtToPlayer {
            player_damage: damage,
        };
    }
    let pw_damage = if redirect_amount < damage {
        redirect_amount
    } else {
        damage
    };
    CombatRedirectOutcome::RedirectedToPlaneswalker {
        pw_damage,
        player_damage: damage - pw_damage,
    }
}
