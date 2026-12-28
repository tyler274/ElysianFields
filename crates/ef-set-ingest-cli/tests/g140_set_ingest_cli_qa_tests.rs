#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-set-ingest-cli`.
//!
//! Covers plan/config/checkpoint validation boundaries, `-0.0` canonical digest
//! stability, manifest bounds and `u64` accounting overflow checks, special-char
//! set-code slug sanitization, synthetic-corpus batch branch (> showcase len),
//! and deterministic `plan_hash()` / `report_hash` parity.

use ef_set_ingest_cli::{
    DEFAULT_MANIFEST_ENTRIES_CAP, IngestBatchConfig, IngestError, IngestManifestEntry,
    IngestManifestSummary, MAX_MANIFEST_ENTRIES_CAP, MAX_SET_COLLECTOR_TOTAL, MultiSetIngestPlan,
    SET_INGEST_BOUNDS_KANI_HARNESS_COUNT, SetIngestBoundsError, SetIngestCheckpoint,
    SetIngestStatus, check_ingest_accounting_pure, clamp_manifest_entry_cap_pure,
    ingest_manifest_entries_bounded, run_multi_set_ingest_plan, run_multi_set_ingest_showcase,
    validate_collector_number_pure,
};

#[test]
fn plan_config_and_checkpoint_validation_reject_malformed_inputs() {
    // Empty/whitespace plan_id and non-finite or out-of-range ratchet floors fail closed.
    assert!(matches!(
        MultiSetIngestPlan::new("   ", 50.0, vec![]),
        Err(IngestError::InvalidPlan { .. })
    ));
    for bad_pct in [-0.1, 100.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            matches!(
                MultiSetIngestPlan::new("p", bad_pct, vec![]),
                Err(IngestError::InvalidPlan { .. })
            ),
            "plan must reject ratchet {bad_pct}"
        );
        let mut ok_plan = MultiSetIngestPlan::new("p", 50.0, vec![]).expect("empty plan ok");
        let cfg = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: bad_pct,
            verify_lfs_delta: false,
        };
        assert!(
            matches!(
                run_multi_set_ingest_plan(&mut ok_plan, &cfg),
                Err(IngestError::InvalidConfig { .. })
            ),
            "config must reject ratchet {bad_pct}"
        );
    }

    // Empty plan is immediately complete and runs cleanly as a no-op.
    let mut empty = MultiSetIngestPlan::new("empty", 0.0, vec![]).expect("empty valid");
    assert!(empty.is_complete());
    let empty_report = run_multi_set_ingest_plan(&mut empty, &IngestBatchConfig::default())
        .expect("empty plan noop");
    assert_eq!(empty_report.processed_sets_this_run, 0);
    assert!((empty_report.aggregate_coverage_pct - 100.0).abs() < f64::EPSILON);

    // record_progress guards: OOB index, invalid coverage, overflow cards, status mismatches.
    let mut plan = MultiSetIngestPlan::new(
        "guards",
        60.0,
        vec![
            SetIngestCheckpoint::pending("A", 10),
            SetIngestCheckpoint::pending("B", 10),
        ],
    )
    .expect("plan ok");
    assert!(matches!(
        plan.record_progress(5, 1, 50.0, SetIngestStatus::InProgress),
        Err(IngestError::SetIndexOutOfBounds {
            index: 5,
            total_sets: 2
        })
    ));
    assert!(matches!(
        plan.record_progress(0, 1, f64::INFINITY, SetIngestStatus::InProgress),
        Err(IngestError::InvalidPlan { .. })
    ));
    assert!(matches!(
        plan.record_progress(0, 11, 50.0, SetIngestStatus::InProgress),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
    assert!(matches!(
        plan.record_progress(0, 1, 50.0, SetIngestStatus::Pending),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
    assert!(matches!(
        plan.record_progress(0, 9, 90.0, SetIngestStatus::Completed),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
    assert!(matches!(
        plan.record_progress(0, 10, 59.9, SetIngestStatus::Completed),
        Err(IngestError::RatchetFailed { .. })
    ));

    // Tampered cursor fields and skipped InProgress set fail validation.
    let mut bad_completed_count = plan.clone();
    bad_completed_count.completed_count = 1;
    assert!(matches!(
        bad_completed_count.validate(),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
    let mut bad_resume = plan.clone();
    bad_resume.resume_from_index = 1;
    assert!(matches!(
        bad_resume.validate(),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
    let mut skipped_in_progress = plan;
    skipped_in_progress.sets[1].status = SetIngestStatus::InProgress;
    skipped_in_progress.sets[1].cards_processed = 1;
    skipped_in_progress.sets[1].refresh_digest();
    assert!(matches!(
        skipped_in_progress.validate(),
        Err(IngestError::NonMonotonicProgress { .. })
    ));
}

#[test]
fn manifest_bounds_accounting_overflow_and_json_roundtrip() {
    assert_eq!(SET_INGEST_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(DEFAULT_MANIFEST_ENTRIES_CAP, 1_024);

    assert_eq!(clamp_manifest_entry_cap_pure(0, 0), 0);
    assert_eq!(clamp_manifest_entry_cap_pure(u32::MAX, 0), 0);
    assert_eq!(clamp_manifest_entry_cap_pure(u32::MAX, u32::MAX), u32::MAX);

    // Exact collector_total upper boundary succeeds; +1 fails closed.
    assert!(
        validate_collector_number_pure(MAX_SET_COLLECTOR_TOTAL, MAX_SET_COLLECTOR_TOTAL).is_ok()
    );
    assert_eq!(
        ingest_manifest_entries_bounded(&[], 0, 1),
        Err(SetIngestBoundsError::ZeroCollectorTotal)
    );
    assert_eq!(
        ingest_manifest_entries_bounded(&[], MAX_SET_COLLECTOR_TOTAL + 1, 1),
        Err(SetIngestBoundsError::CollectorTotalTooLarge {
            total: MAX_SET_COLLECTOR_TOTAL + 1,
            max: MAX_SET_COLLECTOR_TOTAL,
        })
    );
    assert_eq!(
        ingest_manifest_entries_bounded(&[], MAX_SET_COLLECTOR_TOTAL, MAX_MANIFEST_ENTRIES_CAP)
            .expect("exact max bounds ok")
            .total_entries,
        0
    );

    // Secondary checked_add overflow in check_ingest_accounting_pure fails closed.
    assert!(!check_ingest_accounting_pure(0, u64::MAX, 1, u64::MAX));
    assert!(check_ingest_accounting_pure(u64::MAX, 0, 0, u64::MAX));

    // Invalid collector number on a duplicate card_id counts as rejected, not skipped.
    let entries = vec![
        IngestManifestEntry {
            collector_number: 1,
            card_id: "dup-id".to_owned(),
        },
        IngestManifestEntry {
            collector_number: 99,
            card_id: "dup-id".to_owned(),
        },
    ];
    let summary = ingest_manifest_entries_bounded(&entries, 10, 10).expect("bounded ok");
    assert_eq!(summary.accepted, 1);
    assert_eq!(summary.rejected, 1);
    assert_eq!(summary.skipped_duplicates, 0);
    assert!(summary.accounting_verified);

    // JSON round-trip for entry, summary, and error variants.
    let e_json = serde_json::to_string(&entries[0]).expect("encode entry");
    let e_back: IngestManifestEntry = serde_json::from_str(&e_json).expect("decode entry");
    assert_eq!(e_back, entries[0]);

    let s_json = serde_json::to_string(&summary).expect("encode summary");
    let s_back: IngestManifestSummary = serde_json::from_str(&s_json).expect("decode summary");
    assert_eq!(s_back, summary);

    let err = SetIngestBoundsError::CollectorNumberOutOfRange {
        number: 11,
        total: 10,
    };
    let err_json = serde_json::to_string(&err).expect("encode err");
    let err_back: SetIngestBoundsError = serde_json::from_str(&err_json).expect("decode err");
    assert_eq!(err_back, err);
}

#[test]
fn offline_corpus_slug_sanitization_and_deterministic_digests() {
    // Canonical -0.0 equals +0.0 for checkpoint digest and plan_hash.
    let mut cp_pos = SetIngestCheckpoint::pending("Z", 4);
    cp_pos.coverage_pct = 0.0;
    cp_pos.refresh_digest();
    let mut cp_neg = SetIngestCheckpoint::pending("Z", 4);
    cp_neg.coverage_pct = -0.0;
    cp_neg.refresh_digest();
    assert_eq!(cp_pos.digest, cp_neg.digest);

    let plan_pos = MultiSetIngestPlan::new("canon", 0.0, vec![cp_pos]).expect("pos ok");
    let plan_neg = MultiSetIngestPlan::new("canon", -0.0, vec![cp_neg]).expect("neg ok");
    assert_eq!(plan_pos.plan_hash(), plan_neg.plan_hash());

    let plan_other_id =
        MultiSetIngestPlan::new("canon-b", 0.0, vec![SetIngestCheckpoint::pending("Z", 4)])
            .expect("other ok");
    assert_ne!(plan_pos.plan_hash(), plan_other_id.plan_hash());

    // Special-character / leading-dash set codes and large synthetic-corpus set (> showcase len).
    let mut special_plan = MultiSetIngestPlan::new(
        "offline-special",
        0.0,
        vec![
            SetIngestCheckpoint::pending("-lead/dash set", 6),
            SetIngestCheckpoint::pending("SYN25", 25),
        ],
    )
    .expect("special plan ok");
    let cfg = IngestBatchConfig {
        max_sets_per_run: 2,
        ratchet_min_coverage_pct: 0.0,
        verify_lfs_delta: true,
    };
    let report = run_multi_set_ingest_plan(&mut special_plan, &cfg).expect("special run ok");
    assert_eq!(report.processed_sets_this_run, 2);
    assert_eq!(report.total_cards_processed, 31);
    assert!(report.lfs_delta_verified);
    assert!(report.lfs_total_bytes_to_upload > 0);
    assert!(special_plan.is_complete());

    // Repeated showcase runs produce identical report_hash and totals.
    let s1 = run_multi_set_ingest_showcase();
    let s2 = run_multi_set_ingest_showcase();
    assert_eq!(s1, s2);
    assert_eq!(s1.report_hash, s2.report_hash);
}
