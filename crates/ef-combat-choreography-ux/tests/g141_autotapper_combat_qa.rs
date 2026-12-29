#![forbid(unsafe_code)]
//! Wave G141.30 QA suite for `ef-combat-choreography-ux`.
//!
//! Covers:
//! - Ordered multi-blocker damage assignment with Deathtouch, Trample, and Indestructible
//! - Manual CR 510 assignment validation (length, total, ordering, Trample legality)
//! - First Strike vs Double Strike step splitting and Commander 21-damage threshold
//! - Deterministic plan digests and pair-assignment conservation

use ef_combat_choreography_ux::{
    BlockerDamageSpec, COMMANDER_LETHAL_DAMAGE, CombatDamageError, CombatDamageStrikePhase,
    CombatKeywordFlags, assign_combat_damage_ordered, assign_damage_pair_pure,
    lethal_damage_threshold_pure, strike_phase_plan_pure, validate_manual_combat_assignment,
};

#[test]
fn deathtouch_trample_and_indestructible_conserve_ordered_damage() {
    let blockers = [
        BlockerDamageSpec {
            blocker_id: 10,
            toughness: 5,
            already_marked_damage: 0,
            indestructible: true,
        },
        BlockerDamageSpec {
            blocker_id: 20,
            toughness: 4,
            already_marked_damage: 4, // already lethal marked -> threshold 0
            indestructible: false,
        },
        BlockerDamageSpec {
            blocker_id: 30,
            toughness: 6,
            already_marked_damage: 0,
            indestructible: false,
        },
    ];
    let keywords = CombatKeywordFlags {
        bits: CombatKeywordFlags::DEATHTOUCH
            | CombatKeywordFlags::TRAMPLE
            | CombatKeywordFlags::LIFELINK,
    };

    // Attacker power 5 with Deathtouch + Trample + Lifelink:
    // b10 (indestructible): 1 (lethal threshold under DT, NOT destroyed)
    // b20 (4 marked / 4 toughness): 0 (already lethal)
    // b30: 1 (lethal threshold under DT, destroyed)
    // defending player: 3
    let plan_a =
        assign_combat_damage_ordered(5, &blockers, keywords, CombatDamageStrikePhase::Regular)
            .expect("valid plan");
    let plan_b =
        assign_combat_damage_ordered(5, &blockers, keywords, CombatDamageStrikePhase::Regular)
            .expect("repeat plan");
    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.total_assigned, 5);
    assert_eq!(plan_a.lifelink_gain, 5);
    assert_eq!(plan_a.damage_to_defending_player, 3);
    assert_eq!(plan_a.blocker_results[0].assigned_damage, 1);
    assert!(plan_a.blocker_results[0].is_lethal);
    assert!(!plan_a.blocker_results[0].is_destroyed);
    assert_eq!(plan_a.blocker_results[1].assigned_damage, 0);
    assert!(plan_a.blocker_results[1].is_lethal);
    assert_eq!(plan_a.blocker_results[2].assigned_damage, 1);
    assert!(plan_a.blocker_results[2].is_destroyed);

    // Pure helper consistency check for non-DT vs DT.
    assert_eq!(lethal_damage_threshold_pure(5, 2, false), 3);
    assert_eq!(lethal_damage_threshold_pure(5, 2, true), 1);
    assert_eq!(lethal_damage_threshold_pure(3, 5, true), 0);

    // Pure pair assignment without Trample puts excess on first blocker.
    let (d0, d1, player) = assign_damage_pair_pure(10, 2, 0, 3, 0, CombatKeywordFlags { bits: 0 });
    assert_eq!((d0, d1, player), (7, 3, 0));
}

#[test]
fn manual_assignment_validator_rejects_illegal_splits() {
    let blockers = [
        BlockerDamageSpec {
            blocker_id: 1,
            toughness: 4,
            already_marked_damage: 0,
            indestructible: false,
        },
        BlockerDamageSpec {
            blocker_id: 2,
            toughness: 3,
            already_marked_damage: 0,
            indestructible: false,
        },
    ];
    let plain = CombatKeywordFlags { bits: 0 };
    let trample = CombatKeywordFlags {
        bits: CombatKeywordFlags::TRAMPLE,
    };

    assert_eq!(
        validate_manual_combat_assignment(5, &blockers, &[5], 0, plain),
        Err(CombatDamageError::AssignmentLengthMismatch {
            blockers: 2,
            assigned: 1,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(5, &blockers, &[2, 2], 0, plain),
        Err(CombatDamageError::TotalMismatch {
            assigned_sum: 4,
            attacker_power: 5,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(5, &blockers, &[2, 3], 0, plain),
        Err(CombatDamageError::NonLethalBeforeNextBlocker {
            blocker_index: 0,
            assigned: 2,
            lethal_required: 4,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(8, &blockers, &[4, 3], 1, plain),
        Err(CombatDamageError::ExcessToPlayerWithoutTrample { excess: 1 })
    );
    assert_eq!(
        validate_manual_combat_assignment(8, &blockers, &[4, 2], 2, trample),
        Err(CombatDamageError::TrampleWithoutLethalBlockers {
            blocker_index: 1,
            assigned: 2,
            lethal_required: 3,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(8, &blockers, &[4, 3], 1, trample),
        Ok(())
    );

    // Over-assigned splits at u32::MAX must fail closed rather than saturating to equality.
    assert_eq!(
        validate_manual_combat_assignment(u32::MAX, &blockers, &[u32::MAX, 1], 0, plain),
        Err(CombatDamageError::TotalMismatch {
            assigned_sum: u32::MAX,
            attacker_power: u32::MAX,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(u32::MAX, &blockers, &[u32::MAX, 0], 1, trample),
        Err(CombatDamageError::TotalMismatch {
            assigned_sum: u32::MAX,
            attacker_power: u32::MAX,
        })
    );
}

#[test]
fn first_strike_double_strike_and_commander_lethal_split_hold() {
    let fs = strike_phase_plan_pure(
        11,
        CombatKeywordFlags {
            bits: CombatKeywordFlags::FIRST_STRIKE,
        },
    );
    assert!(fs.first_strike_active && !fs.regular_strike_active);
    assert_eq!(fs.total_combat_damage, 11);
    assert!(!fs.lethal_commander_hit);

    let ds = strike_phase_plan_pure(
        11,
        CombatKeywordFlags {
            bits: CombatKeywordFlags::DOUBLE_STRIKE,
        },
    );
    assert!(ds.first_strike_active && ds.regular_strike_active);
    assert_eq!(ds.first_strike_damage, 11);
    assert_eq!(ds.regular_strike_damage, 11);
    assert_eq!(ds.total_combat_damage, 22);
    assert!(ds.total_combat_damage >= COMMANDER_LETHAL_DAMAGE);
    assert!(ds.lethal_commander_hit);

    // Extreme power saturates cleanly without wrapping.
    let huge = strike_phase_plan_pure(
        u32::MAX,
        CombatKeywordFlags {
            bits: CombatKeywordFlags::DOUBLE_STRIKE,
        },
    );
    assert_eq!(huge.total_combat_damage, u32::MAX);
    assert!(huge.lethal_commander_hit);
}
