#![forbid(unsafe_code)]

use ef_mtg_rules::FormatRules;
use ef_xmage_log_oracle::{
    LogBoundsError, OracleTrace, TraceEvent, TraceSourceKind, compare_snapshots,
    run_commander_oracle_parity_result, run_xmage_log_oracle_showcase_result,
    validate_turn_sequence,
};

#[test]
fn snapshot_diff_detects_life_mismatch_and_validates_turn_monotonicity() {
    let mut trace_ref = OracleTrace::new(
        "ref",
        "Reference",
        TraceSourceKind::NativeEngine,
        FormatRules::Commander,
        vec!["p0".to_owned(), "p1".to_owned()],
    );
    trace_ref.events.push(TraceEvent::LifeChange {
        player: "p0".to_owned(),
        delta: -3,
        new_life: None,
        source: None,
    });

    let mut trace_cand = trace_ref.clone();
    trace_cand.events.push(TraceEvent::LifeChange {
        player: "p0".to_owned(),
        delta: -1,
        new_life: None,
        source: None,
    });

    let snap_ref = trace_ref.simulate_snapshot();
    let snap_cand = trace_cand.simulate_snapshot();

    let clean = compare_snapshots("ref", &snap_ref, "ref2", &snap_ref);
    assert!(clean.parity_passed);
    assert!(clean.divergences.is_empty());

    let diff = compare_snapshots("ref", &snap_ref, "cand", &snap_cand);
    assert!(!diff.parity_passed);
    assert!(!diff.divergences.is_empty());

    assert_eq!(validate_turn_sequence(&[1, 1, 2, 3], 10), Ok(4));
    assert!(matches!(
        validate_turn_sequence(&[1, 3, 2], 10),
        Err(LogBoundsError::TurnOrderRegression { .. })
    ));
    assert!(matches!(
        validate_turn_sequence(&[1, 2, 3], 2),
        Err(LogBoundsError::TurnCapExceeded { .. })
    ));
}

#[test]
fn oracle_showcase_and_commander_parity_reports_are_deterministic() {
    let s1 = run_xmage_log_oracle_showcase_result().expect("showcase 1");
    let s2 = run_xmage_log_oracle_showcase_result().expect("showcase 2");
    assert_eq!(s1, s2);
    assert!(serde_json::to_string(&s1).expect("json").is_ascii());

    let p1 = run_commander_oracle_parity_result().expect("parity 1");
    let p2 = run_commander_oracle_parity_result().expect("parity 2");
    assert_eq!(p1, p2);
    assert!(serde_json::to_string(&p1).expect("json").is_ascii());
}
