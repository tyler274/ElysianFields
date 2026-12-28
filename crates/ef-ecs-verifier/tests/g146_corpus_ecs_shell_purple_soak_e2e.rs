//! G146.61 E2E tests for `ef-ecs-verifier`.
//!
//! Covers archetype capacity clamping, generation exhaustion, invariant
//! accounting conservation/overflow checks, and deterministic schedule audit.

#![forbid(unsafe_code)]

use ef_ecs_verifier::{
    EcsVerifierBoundsError, InvariantCheckAccounting, InvariantOutcome, MAX_ARCHETYPE_ENTITIES,
    MIN_ARCHETYPE_ENTITIES, clamp_archetype_capacity, next_entity_generation_checked,
    run_ecs_verifier_showcase, validate_invariant_accounting,
};

#[test]
fn ecs_verifier_bounds_accounting_and_showcase_hold() {
    assert_eq!(clamp_archetype_capacity(0), MIN_ARCHETYPE_ENTITIES);
    assert_eq!(clamp_archetype_capacity(u64::MAX), MAX_ARCHETYPE_ENTITIES);
    assert_eq!(
        next_entity_generation_checked(u32::MAX),
        Err(EcsVerifierBoundsError::GenerationExhausted { current: u32::MAX })
    );
    assert_eq!(
        validate_invariant_accounting(u64::MAX, 1, 0, u64::MAX),
        Err(EcsVerifierBoundsError::InvariantCounterOverflow)
    );

    let ledger = InvariantCheckAccounting::new(1, 0, 0, 1).expect("init ledger");
    let next = ledger
        .record_checked(InvariantOutcome::Passed)
        .expect("record pass");
    assert!(next.is_conserved());
    assert_eq!(next.total, 2);

    let r1 = run_ecs_verifier_showcase();
    let r2 = run_ecs_verifier_showcase();
    assert_eq!(r1.report_digest, r2.report_digest);
    assert!(r1.all_production_audits_sound);
    assert!(r1.residual_detector_verified);
}
