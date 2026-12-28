#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-set-ingest-cli`.

use ef_set_ingest_cli::{
    IngestBatchConfig, IngestError, MAX_SET_COLLECTOR_TOTAL, MultiSetIngestPlan,
    SetIngestCheckpoint, run_multi_set_ingest_plan,
};

#[test]
fn oversized_cards_total_fails_closed_without_oom() {
    let max_cards = usize::try_from(MAX_SET_COLLECTOR_TOTAL).unwrap_or(usize::MAX);
    for bad_total in [max_cards.saturating_add(1), usize::MAX] {
        let mut plan = MultiSetIngestPlan::new(
            "oom-guard",
            50.0,
            vec![SetIngestCheckpoint::pending("BIG", bad_total)],
        )
        .expect("checkpoint metadata itself is structurally valid");

        let err = run_multi_set_ingest_plan(&mut plan, &IngestBatchConfig::default())
            .expect_err("oversized cards_total must fail closed before allocating");
        assert!(matches!(err, IngestError::InvalidPlan { .. }));
    }
}

#[test]
fn whitespace_padded_duplicate_set_codes_are_rejected() {
    let err = MultiSetIngestPlan::new(
        "dup-trim",
        50.0,
        vec![
            SetIngestCheckpoint::pending("SET_A", 4),
            SetIngestCheckpoint::pending(" SET_A ", 4),
        ],
    )
    .expect_err("whitespace-padded duplicate set code must fail");
    assert!(matches!(err, IngestError::DuplicateSetCode { .. }));
}

#[test]
fn checkpoint_digest_and_empty_plan_remain_deterministic() {
    let mut plan_a = MultiSetIngestPlan::new(
        "det-audit",
        0.0,
        vec![SetIngestCheckpoint::pending("ZERO", 0)],
    )
    .expect("valid plan");
    let mut plan_b = plan_a.clone();
    let cfg = IngestBatchConfig {
        max_sets_per_run: 1,
        ratchet_min_coverage_pct: 0.0,
        verify_lfs_delta: false,
    };

    let rep_a = run_multi_set_ingest_plan(&mut plan_a, &cfg).expect("run a");
    let rep_b = run_multi_set_ingest_plan(&mut plan_b, &cfg).expect("run b");
    assert_eq!(rep_a.report_hash, rep_b.report_hash);
    assert_eq!(plan_a.plan_hash(), plan_b.plan_hash());
}
