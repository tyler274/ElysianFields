//! Integration tests for CR 510 combat damage conservation, Deathtouch,
//! Trample, Indestructible, Lifelink, and First/Double Strike splitting.

use ef_combat_choreography_ux::{
    BlockerDamageSpec, COMMANDER_LETHAL_DAMAGE, CombatDamageError, CombatDamageStrikePhase,
    CombatKeywordFlags, MAX_ORDERED_BLOCKERS, assign_combat_damage_ordered,
    assign_damage_pair_pure, lethal_damage_threshold_pure, strike_phase_plan_pure,
    validate_manual_combat_assignment,
};

fn kw(bits: u8) -> CombatKeywordFlags {
    CombatKeywordFlags { bits }
}

#[test]
fn deathtouch_trample_and_indestructible_conserve_damage_exactly() {
    let blockers = [
        BlockerDamageSpec {
            blocker_id: 101,
            toughness: 8,
            already_marked_damage: 0,
            indestructible: true,
        },
        BlockerDamageSpec {
            blocker_id: 102,
            toughness: 5,
            already_marked_damage: 2,
            indestructible: false,
        },
    ];

    let flags = kw(CombatKeywordFlags::DEATHTOUCH
        | CombatKeywordFlags::TRAMPLE
        | CombatKeywordFlags::LIFELINK);
    let plan = assign_combat_damage_ordered(6, &blockers, flags, CombatDamageStrikePhase::Regular)
        .expect("valid plan");

    // Deathtouch sets lethal threshold to 1 for each blocker even with Indestructible.
    assert_eq!(plan.blocker_results[0].assigned_damage, 1);
    assert!(plan.blocker_results[0].is_lethal);
    assert!(!plan.blocker_results[0].is_destroyed);

    assert_eq!(plan.blocker_results[1].assigned_damage, 1);
    assert!(plan.blocker_results[1].is_lethal);
    assert!(plan.blocker_results[1].is_destroyed);

    assert_eq!(plan.damage_to_defending_player, 4);
    assert_eq!(plan.total_assigned, 6);
    assert_eq!(plan.lifelink_gain, 6);

    // Matches fixed-arity pair helper identically.
    assert_eq!(assign_damage_pair_pure(6, 8, 0, 5, 2, flags), (1, 1, 4));

    // Manual validator accepts valid plan and rejects illegal deviations.
    assert!(validate_manual_combat_assignment(6, &blockers, &[1, 1], 4, flags).is_ok());
    assert_eq!(
        validate_manual_combat_assignment(6, &blockers, &[1, 1], 3, flags),
        Err(CombatDamageError::TotalMismatch {
            assigned_sum: 5,
            attacker_power: 6,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(
            6,
            &blockers,
            &[0, 1],
            5,
            kw(CombatKeywordFlags::DEATHTOUCH | CombatKeywordFlags::TRAMPLE),
        ),
        Err(CombatDamageError::NonLethalBeforeNextBlocker {
            blocker_index: 0,
            assigned: 0,
            lethal_required: 1,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(
            6,
            &blockers,
            &[1, 0],
            5,
            kw(CombatKeywordFlags::DEATHTOUCH | CombatKeywordFlags::TRAMPLE),
        ),
        Err(CombatDamageError::TrampleWithoutLethalBlockers {
            blocker_index: 1,
            assigned: 0,
            lethal_required: 1,
        })
    );
    assert_eq!(
        validate_manual_combat_assignment(
            6,
            &blockers,
            &[1, 1],
            4,
            kw(CombatKeywordFlags::DEATHTOUCH),
        ),
        Err(CombatDamageError::ExcessToPlayerWithoutTrample { excess: 4 })
    );
}

#[test]
fn non_trample_unblocked_and_double_strike_splits() {
    let blockers = [
        BlockerDamageSpec {
            blocker_id: 1,
            toughness: 3,
            already_marked_damage: 3,
            indestructible: false,
        },
        BlockerDamageSpec {
            blocker_id: 2,
            toughness: 4,
            already_marked_damage: 0,
            indestructible: false,
        },
    ];

    // Already-lethal blocker needs 0 additional damage!
    assert_eq!(lethal_damage_threshold_pure(3, 3, false), 0);
    assert_eq!(lethal_damage_threshold_pure(3, 3, true), 0);

    let no_trample =
        assign_combat_damage_ordered(7, &blockers, kw(0), CombatDamageStrikePhase::Regular)
            .expect("valid no-trample plan");
    assert_eq!(no_trample.blocker_results[0].assigned_damage, 3);
    assert_eq!(no_trample.blocker_results[1].assigned_damage, 4);
    assert_eq!(no_trample.damage_to_defending_player, 0);
    assert_eq!(no_trample.total_assigned, 7);

    // Unblocked creature sends full power to defending player.
    let unblocked = assign_combat_damage_ordered(
        11,
        &[],
        kw(CombatKeywordFlags::DOUBLE_STRIKE),
        CombatDamageStrikePhase::FirstStrike,
    )
    .expect("valid unblocked plan");
    assert_eq!(unblocked.damage_to_defending_player, 11);
    assert_eq!(unblocked.total_assigned, 11);

    // Double Strike hits lethal Commander threshold at 11 power (22 >= 21).
    let ds = strike_phase_plan_pure(11, kw(CombatKeywordFlags::DOUBLE_STRIKE));
    assert!(ds.first_strike_active && ds.regular_strike_active);
    assert_eq!(ds.total_combat_damage, 22);
    assert!(ds.total_combat_damage >= COMMANDER_LETHAL_DAMAGE);
    assert!(ds.lethal_commander_hit);

    let fs = strike_phase_plan_pure(11, kw(CombatKeywordFlags::FIRST_STRIKE));
    assert!(fs.first_strike_active && !fs.regular_strike_active);
    assert_eq!(fs.first_strike_damage, 11);
    assert_eq!(fs.regular_strike_damage, 0);
    assert!(!fs.lethal_commander_hit);

    // Over-cap blocker slice fails closed.
    let too_many: Vec<BlockerDamageSpec> = (0..=MAX_ORDERED_BLOCKERS)
        .map(|i| BlockerDamageSpec {
            blocker_id: i as u32,
            toughness: 1,
            already_marked_damage: 0,
            indestructible: false,
        })
        .collect();
    assert_eq!(
        assign_combat_damage_ordered(5, &too_many, kw(0), CombatDamageStrikePhase::Regular),
        Err(CombatDamageError::BlockerCountExceedsCap {
            count: MAX_ORDERED_BLOCKERS + 1,
            max: MAX_ORDERED_BLOCKERS,
        })
    );
}
