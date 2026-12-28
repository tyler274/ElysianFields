#![forbid(unsafe_code)]

use ef_set_ingest_cli::{
    IngestBatchConfig, IngestError, IngestManifestEntry, MultiSetIngestPlan, SetIngestBoundsError,
    SetIngestCheckpoint, check_ingest_accounting_pure, ingest_manifest_entries_bounded,
    run_multi_set_ingest_plan, validate_collector_number_pure,
};

#[test]
fn manifest_collector_bounds_and_accounting_fail_closed() {
    assert_eq!(
        validate_collector_number_pure(0, 100),
        Err(SetIngestBoundsError::CollectorNumberOutOfRange {
            number: 0,
            total: 100,
        })
    );
    assert_eq!(
        validate_collector_number_pure(101, 100),
        Err(SetIngestBoundsError::CollectorNumberOutOfRange {
            number: 101,
            total: 100,
        })
    );
    assert!(!check_ingest_accounting_pure(u64::MAX, 1, 0, u64::MAX));
    assert!(check_ingest_accounting_pure(3, 1, 1, 5));

    let entries = vec![
        IngestManifestEntry {
            collector_number: 1,
            card_id: "c1".to_owned(),
        },
        IngestManifestEntry {
            collector_number: 1,
            card_id: "c2".to_owned(),
        },
        IngestManifestEntry {
            collector_number: 2,
            card_id: "   ".to_owned(),
        },
    ];
    let summary = ingest_manifest_entries_bounded(&entries, 10, 10).expect("summary ok");
    assert!(summary.accounting_verified);
    assert_eq!(summary.accepted, 1);
    assert_eq!(summary.skipped_duplicates, 1);
    assert_eq!(summary.rejected, 1);
}

#[test]
fn ingest_plan_rejects_tampered_checkpoint_and_invalid_ratchet() {
    let mut plan = MultiSetIngestPlan::new(
        "audit-plan",
        50.0,
        vec![SetIngestCheckpoint::pending("TST", 4)],
    )
    .expect("valid plan");
    plan.sets[0].cards_processed = 1;
    assert!(matches!(
        run_multi_set_ingest_plan(&mut plan, &IngestBatchConfig::default()),
        Err(IngestError::CorruptedDigest { .. })
    ));

    let bad_plan = MultiSetIngestPlan::new(
        "bad-ratchet",
        f64::NAN,
        vec![SetIngestCheckpoint::pending("TST", 4)],
    );
    assert!(matches!(bad_plan, Err(IngestError::InvalidPlan { .. })));
}
