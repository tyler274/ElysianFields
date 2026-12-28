#![forbid(unsafe_code)]
//! G143.62 QA suite for `ef-mtg-full-rules-audit`: rule-audit accounting conservation,
//! basis-point coverage/pass floors, mandatory loop guard boundaries, and deterministic
//! full rules audit showcase verification.

use ef_mtg_full_rules_audit::{
    BPS_SCALE, LoopGuardOutcome, MIN_REQUIRED_FIXTURES, RuleAuditBoundsError, RuleAuditCounts,
    RuleAuditOutcome, clamp_bps, evaluate_mandatory_loop_guard, ratio_bps_u128_pure,
    record_rule_audit_outcome, run_all_fixtures, run_full_rules_audit_showcase,
    validate_coverage_and_pass_floors, validate_fixture_suite_coverage, validate_rule_audit_counts,
};

#[test]
fn rule_audit_counts_and_bps_floors_enforce_exact_conservation() {
    assert_eq!(clamp_bps(25_000), BPS_SCALE);
    assert_eq!(
        validate_rule_audit_counts(0, 0, 0, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        validate_rule_audit_counts(u64::MAX, 1, 0, u64::MAX),
        Err(RuleAuditBoundsError::CounterOverflow)
    );
    assert_eq!(
        validate_rule_audit_counts(5, 2, 1, 9),
        Err(RuleAuditBoundsError::ConservationMismatch {
            passed: 5,
            failed: 2,
            skipped: 1,
            total: 9,
        })
    );
    assert_eq!(
        ratio_bps_u128_pure(10, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        ratio_bps_u128_pure(11, 10),
        Err(RuleAuditBoundsError::ConservationMismatch {
            passed: 11,
            failed: 0,
            skipped: 0,
            total: 10,
        })
    );

    let mut counts = RuleAuditCounts::new(8, 1, 1, 10).expect("valid counts");
    assert_eq!(counts.coverage_bps(), Ok(9_000));
    assert_eq!(counts.pass_rate_bps(), Ok(8_000));
    assert_eq!(counts.skip_rate_bps(), Ok(1_000));

    counts = record_rule_audit_outcome(counts, RuleAuditOutcome::Passed).expect("record pass");
    assert_eq!(counts.total, 11);
    assert_eq!(counts.passed, 9);
    assert!(counts.is_conserved());

    assert_eq!(
        validate_coverage_and_pass_floors(8, 1, 1, 10, 9_500, 8_000),
        Err(RuleAuditBoundsError::CoverageBelowFloor {
            coverage_bps: 9_000,
            floor_bps: 9_500,
        })
    );
    assert_eq!(
        validate_coverage_and_pass_floors(8, 2, 0, 10, 10_000, 9_000),
        Err(RuleAuditBoundsError::PassRateBelowFloor {
            pass_bps: 8_000,
            floor_bps: 9_000,
        })
    );
}

#[test]
fn loop_guard_and_full_rules_audit_showcase_verify_all_112_fixtures() {
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3, 2], false, 16),
        LoopGuardOutcome::DrawByLoop {
            cycle_start: 1,
            repeat_at: 3,
        }
    );
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 1], true, 16),
        LoopGuardOutcome::OptionalExitAvailable {
            cycle_start: 0,
            repeat_at: 2,
        }
    );
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3, 4], false, 3),
        LoopGuardOutcome::StepCapExceeded { max_steps: 3 }
    );

    let suite = run_all_fixtures().expect("run fixtures");
    assert!(suite.total_fixtures >= MIN_REQUIRED_FIXTURES);
    let (cov_bps, pass_bps) = validate_fixture_suite_coverage(&suite).expect("valid coverage");
    assert_eq!(cov_bps, BPS_SCALE);
    assert_eq!(pass_bps, BPS_SCALE);

    // Tampering with passed_fixtures fails closed.
    let mut tampered = suite;
    tampered.passed_fixtures = tampered.passed_fixtures.saturating_sub(1);
    assert!(matches!(
        validate_fixture_suite_coverage(&tampered),
        Err(RuleAuditBoundsError::ConservationMismatch { .. })
    ));

    let r1 = run_full_rules_audit_showcase().expect("showcase 1");
    let r2 = run_full_rules_audit_showcase().expect("showcase 2");
    assert_eq!(r1.audit_checksum, r2.audit_checksum);
    assert!(r1.all_passed);
    assert_eq!(r1.passed_fixtures, r1.total_fixtures);
}
