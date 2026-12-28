#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-ecs-verifier`.
//!
//! Covers:
//! - Duplicate-name parallel groups (`["sys", "sys"]`) do not emit false
//!   `ImmediateStructuralInParallel` conflicts.
//! - Report digests separate string field boundaries (length-prefixed hashing).
//! - Diagnostic messages remain pure ASCII.
//! - Self-dependency cycles fail closed with `VerifierError::DependencyCycle`.

use ef_ecs_verifier::{
    DeferredEventKind, ScheduleSpec, SystemAccessSpec, VerifierError, partition_into_waves,
    verify_schedule,
};

#[test]
fn duplicate_only_parallel_group_does_not_flag_immediate_structural_conflict() {
    let spec = ScheduleSpec::new("dup_group")
        .with_system(SystemAccessSpec::new("solo").with_immediate_structural_mutation())
        .with_parallel_group(["solo", "solo"]);

    let report = verify_schedule(&spec).expect("valid schedule");
    assert!(report.is_sound);
    assert!(report.concurrent_conflicts.is_empty());
}

#[test]
fn report_digest_distinguishes_shifted_string_boundaries() {
    let spec_a = ScheduleSpec::new("boundary")
        .with_system(SystemAccessSpec::new("a").with_deferred(DeferredEventKind::Create, "xy"))
        .with_system(SystemAccessSpec::new("bc").with_reads(["xy"]));
    let spec_b = ScheduleSpec::new("boundary")
        .with_system(SystemAccessSpec::new("ab").with_deferred(DeferredEventKind::Create, "xy"))
        .with_system(SystemAccessSpec::new("c").with_reads(["xy"]));

    let rep_a = verify_schedule(&spec_a).expect("verify a");
    let rep_b = verify_schedule(&spec_b).expect("verify b");
    assert_ne!(rep_a.digest, rep_b.digest);
    assert!(rep_a.residual_conflicts[0].message.is_ascii());
}

#[test]
fn self_dependency_cycle_returns_error() {
    let spec = ScheduleSpec::new("self_cycle").with_system(SystemAccessSpec::new("s").after(["s"]));
    assert_eq!(
        partition_into_waves(&spec),
        Err(VerifierError::DependencyCycle("self_cycle".to_owned()))
    );
}
