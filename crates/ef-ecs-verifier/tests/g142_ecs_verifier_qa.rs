//! G142 integration QA tests for `ef-ecs-verifier` covering archetype capacity
//! clamping, generation wrap safety, conserved invariant accounting, duplicate
//! & cycle rejections, concurrent/residual conflict detection, and deterministic
//! showcase digests.

#![forbid(unsafe_code)]

use ef_ecs_verifier::{
    ArchetypeSlotState, ConflictKind, DeferredEventKind, EcsVerifierBoundsError,
    InvariantCheckAccounting, InvariantOutcome, MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES,
    ScheduleSpec, SyncBarrierSpec, SystemAccessSpec, VerifierError, clamp_archetype_capacity,
    next_entity_generation_checked, partition_into_waves, run_ecs_verifier_showcase,
    validate_archetype_entity_count, validate_invariant_accounting, verify_schedule,
};

#[test]
fn archetype_capacity_generation_and_invariant_accounting_bounds() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert!(validate_archetype_entity_count(64, 64).is_ok());
    assert_eq!(
        validate_archetype_entity_count(65, 64),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 65,
            max_entities: 64
        })
    );
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );

    let slot = ArchetypeSlotState::new(1).spawn_entity().expect("spawn 1");
    assert_eq!(
        slot.spawn_entity(),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 2,
            max_entities: 1
        })
    );
    assert_eq!(
        ArchetypeSlotState {
            generation: u32::MAX,
            ..slot
        }
        .bump_generation(),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );

    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, u64::MAX),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );
    assert_eq!(
        validate_invariant_accounting(2, 1, 0, 4),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed: 2,
            failed: 1,
            skipped: 0,
            total: 4
        })
    );

    let acc = InvariantCheckAccounting::new(2, 1, 1, 4)
        .expect("valid")
        .record_checked(InvariantOutcome::Passed)
        .expect("record pass");
    assert_eq!(acc.passed, 3);
    assert_eq!(acc.total, 5);
    assert!(acc.is_conserved());
}

#[test]
fn schedule_verifier_catches_duplicates_cycles_and_unsynced_hazards() {
    let dup = ScheduleSpec::new("dup")
        .with_system(SystemAccessSpec::new("s"))
        .with_system(SystemAccessSpec::new("s"));
    assert_eq!(
        verify_schedule(&dup),
        Err(VerifierError::DuplicateSystem("s".to_owned()))
    );

    let cycle = ScheduleSpec::new("cycle")
        .with_system(SystemAccessSpec::new("a").after(["b"]))
        .with_system(SystemAccessSpec::new("b").after(["a"]));
    assert_eq!(
        partition_into_waves(&cycle),
        Err(VerifierError::DependencyCycle("cycle".to_owned()))
    );

    let residual = ScheduleSpec::new("residual_probe")
        .with_system(
            SystemAccessSpec::new("spawner").with_deferred(DeferredEventKind::Create, "tokens"),
        )
        .with_sync_barrier(SyncBarrierSpec::marker_only("no_flush"))
        .with_system(SystemAccessSpec::new("consumer").with_reads(["tokens"]));
    let report = verify_schedule(&residual).expect("verify residual");
    assert!(!report.is_sound);
    assert_eq!(
        report.residual_conflicts[0].kind,
        ConflictKind::ResidualDirtyRead
    );
    assert!(report.wave_plan_verified_sound);

    let ww = ScheduleSpec::new("ww_probe")
        .with_system(SystemAccessSpec::new("w1").with_writes(["pos"]))
        .with_system(SystemAccessSpec::new("w2").with_writes(["pos"]))
        .with_parallel_group(["w1", "w2"]);
    let ww_report = verify_schedule(&ww).expect("verify ww");
    assert!(!ww_report.is_sound);
    assert!(
        ww_report
            .concurrent_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ConcurrentWriteWrite)
    );
    assert!(ww_report.wave_plan_verified_sound);
}

#[test]
fn ecs_verifier_showcase_report_is_deterministic_and_sound() {
    let a = run_ecs_verifier_showcase();
    let b = run_ecs_verifier_showcase();
    assert_eq!(a.report_digest, b.report_digest);
    assert!(a.all_production_audits_sound);
    assert!(a.residual_detector_verified);
    assert_eq!(a.render_graph_audit.bevy_probe.remaining_dirty_markers, 0);
    assert_eq!(
        a.live_client_loop_audit.bevy_probe.remaining_dirty_markers,
        0
    );
}
