//! Pure-integer CR 510 combat damage assignment conservation with Deathtouch (CR 702.2b),
//! Trample (CR 702.19b), First Strike (CR 702.7), and Double Strike (CR 702.4) splitting.
//!
//! Reuses [`CombatKeywordFlags`] from [`crate::kinetic_combat_juice`],
//! [`COMMANDER_LETHAL_DAMAGE`] from [`crate::types`], and [`crate::digest::fnv1a_64`].
//! Zero floats, zero unordered maps, zero-Bevy, `wasm32`-clean, and strictly deterministic.

use serde::{Deserialize, Serialize};

use crate::digest::fnv1a_64;
use crate::kinetic_combat_juice::CombatKeywordFlags;
use crate::types::COMMANDER_LETHAL_DAMAGE;

/// Maximum ordered blockers accepted per attacker assignment plan.
pub const MAX_ORDERED_BLOCKERS: usize = 8;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const COMBAT_DAMAGE_KANI_HARNESS_COUNT: usize = 2;

/// Combat damage step executing the assignment (CR 510.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatDamageStrikePhase {
    /// First combat damage step (First Strike and Double Strike attackers).
    FirstStrike,
    /// Second / regular combat damage step (normal and Double Strike attackers).
    Regular,
}

/// Public snapshot of one blocking creature in declared damage-assignment order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerDamageSpec {
    /// Stable integer blocker identifier.
    pub blocker_id: u32,
    /// Blocker toughness (`0..=u16::MAX`).
    pub toughness: u16,
    /// Damage already marked on this blocker earlier in the turn.
    pub already_marked_damage: u16,
    /// Whether this blocker has Indestructible (still requires lethal for Trample, never destroyed).
    pub indestructible: bool,
}

/// Validation failure returned by checked CR 510 combat damage routines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatDamageError {
    /// More blockers supplied than [`MAX_ORDERED_BLOCKERS`].
    BlockerCountExceedsCap { count: usize, max: usize },
    /// Blocker slice and assigned damage slice lengths do not match.
    AssignmentLengthMismatch { blockers: usize, assigned: usize },
    /// Assigned damage does not exactly equal attacker power.
    TotalMismatch {
        assigned_sum: u32,
        attacker_power: u32,
    },
    /// Damage assigned past a blocker that has not received lethal damage (CR 510.1c).
    NonLethalBeforeNextBlocker {
        blocker_index: usize,
        assigned: u32,
        lethal_required: u32,
    },
    /// Trample damage assigned to player before every blocker received lethal (CR 702.19b).
    TrampleWithoutLethalBlockers {
        blocker_index: usize,
        assigned: u32,
        lethal_required: u32,
    },
    /// Excess damage assigned to defending player without Trample.
    ExcessToPlayerWithoutTrample { excess: u32 },
}

/// Per-blocker outcome computed by [`assign_combat_damage_ordered`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerAssignmentResult {
    /// Matching blocker identifier.
    pub blocker_id: u32,
    /// Combat damage assigned to this blocker.
    pub assigned_damage: u32,
    /// Minimum lethal damage threshold under current damage and Deathtouch rules.
    pub lethal_required: u32,
    /// True when `assigned_damage >= lethal_required` (and toughness > 0 or already marked).
    pub is_lethal: bool,
    /// True when lethal damage destroys this blocker (`is_lethal && !indestructible`).
    pub is_destroyed: bool,
}

/// Complete conserved CR 510 combat damage assignment plan for one attacker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatDamageAssignmentPlan {
    /// Attacking creature's total power for this damage step.
    pub attacker_power: u32,
    /// Strike phase being resolved.
    pub strike_phase: CombatDamageStrikePhase,
    /// Ordered blocker damage allocations.
    pub blocker_results: Vec<BlockerAssignmentResult>,
    /// Damage spilling through to the defending player or planeswalker.
    pub damage_to_defending_player: u32,
    /// Exact sum of blocker allocations plus player damage (`== attacker_power`).
    pub total_assigned: u32,
    /// Life gained by controller if attacker has Lifelink.
    pub lifelink_gain: u32,
    /// Deterministic 64-bit digest reusing `ef_core::digest::fnv1a_64`.
    pub plan_digest_u64: u64,
}

