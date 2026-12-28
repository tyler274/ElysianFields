#![forbid(unsafe_code)]

//! G143 QA verifying static ECS verifier determinism, residual-conflict detection,
//! archetype capacity/generation bounds, and invariant-check accounting conservation.

use ef_ecs_verifier::{
    ArchetypeSlotState, ConflictKind, DEFAULT_MAX_ARCHETYPE_ENTITIES, DeferredEventKind,
    EcsVerifierBoundsError, INITIAL_ENTITY_GENERATION, InvariantCheckAccounting, InvariantOutcome,
    MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES, ScheduleSpec, SystemAccessSpec,
    clamp_archetype_capacity, next_entity_generation_checked, run_ecs_verifier_showcase,
    run_ecs_verifier_showcase_json, validate_invariant_accounting, verify_schedule,
};

#[test]
fn ecs_verifier_showcase_and_residual_conflict_detection_are_deterministic() {
    let report_a = run_ecs_verifier_showcase();
    let report_b = run_ecs_verifier_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_production_audits_sound);
    assert!(report_a.residual_detector_verified);
    assert_ne!(report_a.report_digest, 0);

    let json = run_ecs_verifier_showcase_json().expect("showcase json");
    assert!(json.is_ascii());

    let unsynced = ScheduleSpec::new("g143_unsynced_probe")
        .with_system(
            SystemAccessSpec::new("writer_cmd")
                .with_writes(["cmd_buf"])
                .with_deferred(DeferredEventKind::Create, "tokens"),
        )
        .with_system(
            SystemAccessSpec::new("reader_tokens")
                .with_reads(["tokens"])
                .with_writes(["ui_model"]),
        );
    let result = verify_schedule(&unsynced).expect("valid schedule");
    assert!(!result.is_sound);
    assert!(
        result
            .residual_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
    );
    assert!(result.wave_plan_verified_sound);
}

#[test]
fn archetype_capacity_generation_and_invariant_accounting_fail_closed() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert_eq!(
        ArchetypeSlotState::default().max_entities,
        DEFAULT_MAX_ARCHETYPE_ENTITIES
    );
    assert_eq!(
        ArchetypeSlotState::default().generation,
        INITIAL_ENTITY_GENERATION
    );

    let one_slot = ArchetypeSlotState::new(1);
    let filled = one_slot.spawn_entity().expect("first spawn fits");
    assert_eq!(
        filled.spawn_entity(),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 2,
            max_entities: 1,
        })
    );

    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );
    let maxed_gen = ArchetypeSlotState {
        generation: u32::MAX,
        ..one_slot
    };
    assert_eq!(
        maxed_gen.bump_generation(),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );

    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(2, 1, 1, 3),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed: 2,
            failed: 1,
            skipped: 1,
            total: 3,
        })
    );
    let acct = InvariantCheckAccounting::new(1, 0, 0, 1).expect("conserved");
    assert!(acct.is_conserved());
    let next = acct
        .record_checked(InvariantOutcome::Failed)
        .expect("record failed");
    assert!(next.is_conserved());
    assert_eq!(next.passed, 1);
    assert_eq!(next.failed, 1);
    assert_eq!(next.total, 2);
}
