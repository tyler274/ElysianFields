#![forbid(unsafe_code)]

use ef_ecs_verifier::{
    ArchetypeSlotState, ConflictKind, DeferredEventKind, EcsVerifierBoundsError,
    InvariantCheckAccounting, InvariantOutcome, MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES,
    ScheduleSpec, SystemAccessSpec, clamp_archetype_capacity, next_entity_generation_checked,
    run_ecs_verifier_showcase, validate_archetype_entity_count, validate_invariant_accounting,
    verify_schedule,
};

#[test]
fn archetype_capacity_and_generation_counters_fail_closed_without_wrapping() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert_eq!(validate_archetype_entity_count(0, 10), Ok(0));
    assert_eq!(
        validate_archetype_entity_count(11, 10),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 11,
            max_entities: 10,
        })
    );

    assert_eq!(next_entity_generation_checked(1), Ok(2));
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );

    let full = ArchetypeSlotState {
        entity_count: u64::MAX,
        max_entities: MAX_ARCHETYPE_ENTITIES,
        generation: u32::MAX,
    };
    assert!(full.spawn_entity().is_err());
    assert!(full.bump_generation().is_err());
}

#[test]
fn invariant_accounting_rejects_zero_total_mismatch_and_u64_overflow() {
    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, u64::MAX),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );
    assert_eq!(
        validate_invariant_accounting(1, 1, 1, 4),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed: 1,
            failed: 1,
            skipped: 1,
            total: 4,
        })
    );

    let ledger = InvariantCheckAccounting::new(2, 1, 0, 3).expect("conserved");
    assert!(ledger.is_conserved());
    let updated = ledger
        .record_checked(InvariantOutcome::Skipped)
        .expect("record ok");
    assert_eq!(updated.total, 4);
    assert_eq!(updated.skipped, 1);
    assert!(updated.is_conserved());
}

#[test]
fn showcase_and_synthetic_residual_conflict_are_deterministic() {
    let report_a = run_ecs_verifier_showcase();
    let report_b = run_ecs_verifier_showcase();
    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert!(report_a.all_production_audits_sound);
    assert!(report_a.residual_detector_verified);

    let unsynced = ScheduleSpec::new("g144_unsynced")
        .with_system(
            SystemAccessSpec::new("writer")
                .with_writes(["cmd_buf"])
                .with_deferred(DeferredEventKind::Create, "cards"),
        )
        .with_system(
            SystemAccessSpec::new("reader")
                .with_reads(["cards"])
                .with_writes(["view"]),
        );
    let verified = verify_schedule(&unsynced).expect("valid schedule");
    assert!(!verified.is_sound);
    assert!(
        verified
            .residual_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
    );
    assert!(verified.wave_plan_verified_sound);
}