/// First-Strike vs Regular-Strike damage split for a single attacker (CR 702.4 / 702.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoubleStrikeSplitPlan {
    /// Whether attacker deals damage during the first combat damage step.
    pub first_strike_active: bool,
    /// Whether attacker deals damage during the regular combat damage step.
    pub regular_strike_active: bool,
    /// Damage dealt during the first combat damage step.
    pub first_strike_damage: u32,
    /// Damage dealt during the regular combat damage step.
    pub regular_strike_damage: u32,
    /// Combined damage across both steps (saturating at `u32::MAX`).
    pub total_combat_damage: u32,
    /// True if combined damage reaches [`COMMANDER_LETHAL_DAMAGE`] (`21`, CR 903.10a).
    pub lethal_commander_hit: bool,
}

/// Returns the lethal combat damage threshold required for a blocker (CR 510.1c / 702.2b).
///
/// Indestructible does not alter the lethal assignment threshold required for ordering
/// or Trample (CR 702.12b / 702.19b).
#[must_use]
pub const fn lethal_damage_threshold_pure(
    toughness: u16,
    already_marked: u16,
    has_deathtouch: bool,
) -> u32 {
    let remaining = toughness.saturating_sub(already_marked);
    if remaining == 0 {
        0
    } else if has_deathtouch {
        1
    } else {
        remaining as u32
    }
}

/// Splits an attacker's combat damage across First Strike and Regular damage steps.
#[must_use]
pub const fn strike_phase_plan_pure(
    attacker_power: u32,
    keywords: CombatKeywordFlags,
) -> DoubleStrikeSplitPlan {
    let has_ds = (keywords.bits & CombatKeywordFlags::DOUBLE_STRIKE) != 0;
    let has_fs = (keywords.bits & CombatKeywordFlags::FIRST_STRIKE) != 0;
    let first_strike_active = has_ds || has_fs;
    let regular_strike_active = has_ds || !has_fs;
    let first_strike_damage = if first_strike_active {
        attacker_power
    } else {
        0
    };
    let regular_strike_damage = if regular_strike_active {
        attacker_power
    } else {
        0
    };
    let total_combat_damage = first_strike_damage.saturating_add(regular_strike_damage);
    let lethal_commander_hit = total_combat_damage >= COMMANDER_LETHAL_DAMAGE;
    DoubleStrikeSplitPlan {
        first_strike_active,
        regular_strike_active,
        first_strike_damage,
        regular_strike_damage,
        total_combat_damage,
        lethal_commander_hit,
    }
}

/// Pure fixed-arity CR 510 greedy assignment for two ordered blockers.
///
/// Returns `(damage_blocker_0, damage_blocker_1, damage_player)` with the exact
/// conservation invariant `damage_blocker_0 + damage_blocker_1 + damage_player == attacker_power`.
#[must_use]
pub const fn assign_damage_pair_pure(
    attacker_power: u32,
    b0_toughness: u16,
    b0_marked: u16,
    b1_toughness: u16,
    b1_marked: u16,
    keywords: CombatKeywordFlags,
) -> (u32, u32, u32) {
    let has_dt = (keywords.bits & CombatKeywordFlags::DEATHTOUCH) != 0;
    let has_trample = (keywords.bits & CombatKeywordFlags::TRAMPLE) != 0;

    let req0 = lethal_damage_threshold_pure(b0_toughness, b0_marked, has_dt);
    let mut d0 = if attacker_power < req0 {
        attacker_power
    } else {
        req0
    };
    let rem0 = attacker_power - d0;

    let req1 = lethal_damage_threshold_pure(b1_toughness, b1_marked, has_dt);
    let d1 = if rem0 < req1 { rem0 } else { req1 };
    let excess = rem0 - d1;

    let player = if excess > 0 && has_trample {
        excess
    } else {
        d0 += excess;
        0
    };
    (d0, d1, player)
}

