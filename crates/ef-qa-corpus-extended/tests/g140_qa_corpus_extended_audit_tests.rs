#![forbid(unsafe_code)]

use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, SoakAxisKind, SoakAxisResult, compute_release_readiness_scorecard,
};

fn canonical_passing_report() -> ExtendedQaSoakReport {
    let results: Vec<SoakAxisResult> = SoakAxisKind::ALL
        .into_iter()
        .map(|axis| SoakAxisResult {
            axis,
            passed: true,
            checks_run: 4,
            violations: 0,
            detail: "ok".to_owned(),
            digest: 1,
        })
        .collect();
    let total_axes = results.len();
    ExtendedQaSoakReport {
        total_axes,
        passed_axes: total_axes,
        total_violations: 0,
        all_passed: true,
        results,
        soak_digest: 42,
    }
}

#[test]
fn scorecard_rejects_zero_check_axis_as_false_pass() {
    let mut report = canonical_passing_report();
    report.results[0].checks_run = 0;

    let card = compute_release_readiness_scorecard(&report);
    assert!(!card.ready_for_playtest);
    assert_eq!(card.soak_axes_passed, SoakAxisKind::ALL.len() - 1);
    assert!(
        card.blocking_issues
            .iter()
            .any(|msg| msg.contains("executed zero checks"))
    );
}

#[test]
fn scorecard_rejects_duplicate_axis_and_accepts_canonical_pass() {
    let clean = canonical_passing_report();
    let clean_card = compute_release_readiness_scorecard(&clean);
    assert!(clean_card.ready_for_playtest);
    assert!(clean_card.blocking_issues.is_empty());

    let mut dup = clean;
    let first = dup.results[0].clone();
    dup.results[1] = first;
    let dup_card = compute_release_readiness_scorecard(&dup);
    assert!(!dup_card.ready_for_playtest);
    assert!(
        dup_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("duplicate soak axis"))
    );
    assert!(
        dup_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("missing soak axis"))
    );
}
