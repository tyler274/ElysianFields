#![forbid(unsafe_code)]

use ef_mtg_full_rules_audit::{
    BPS_SCALE, LoopGuardOutcome, RuleAuditBoundsError, RuleAuditCounts, RuleAuditOutcome,
    clamp_bps, evaluate_mandatory_loop_guard, ratio_bps_u128_pure, record_rule_audit_outcome,
    run_full_rules_audit_showcase, validate_rule_audit_counts,
};

#[test]
fn rule_audit_accounting_and_bps_ratios_fail_closed_without_overflow() {
    assert_eq!(clamp_bps(u32::MAX), BPS_SCALE);
    assert_eq!(
        validate_rule_audit_counts(0, 0, 0, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        validate_rule_audit_counts(u64::MAX, 1, 0, u64::MAX),
        Err(RuleAuditBoundsError::CounterOverflow)
    );
    assert_eq!(
        ratio_bps_u128_pure(1, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert!(ratio_bps_u128_pure(11, 10).is_err());
    assert_eq!(ratio_bps_u128_pure(u64::MAX, u64::MAX), Ok(BPS_SCALE));

    let counts = RuleAuditCounts::new(3, 1, 0, 4).expect("conserved");
    assert_eq!(counts.coverage_bps(), Ok(BPS_SCALE));
    assert_eq!(counts.pass_rate_bps(), Ok(7_500));
    assert_eq!(counts.skip_rate_bps(), Ok(0));

    let updated = record_rule_audit_outcome(counts, RuleAuditOutcome::Skipped).expect("record ok");
    assert_eq!(updated.total, 5);
    assert_eq!(updated.skipped, 1);
    assert!(updated.is_conserved());
}

#[test]
fn mandatory_loop_guard_and_full_rules_showcase_are_deterministic() {
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3, 2], false, 10),
        LoopGuardOutcome::DrawByLoop {
            cycle_start: 1,
            repeat_at: 3,
        }
    );
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3, 2], true, 10),
        LoopGuardOutcome::OptionalExitAvailable {
            cycle_start: 1,
            repeat_at: 3,
        }
    );
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3], false, 2),
        LoopGuardOutcome::StepCapExceeded { max_steps: 2 }
    );

    let a = run_full_rules_audit_showcase().expect("showcase a");
    let b = run_full_rules_audit_showcase().expect("showcase b");
    assert_eq!(a.audit_checksum, b.audit_checksum);
    assert!(a.all_passed);
    assert_eq!(a.passed_fixtures, a.total_fixtures);
}