/// Computes a legal, strictly conserved CR 510 combat damage assignment for ordered blockers.
pub fn assign_combat_damage_ordered(
    attacker_power: u32,
    blockers: &[BlockerDamageSpec],
    keywords: CombatKeywordFlags,
    strike_phase: CombatDamageStrikePhase,
) -> Result<CombatDamageAssignmentPlan, CombatDamageError> {
    if blockers.len() > MAX_ORDERED_BLOCKERS {
        return Err(CombatDamageError::BlockerCountExceedsCap {
            count: blockers.len(),
            max: MAX_ORDERED_BLOCKERS,
        });
    }

    let has_dt = (keywords.bits & CombatKeywordFlags::DEATHTOUCH) != 0;
    let has_trample = (keywords.bits & CombatKeywordFlags::TRAMPLE) != 0;
    let has_lifelink = (keywords.bits & CombatKeywordFlags::LIFELINK) != 0;

    let mut remaining = attacker_power;
    let mut results = Vec::with_capacity(blockers.len());

    for spec in blockers {
        let req = lethal_damage_threshold_pure(spec.toughness, spec.already_marked_damage, has_dt);
        let assigned = remaining.min(req);
        remaining -= assigned;
        results.push(BlockerAssignmentResult {
            blocker_id: spec.blocker_id,
            assigned_damage: assigned,
            lethal_required: req,
            is_lethal: false,
            is_destroyed: false,
        });
    }

    let damage_to_defending_player = if blockers.is_empty() || has_trample {
        remaining
    } else {
        results[0].assigned_damage = results[0].assigned_damage.saturating_add(remaining);
        0
    };

    let mut total_assigned = damage_to_defending_player;
    let mut digest_buf = Vec::with_capacity(12 + results.len() * 8);
    digest_buf.extend_from_slice(&attacker_power.to_le_bytes());
    digest_buf.extend_from_slice(&damage_to_defending_player.to_le_bytes());
    digest_buf.push(keywords.bits);
    digest_buf.push(match strike_phase {
        CombatDamageStrikePhase::FirstStrike => 0,
        CombatDamageStrikePhase::Regular => 1,
    });

    for (res, spec) in results.iter_mut().zip(blockers.iter()) {
        res.is_lethal = res.assigned_damage >= res.lethal_required;
        res.is_destroyed = res.is_lethal && !spec.indestructible;
        total_assigned = total_assigned.saturating_add(res.assigned_damage);
        digest_buf.extend_from_slice(&res.blocker_id.to_le_bytes());
        digest_buf.extend_from_slice(&res.assigned_damage.to_le_bytes());
    }

    let lifelink_gain = if has_lifelink { total_assigned } else { 0 };
    let plan_digest_u64 = fnv1a_64(&digest_buf);

    Ok(CombatDamageAssignmentPlan {
        attacker_power,
        strike_phase,
        blocker_results: results,
        damage_to_defending_player,
        total_assigned,
        lifelink_gain,
        plan_digest_u64,
    })
}

