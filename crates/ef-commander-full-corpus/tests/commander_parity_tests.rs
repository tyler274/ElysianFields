//! Integration tests for `[G86.4]` expanded 4-player Commander corpus QA & differential parity.

use ef_commander_full_corpus::{
    CommanderParityReport, FullCorpusError, MAX_VERIFIED_SUBGAME_DEPTH, MIN_COMMANDER_ARCHETYPES,
    run_28_archetype_differential_suite, run_commander_parity_report,
    run_commander_parity_report_json, run_cr613_layer_cycle_parity, run_cr727_depth_1_to_4_parity,
    run_cr903_commander_tax_parity,
};

#[test]
fn cr727_subgames_depth_1_to_4_unwind_lifo_and_isolate_tax() -> Result<(), FullCorpusError> {
    let report = run_cr727_depth_1_to_4_parity()?;
    assert!(report.all_passed);
    assert!(report.core_subgame_audit_passed);
    assert_eq!(report.core_subgame_audit_cases, 10);
    assert_eq!(report.depths_tested, MAX_VERIFIED_SUBGAME_DEPTH);
    assert_eq!(report.depths_passed, 4);
    assert_eq!(report.cases[0].unwind_order, vec![1]);
    assert_eq!(report.cases[1].unwind_order, vec![2, 1]);
    assert_eq!(report.cases[2].unwind_order, vec![3, 2, 1]);
    assert_eq!(report.cases[3].unwind_order, vec![4, 3, 2, 1]);
    assert_eq!(report.cases[3].actual_loser_life, 2);
    assert!(report.cases.iter().all(|c| c.outer_commander_tax_preserved));
    Ok(())
}

#[test]
fn cr613_layer_dependency_cycles_pass_all_fixtures() {
    let report = run_cr613_layer_cycle_parity();
    assert!(report.all_passed);
    assert_eq!(report.total_cases, 5);
    assert_eq!(report.passed_cases, 5);
    assert!(
        report
            .cases
            .iter()
            .filter(|c| c.case_id.starts_with("humility_opalescence"))
            .all(|c| c.cycles_detected == 1 && c.parity_passed)
    );
    assert!(
        report
            .cases
            .iter()
            .filter(|c| c.case_id.starts_with("blood_moon_urborg"))
            .all(|c| c.cycles_detected == 0 && c.parity_passed)
    );
}

#[test]
fn cr903_commander_tax_and_redirect_pass() {
    let report = run_cr903_commander_tax_parity();
    assert!(report.all_passed);
    assert!(report.rip_vs_commander_redirect_passed);
    assert!(report.shield_and_commander_death_passed);
    assert!(report.oracle_tax_report.all_passed);
}

#[test]
fn twenty_eight_commander_archetypes_achieve_zero_divergence_parity() {
    let report = run_28_archetype_differential_suite();
    assert!(report.all_passed);
    assert!(report.total_archetypes >= MIN_COMMANDER_ARCHETYPES);
    assert_eq!(report.total_archetypes, 28);
    assert_eq!(report.passed_archetypes, 28);
    assert_eq!(report.total_divergences, 0);
}

#[test]
fn full_commander_parity_json_report_is_deterministic_and_roundtrips() -> Result<(), FullCorpusError>
{
    let r1 = run_commander_parity_report()?;
    assert!(r1.all_passed);
    assert!(r1.smart_autopass.all_passed);
    assert_eq!(r1.smart_autopass.total_missed_responses, 0);
    assert!(r1.xmage_4p_cross_format_parity_passed);
    assert!(r1.xmage_4p_divergence_detection_verified);

    let j1 = run_commander_parity_report_json()?;
    let j2 = run_commander_parity_report_json()?;
    assert_eq!(
        j1, j2,
        "machine-readable JSON parity report must be byte-identical"
    );

    let decoded: CommanderParityReport = serde_json::from_str(&j1)?;
    assert_eq!(decoded, r1);
    assert_eq!(decoded.report_digest_hex.len(), 16);
    Ok(())
}
