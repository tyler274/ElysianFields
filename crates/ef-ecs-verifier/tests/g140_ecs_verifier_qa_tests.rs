#![forbid(unsafe_code)]

//! Integration QA covering static ECS schedule ordering invariants, wave
//! partitioning and sync-barrier remediation, archetype/generation and
//! invariant-check accounting conservation, and deterministic verifier digests.

use std::collections::BTreeMap;

use ef_ecs_verifier::{
    ArchetypeSlotState, ConflictKind, DeferredEventKind, EcsVerifierBoundsError,
    EcsVerifierShowcaseReport, INITIAL_ENTITY_GENERATION, InvariantCheckAccounting,
    InvariantOutcome, MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES, ScheduleSpec,
    SyncBarrierSpec, SystemAccessSpec, VerifierError, build_ef_render_graph_schedule,
    build_live_client_loop_schedule, clamp_archetype_capacity, materialize_wave_plan,
    next_entity_generation_checked, partition_into_waves, run_ecs_verifier_showcase,
    run_ecs_verifier_showcase_json, validate_archetype_entity_count, validate_invariant_accounting,
    verify_schedule,
};

#[test]
fn schedule_ordering_barriers_and_wave_remediation_hold() {
    // Production schedules verify sound with zero residual dirty markers.
    let render_audit =
        verify_schedule(&build_ef_render_graph_schedule()).expect("verify render graph schedule");
    assert!(render_audit.is_sound);
    assert!(render_audit.wave_plan_verified_sound);
    assert_eq!(render_audit.system_count, 6);
    assert_eq!(render_audit.bevy_probe.remaining_dirty_markers, 0);

    let loop_audit =
        verify_schedule(&build_live_client_loop_schedule()).expect("verify live client loop");
    assert!(loop_audit.is_sound);
    assert!(loop_audit.wave_plan_verified_sound);
    assert_eq!(loop_audit.system_count, 10);
    assert_eq!(loop_audit.bevy_probe.remaining_dirty_markers, 0);

    // Unsynced deferred create followed by read triggers ResidualDirtyRead and is
    // remediated automatically by wave partitioning + materialized SyncBarrier.
    let hazard = ScheduleSpec::new("hazard_deferred_read")
        .with_system(
            SystemAccessSpec::new("producer")
                .with_deferred(DeferredEventKind::Create, "actor_pool"),
        )
        .with_system(
            SystemAccessSpec::new("consumer")
                .with_reads(["actor_pool"])
                .with_writes(["hud_state"]),
        );
    let hazard_report = verify_schedule(&hazard).expect("verify hazard");
    assert!(!hazard_report.is_sound);
    assert_eq!(hazard_report.residual_conflicts.len(), 1);
    assert_eq!(
        hazard_report.residual_conflicts[0].kind,
        ConflictKind::ResidualDirtyRead
    );
    assert!(hazard_report.wave_plan_verified_sound);
    assert!(hazard_report.wave_plan.sync_barriers_inserted >= 1);

    let systems: BTreeMap<String, &SystemAccessSpec> = hazard
        .systems()
        .map(|s| (s.system_name.clone(), s))
        .collect();
    let remediated = materialize_wave_plan(&hazard_report.wave_plan, &systems);
    let remediated_report = verify_schedule(&remediated).expect("verify remediated plan");
    assert!(remediated_report.is_sound);

    // Structural failures fail closed.
    let cycle = ScheduleSpec::new("cycle_probe")
        .with_system(SystemAccessSpec::new("a").after(["b"]))
        .with_system(SystemAccessSpec::new("b").after(["a"]));
    assert_eq!(
        partition_into_waves(&cycle),
        Err(VerifierError::DependencyCycle("cycle_probe".to_owned()))
    );
    let dup_barrier = ScheduleSpec::new("dup_barrier_probe")
        .with_sync_barrier(SyncBarrierSpec::full("flush"))
        .with_sync_barrier(SyncBarrierSpec::full("flush"));
    assert_eq!(
        verify_schedule(&dup_barrier),
        Err(VerifierError::DuplicateBarrier("flush".to_owned()))
    );
}

#[test]
fn archetype_capacity_generation_and_invariant_accounting_conserve() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert_eq!(
        validate_archetype_entity_count(5, 4),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 5,
            max_entities: 4,
        })
    );

    let slot = ArchetypeSlotState::new(2);
    assert_eq!(slot.generation, INITIAL_ENTITY_GENERATION);
    let s1 = slot.spawn_entity().expect("spawn 1");
    let s2 = s1.spawn_entity().expect("spawn 2");
    assert_eq!(s2.entity_count, 2);
    assert_eq!(
        s2.spawn_entity(),
        Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count: 3,
            max_entities: 2,
        })
    );
    let bumped = s2.bump_generation().expect("bump generation");
    assert_eq!(bumped.generation, INITIAL_ENTITY_GENERATION + 1);
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );

    // Exact invariant-check accounting conservation.
    assert_eq!(
        validate_invariant_accounting(0, 0, 0, 0),
        Err(EcsVerifierBoundsError::InvariantZeroTotal)
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, 10),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );
    assert_eq!(
        validate_invariant_accounting(2, 1, 0, 5),
        Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed: 2,
            failed: 1,
            skipped: 0,
            total: 5,
        })
    );
    let ledger = InvariantCheckAccounting::new(3, 1, 1, 5).expect("valid ledger");
    let ledger = ledger
        .record_checked(InvariantOutcome::Passed)
        .expect("record pass");
    let ledger = ledger
        .record_checked(InvariantOutcome::Skipped)
        .expect("record skip");
    assert!(ledger.is_conserved());
    assert_eq!(
        (ledger.passed, ledger.failed, ledger.skipped, ledger.total),
        (4, 1, 2, 7)
    );
}

#[test]
fn verifier_showcase_digest_and_json_roundtrip_are_deterministic() {
    let r1 = run_ecs_verifier_showcase();
    let r2 = run_ecs_verifier_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.report_digest, r2.report_digest);
    assert_ne!(r1.report_digest, 0);
    assert!(r1.all_production_audits_sound);
    assert!(r1.residual_detector_verified);

    let json = run_ecs_verifier_showcase_json().expect("serialize showcase json");
    let parsed: EcsVerifierShowcaseReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(parsed, r1);
}