/// Validates a manual CR 510 combat damage assignment against conservation, blocker ordering,
/// Deathtouch lethal rules, and Trample legality.
pub fn validate_manual_combat_assignment(
    attacker_power: u32,
    blockers: &[BlockerDamageSpec],
    assigned_to_blockers: &[u32],
    assigned_to_player: u32,
    keywords: CombatKeywordFlags,
) -> Result<(), CombatDamageError> {
    if blockers.len() > MAX_ORDERED_BLOCKERS {
        return Err(CombatDamageError::BlockerCountExceedsCap {
            count: blockers.len(),
            max: MAX_ORDERED_BLOCKERS,
        });
    }
    if blockers.len() != assigned_to_blockers.len() {
        return Err(CombatDamageError::AssignmentLengthMismatch {
            blockers: blockers.len(),
            assigned: assigned_to_blockers.len(),
        });
    }

    let has_dt = (keywords.bits & CombatKeywordFlags::DEATHTOUCH) != 0;
    let has_trample = (keywords.bits & CombatKeywordFlags::TRAMPLE) != 0;

    let mut sum = u128::from(assigned_to_player);
    for &dmg in assigned_to_blockers {
        sum = sum.saturating_add(u128::from(dmg));
    }
    if sum != u128::from(attacker_power) {
        return Err(CombatDamageError::TotalMismatch {
            assigned_sum: sum.min(u128::from(u32::MAX)) as u32,
            attacker_power,
        });
    }

    if !blockers.is_empty() && assigned_to_player > 0 && !has_trample {
        return Err(CombatDamageError::ExcessToPlayerWithoutTrample {
            excess: assigned_to_player,
        });
    }

    for (idx, (spec, &assigned)) in blockers.iter().zip(assigned_to_blockers.iter()).enumerate() {
        let req = lethal_damage_threshold_pure(spec.toughness, spec.already_marked_damage, has_dt);
        let assigned_to_later = assigned_to_blockers[idx + 1..].iter().any(|&d| d > 0);
        if assigned_to_later && assigned < req {
            return Err(CombatDamageError::NonLethalBeforeNextBlocker {
                blocker_index: idx,
                assigned,
                lethal_required: req,
            });
        }
        if assigned_to_player > 0 && assigned < req {
            return Err(CombatDamageError::TrampleWithoutLethalBlockers {
                blocker_index: idx,
                assigned,
                lethal_required: req,
            });
        }
    }

    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_cr510_pair_assignment_conserves_damage_and_trample() {
        let power: u32 = kani::any();
        let t0: u16 = kani::any();
        let m0: u16 = kani::any();
        let t1: u16 = kani::any();
        let m1: u16 = kani::any();
        let bits: u8 = kani::any();
        let keywords = CombatKeywordFlags { bits };

        let has_dt = (bits & CombatKeywordFlags::DEATHTOUCH) != 0;
        let has_trample = (bits & CombatKeywordFlags::TRAMPLE) != 0;

        let (d0, d1, player) = assign_damage_pair_pure(power, t0, m0, t1, m1, keywords);
        let sum = (d0 as u64) + (d1 as u64) + (player as u64);
        assert!(sum == power as u64);

        let req0 = lethal_damage_threshold_pure(t0, m0, has_dt);
        let req1 = lethal_damage_threshold_pure(t1, m1, has_dt);
        if has_dt && t0 > m0 {
            assert!(req0 == 1);
        }
        if player > 0 {
            assert!(has_trample);
            assert!(d0 >= req0);
            assert!(d1 >= req1);
        }
        if d1 > 0 {
            assert!(d0 >= req0);
        }
    }

    #[kani::proof]
    fn kani_double_strike_split_conservation_and_bounds() {
        let power: u32 = kani::any();
        let bits: u8 = kani::any();
        let keywords = CombatKeywordFlags { bits };

        let plan = strike_phase_plan_pure(power, keywords);
        assert!(
            plan.first_strike_damage
                .saturating_add(plan.regular_strike_damage)
                == plan.total_combat_damage
        );
        assert!(plan.lethal_commander_hit == (plan.total_combat_damage >= COMMANDER_LETHAL_DAMAGE));

        let has_ds = (bits & CombatKeywordFlags::DOUBLE_STRIKE) != 0;
        let has_fs = (bits & CombatKeywordFlags::FIRST_STRIKE) != 0;
        if has_ds {
            assert!(plan.first_strike_active && plan.regular_strike_active);
            assert!(plan.first_strike_damage == power && plan.regular_strike_damage == power);
        } else if has_fs {
            assert!(plan.first_strike_active && !plan.regular_strike_active);
            assert!(plan.first_strike_damage == power && plan.regular_strike_damage == 0);
        } else {
            assert!(!plan.first_strike_active && plan.regular_strike_active);
            assert!(plan.first_strike_damage == 0 && plan.regular_strike_damage == power);
        }
    }
}
