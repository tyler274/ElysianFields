//! Integration QA tests verifying full MTG rules audit fixture coverage,
//! 10,000 bps pass rate, zero failures/skips, and exact pass/fail/skip conservation.

use std::collections::BTreeSet;

use ef_mtg_full_rules_audit::{
    BPS_SCALE, DEFAULT_PASS_RATE_FLOOR_BPS, MIN_REQUIRED_FIXTURES, RuleAuditCounts,
    RuleAuditOutcome, RulesAuditError, record_rule_audit_outcome, run_all_fixtures,
    run_full_rules_audit_showcase, validate_coverage_and_pass_floors,
    validate_fixture_suite_coverage, validate_rule_audit_counts,
};

#[test]
fn full_fixture_suite_achieves_10000_bps_coverage_and_pass_rate() -> Result<(), RulesAuditError> {
    let suite = run_all_fixtures()?;
    assert!(suite.all_passed);
    assert!(suite.total_fixtures >= MIN_REQUIRED_FIXTURES);
    assert_eq!(suite.total_fixtures, 112);

    let passed = suite.fixtures.iter().filter(|f| f.passed).count() as u64;
    let failed = suite.fixtures.iter().filter(|f| !f.passed).count() as u64;
    let skipped = 0_u64;
    let total = suite.total_fixtures as u64;

    assert_eq!(failed, 0);
    assert_eq!(skipped, 0);
    assert_eq!(passed, suite.passed_fixtures as u64);
    assert_eq!(passed + failed + skipped, total);

    let counts = validate_rule_audit_counts(passed, failed, skipped, total)
        .expect("fixture counts must be conserved and non-empty");
    assert!(counts.is_conserved());
    assert_eq!(counts.coverage_bps(), Ok(BPS_SCALE));
    assert_eq!(counts.pass_rate_bps(), Ok(BPS_SCALE));
    assert_eq!(counts.skip_rate_bps(), Ok(0));

    assert_eq!(
        validate_coverage_and_pass_floors(
            passed,
            failed,
            skipped,
            total,
            BPS_SCALE,
            DEFAULT_PASS_RATE_FLOOR_BPS,
        ),
        Ok((BPS_SCALE, BPS_SCALE))
    );
    assert_eq!(
        validate_fixture_suite_coverage(&suite),
        Ok((BPS_SCALE, BPS_SCALE))
    );

    let unique_ids: BTreeSet<&str> = suite.fixtures.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(unique_ids.len(), suite.total_fixtures);
    assert_eq!(suite.by_category.len(), 7);
    assert_eq!(
        suite.by_category.values().copied().sum::<usize>(),
        suite.total_fixtures
    );
    Ok(())
}

#[test]
fn full_rules_audit_showcase_passes_layers_subgames_and_determinism() -> Result<(), RulesAuditError>
{
    let a = run_full_rules_audit_showcase()?;
    let b = run_full_rules_audit_showcase()?;
    assert_eq!(a, b);
    assert_eq!(a.audit_checksum, b.audit_checksum);
    assert_ne!(a.audit_checksum, 0);
    assert!(a.all_passed);

    let lr = &a.layers_and_replacements;
    assert!(lr.all_passed);
    let lr_counts = RuleAuditCounts::new(
        lr.passed_count as u64,
        (lr.total_count - lr.passed_count) as u64,
        0,
        lr.total_count as u64,
    )
    .expect("layers and replacements counts conserved");
    assert_eq!(lr_counts.coverage_bps(), Ok(BPS_SCALE));
    assert_eq!(lr_counts.pass_rate_bps(), Ok(BPS_SCALE));
    assert_eq!(lr_counts.failed, 0);
    assert_eq!(lr_counts.skipped, 0);

    let sg = &a.subgames;
    assert!(sg.all_passed);
    let sg_counts = RuleAuditCounts::new(
        sg.passed_count as u64,
        (sg.total_count - sg.passed_count) as u64,
        0,
        sg.total_count as u64,
    )
    .expect("subgames counts conserved");
    assert_eq!(sg_counts.coverage_bps(), Ok(BPS_SCALE));
    assert_eq!(sg_counts.pass_rate_bps(), Ok(BPS_SCALE));
    assert_eq!(sg_counts.failed, 0);
    assert_eq!(sg_counts.skipped, 0);

    assert_eq!(a.total_fixtures, a.fixtures.total_fixtures);
    assert_eq!(a.passed_fixtures, a.fixtures.passed_fixtures);
    assert_eq!(a.passed_fixtures, a.total_fixtures);
    Ok(())
}

#[test]
fn audit_outcome_recording_conserves_total_across_live_suite() -> Result<(), RulesAuditError> {
    let suite = run_all_fixtures()?;
    let mut iter = suite.fixtures.iter();
    let first = iter
        .next()
        .expect("suite must contain at least one fixture");
    let mut counts = if first.passed {
        RuleAuditCounts::new(1, 0, 0, 1)
    } else {
        RuleAuditCounts::new(0, 1, 0, 1)
    }
    .expect("initial count conserved");

    for fixture in iter {
        let outcome = if fixture.passed {
            RuleAuditOutcome::Passed
        } else {
            RuleAuditOutcome::Failed
        };
        counts = record_rule_audit_outcome(counts, outcome).expect("record outcome must conserve");
        assert!(counts.is_conserved());
    }

    assert_eq!(counts.total, suite.total_fixtures as u64);
    assert_eq!(counts.passed, suite.total_fixtures as u64);
    assert_eq!(counts.failed, 0);
    assert_eq!(counts.skipped, 0);
    assert_eq!(counts.coverage_bps(), Ok(BPS_SCALE));
    assert_eq!(counts.pass_rate_bps(), Ok(BPS_SCALE));
    assert_eq!(counts.skip_rate_bps(), Ok(0));
    Ok(())
}
