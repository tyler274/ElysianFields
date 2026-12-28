#![forbid(unsafe_code)]

use ef_mtg_full_rules_audit::{
    BPS_SCALE, FixtureSuiteReport, RuleAuditBoundsError, RulesAuditError, run_all_fixtures,
    validate_fixture_suite_coverage,
};

#[test]
fn validate_fixture_suite_coverage_rejects_inconsistent_or_forged_reports()
-> Result<(), RulesAuditError> {
    let base = run_all_fixtures()?;
    assert_eq!(
        validate_fixture_suite_coverage(&base),
        Ok((BPS_SCALE, BPS_SCALE))
    );

    // Truncated fixture list must fail even if summary counts claim full pass.
    let mut missing_entry = base.clone();
    let _ = missing_entry.fixtures.pop();
    assert!(matches!(
        validate_fixture_suite_coverage(&missing_entry),
        Err(RuleAuditBoundsError::ConservationMismatch { .. })
    ));

    // A failing fixture hidden behind forged summary counts must fail closed.
    let mut hidden_failure = base.clone();
    hidden_failure.fixtures[0].passed = false;
    assert!(matches!(
        validate_fixture_suite_coverage(&hidden_failure),
        Err(RuleAuditBoundsError::ConservationMismatch { .. })
    ));

    // Summary flag all_passed = false must not pass validation.
    let mut bad_flag = base.clone();
    bad_flag.all_passed = false;
    assert!(matches!(
        validate_fixture_suite_coverage(&bad_flag),
        Err(RuleAuditBoundsError::ConservationMismatch { .. })
    ));

    // Forged passed_fixtures > total_fixtures must fail closed.
    let mut over_passed = base;
    over_passed.passed_fixtures = over_passed.total_fixtures + 5;
    assert!(matches!(
        validate_fixture_suite_coverage(&over_passed),
        Err(RuleAuditBoundsError::ConservationMismatch { .. })
    ));

    // Empty report must fail closed with ZeroTotalRules.
    let empty = FixtureSuiteReport {
        fixtures: Vec::new(),
        total_fixtures: 0,
        passed_fixtures: 0,
        all_passed: false,
        by_category: Default::default(),
        suite_checksum: 0,
    };
    assert_eq!(
        validate_fixture_suite_coverage(&empty),
        Err(RuleAuditBoundsError::ZeroTotalRules)
    );

    Ok(())
}
