//! Integration tests for `ef_mtg_full_rules_audit::audit_rule_coverage_and_pass_bounds`.

use ef_mtg_full_rules_audit::{
    BPS_SCALE, DEFAULT_PASS_RATE_FLOOR_BPS, MIN_REQUIRED_AUDIT_FIXTURES, MIN_REQUIRED_FIXTURES,
    RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT, RuleAuditBoundsError, RuleAuditCounts, RuleAuditOutcome,
    clamp_bps, ratio_bps_u128_pure, record_rule_audit_outcome, run_all_fixtures,
    validate_coverage_and_pass_floors, validate_fixture_suite_coverage, validate_rule_audit_counts,
};

#[test]
fn conservation_and_zero_total_fail_closed() {
    assert_eq!(RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_REQUIRED_AUDIT_FIXTURES, MIN_REQUIRED_FIXTURES);
    assert_eq!(clamp_bps(u32::MAX), BPS_SCALE);

    assert_eq!(
        validate_rule_audit_counts(0, 0, 0, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        ratio_bps_u128_pure(1, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        validate_rule_audit_counts(u64::MAX, 1, 0, u64::MAX),
        Err(RuleAuditBoundsError::CounterOverflow)
    );
    assert_eq!(
        validate_rule_audit_counts(5, 3, 1, 10),
        Err(RuleAuditBoundsError::ConservationMismatch {
            passed: 5,
            failed: 3,
            skipped: 1,
            total: 10,
        })
    );

    let counts = RuleAuditCounts::new(90, 5, 5, 100).expect("conserved counts");
    assert!(counts.is_conserved());
    assert_eq!(counts.coverage_bps(), Ok(9_500));
    assert_eq!(counts.pass_rate_bps(), Ok(9_000));
    assert_eq!(counts.skip_rate_bps(), Ok(500));

    let next = record_rule_audit_outcome(counts, RuleAuditOutcome::Passed).expect("record outcome");
    assert_eq!(next.passed, 91);
    assert_eq!(next.total, 101);
    assert!(next.is_conserved());
}

#[test]
fn floors_and_live_fixture_suite_coverage_pass() {
    assert_eq!(
        validate_coverage_and_pass_floors(90, 5, 5, 100, 9_600, 8_000),
        Err(RuleAuditBoundsError::CoverageBelowFloor {
            coverage_bps: 9_500,
            floor_bps: 9_600,
        })
    );
    assert_eq!(
        validate_coverage_and_pass_floors(90, 10, 0, 100, 10_000, DEFAULT_PASS_RATE_FLOOR_BPS),
        Err(RuleAuditBoundsError::PassRateBelowFloor {
            pass_bps: 9_000,
            floor_bps: 10_000,
        })
    );

    let report = run_all_fixtures().expect("fixture suite should succeed");
    assert_eq!(
        validate_fixture_suite_coverage(&report),
        Ok((BPS_SCALE, BPS_SCALE))
    );
}
