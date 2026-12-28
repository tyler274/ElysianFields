#![forbid(unsafe_code)]
//! G145 zero-escape, schedule soundness, and archetype bounds QA suite for `ef-ecs-verifier`.

use ef_ecs_verifier::{
    ArchetypeSlotState, EcsVerifierBoundsError, INITIAL_ENTITY_GENERATION,
    InvariantCheckAccounting, InvariantOutcome, MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES,
    clamp_archetype_capacity, next_entity_generation_checked, run_ecs_verifier_showcase,
    validate_archetype_entity_count, validate_invariant_accounting,
};

#[test]
fn g145_ecs_showcase_is_deterministic_and_sound() {
    let first = run_ecs_verifier_showcase();
    let second = run_ecs_verifier_showcase();
    assert_eq!(first, second);
    assert!(first.all_production_audits_sound);
    assert!(first.residual_detector_verified);
    assert_ne!(first.report_digest, 0);
}

#[test]
fn g145_archetype_capacity_and_generation_bounds_fail_closed() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert_eq!(
        validate_archetype_entity_count(MAX_ARCHETYPE_ENTITIES, u64::MAX),
        Ok(MAX_ARCHETYPE_ENTITIES)
    );
    assert!(matches!(
        validate_archetype_entity_count(MAX_ARCHETYPE_ENTITIES + 1, u64::MAX),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded { .. })
    ));

    let slot = ArchetypeSlotState::new(1);
    assert_eq!(slot.generation, INITIAL_ENTITY_GENERATION);
    let full = slot.spawn_entity().expect("first entity fits");
    assert!(matches!(
        full.spawn_entity(),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded { .. })
    ));

    assert_eq!(next_entity_generation_checked(1), Ok(2));
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );
}

#[test]
fn g145_invariant_accounting_conserves_counts_and_rejects_overflow() {
    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, u64::MAX),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );
    assert!(matches!(
        validate_invariant_accounting(1, 1, 0, 3),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch { .. })
    ));

    let acc = InvariantCheckAccounting::new(2, 0, 1, 3).expect("conserved");
    assert!(acc.is_conserved());
    let next = acc
        .record_checked(InvariantOutcome::Failed)
        .expect("record failed");
    assert_eq!(next.passed, 2);
    assert_eq!(next.failed, 1);
    assert_eq!(next.skipped, 1);
    assert_eq!(next.total, 4);
    assert!(next.is_conserved());
}
