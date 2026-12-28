//! Integration tests for `ef_ecs_verifier::archetype_and_invariant_bounds`.

use ef_ecs_verifier::{
    ArchetypeSlotState, DEFAULT_MAX_ARCHETYPE_ENTITIES, ECS_VERIFIER_BOUNDS_KANI_HARNESS_COUNT,
    EcsVerifierBoundsError, InvariantCheckAccounting, InvariantOutcome, MAX_ARCHETYPE_ENTITIES,
    MIN_ARCHETYPE_ENTITIES, clamp_archetype_capacity, next_entity_generation_checked,
    validate_archetype_entity_count, validate_invariant_accounting,
};

#[test]
fn archetype_capacity_and_generation_wrap_safety_hold() {
    assert_eq!(ECS_VERIFIER_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(
        clamp_archetype_capacity(DEFAULT_MAX_ARCHETYPE_ENTITIES),
        DEFAULT_MAX_ARCHETYPE_ENTITIES
    );
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);

    assert_eq!(validate_archetype_entity_count(10, 10), Ok(10));
    assert_eq!(
        validate_archetype_entity_count(11, 10),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 11,
            max_entities: 10,
        })
    );

    let slot = ArchetypeSlotState::new(2)
        .spawn_entity()
        .expect("spawn 1")
        .spawn_entity()
        .expect("spawn 2");
    assert_eq!(
        slot.spawn_entity(),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 3,
            max_entities: 2,
        })
    );

    let bumped = slot.bump_generation().expect("bump generation");
    assert_eq!(bumped.generation, 2);
    assert_eq!(next_entity_generation_checked(u32::MAX - 1), Ok(u32::MAX));
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );
}

#[test]
fn invariant_check_accounting_enforces_exact_conservation() {
    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, u64::MAX),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );
    assert_eq!(
        validate_invariant_accounting(4, 1, 1, 7),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed: 4,
            failed: 1,
            skipped: 1,
            total: 7,
        })
    );

    let acc = InvariantCheckAccounting::new(8, 1, 1, 10).expect("valid conservation");
    assert!(acc.is_conserved());
    let next = acc
        .record_checked(InvariantOutcome::Passed)
        .expect("record pass");
    assert_eq!(next.passed, 9);
    assert_eq!(next.total, 11);
    assert!(next.is_conserved());
}
