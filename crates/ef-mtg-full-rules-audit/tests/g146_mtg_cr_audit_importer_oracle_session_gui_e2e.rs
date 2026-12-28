//! G146.66 E2E tests for `ef-mtg-full-rules-audit`.
//!
//! Covers overflow-free audit accounting and BPS ratios, mandatory loop guard
//! cycle detection, and deterministic full-rules showcase verification.

#![forbid(unsafe_code)]

use ef_mtg_full_rules_audit::{
    BPS_SCALE, LoopGuardOutcome, RuleAuditBoundsError, RuleAuditCounts, RuleAuditOutcome,
    evaluate_mandatory_loop_guard, ratio_bps_u128_pure, record_rule_audit_outcome,
    run_full_rules_audit_showcase, validate_rule_audit_counts,
};

#[test]
fn full_rules_audit_accounting_loops_and_showcase_hold() {
    assert_eq!(
        validate_rule_audit_counts(0, 0, 0, 0),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );
    assert_eq!(
        validate_rule_audit_counts(u64::MAX, 1, 0, u64::MAX),
        Err(RuleAuditBoundsError::CounterOverflow)
    );
    assert_eq!(ratio_bps_u128_pure(u64::MAX, u64::MAX), Ok(BPS_SCALE));

    let counts = RuleAuditCounts::new(2, 1, 0, 3).expect("conserved");
    let next = record_rule_audit_outcome(counts, RuleAuditOutcome::Passed).expect("record ok");
    assert!(next.is_conserved());
    assert_eq!(next.total, 4);

    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 1], false, 8),
        LoopGuardOutcome::DrawByLoop {
            cycle_start: 0,
            repeat_at: 2,
        }
    );

    let a = run_full_rules_audit_showcase().expect("showcase a");
    let b = run_full_rules_audit_showcase().expect("showcase b");
    assert_eq!(a.audit_checksum, b.audit_checksum);
    assert!(a.all_passed);
}
