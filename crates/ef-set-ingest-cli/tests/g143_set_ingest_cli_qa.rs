//! G143.43 QA suite for `ef-set-ingest-cli`.
//!
//! Covers pure-ASCII diagnostic formatting across validation error variants,
//! manifest cap clamping boundaries, and resuming mixed LFS-delta runs.

#![forbid(unsafe_code)]

use ef_set_ingest_cli::{
    DEFAULT_MANIFEST_ENTRIES_CAP, IngestBatchConfig, IngestError, MAX_MANIFEST_ENTRIES_CAP,
    MultiSetIngestPlan, SetIngestBoundsError, SetIngestCheckpoint, SetIngestStatus,
    clamp_manifest_entry_cap_pure, run_multi_set_ingest_plan, validate_collector_number_pure,
};

#[test]
fn ingest_diagnostics_are_pure_ascii_and_reject_invalid_bounds() {
    let mut plan = MultiSetIngestPlan::new(
        "ascii-diag-plan",
        50.0,
        vec![SetIngestCheckpoint::pending("ASC", 4)],
    )
    .expect("valid plan");

    let mut errors: Vec<String> = Vec::new();

    for bad_cfg in [
        IngestBatchConfig {
            max_sets_per_run: 0,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: false,
        },
        IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: -0.1,
            verify_lfs_delta: false,
        },
        IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: f64::NAN,
            verify_lfs_delta: false,
        },
        IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: 100.1,
            verify_lfs_delta: false,
        },
    ] {
        let err = run_multi_set_ingest_plan(&mut plan, &bad_cfg).expect_err("invalid config");
        assert!(matches!(err, IngestError::InvalidConfig { .. }));
        errors.push(err.to_string());
    }

    let empty_id_err =
        MultiSetIngestPlan::new("   ", 50.0, vec![SetIngestCheckpoint::pending("ASC", 4)])
            .expect_err("empty plan id");
    assert!(matches!(empty_id_err, IngestError::InvalidPlan { .. }));
    errors.push(empty_id_err.to_string());

    let inf_cov_err = MultiSetIngestPlan::new(
        "inf-plan",
        f64::INFINITY,
        vec![SetIngestCheckpoint::pending("ASC", 4)],
    )
    .expect_err("infinite ratchet");
    assert!(matches!(inf_cov_err, IngestError::InvalidPlan { .. }));
    errors.push(inf_cov_err.to_string());

    let dup_err = MultiSetIngestPlan::new(
        "dup-plan",
        50.0,
        vec![
            SetIngestCheckpoint::pending("DUP", 2),
            SetIngestCheckpoint::pending("DUP", 2),
        ],
    )
    .expect_err("duplicate code");
    assert!(matches!(dup_err, IngestError::DuplicateSetCode { .. }));
    errors.push(dup_err.to_string());

    let oob_err = plan
        .record_progress(9, 1, 50.0, SetIngestStatus::InProgress)
        .expect_err("out of bounds index");
    assert!(matches!(oob_err, IngestError::SetIndexOutOfBounds { .. }));
    errors.push(oob_err.to_string());

    assert_eq!(
        clamp_manifest_entry_cap_pure(0, DEFAULT_MANIFEST_ENTRIES_CAP),
        0
    );
    assert_eq!(
        clamp_manifest_entry_cap_pure(u32::MAX, MAX_MANIFEST_ENTRIES_CAP),
        MAX_MANIFEST_ENTRIES_CAP
    );
    let col_zero = validate_collector_number_pure(0, 10).expect_err("collector 0");
    assert!(matches!(
        col_zero,
        SetIngestBoundsError::CollectorNumberOutOfRange {
            number: 0,
            total: 10
        }
    ));
    errors.push(col_zero.to_string());

    for msg in &errors {
        assert!(!msg.is_empty());
        assert!(msg.is_ascii(), "expected pure-ASCII diagnostic: {msg:?}");
    }
}

#[test]
fn multi_set_plan_resume_with_mixed_lfs_flag_stays_deterministic() {
    let build_plan = || {
        MultiSetIngestPlan::new(
            "mixed-lfs-plan",
            50.0,
            vec![
                SetIngestCheckpoint::pending("MX1", 6),
                SetIngestCheckpoint::pending("MX2", 6),
            ],
        )
        .expect("valid plan")
    };

    let no_lfs = IngestBatchConfig {
        max_sets_per_run: 1,
        ratchet_min_coverage_pct: 50.0,
        verify_lfs_delta: false,
    };
    let with_lfs = IngestBatchConfig {
        max_sets_per_run: 1,
        ratchet_min_coverage_pct: 50.0,
        verify_lfs_delta: true,
    };

    let mut plan_a = build_plan();
    let mut plan_b = build_plan();

    let a1 = run_multi_set_ingest_plan(&mut plan_a, &no_lfs).expect("a1");
    let b1 = run_multi_set_ingest_plan(&mut plan_b, &no_lfs).expect("b1");
    assert_eq!(a1.report_hash, b1.report_hash);
    assert!(!a1.lfs_delta_verified);
    assert_eq!(a1.resume_from_index, 1);

    let a2 = run_multi_set_ingest_plan(&mut plan_a, &with_lfs).expect("a2");
    let b2 = run_multi_set_ingest_plan(&mut plan_b, &with_lfs).expect("b2");
    assert_eq!(a2.report_hash, b2.report_hash);
    assert_eq!(plan_a.plan_hash(), plan_b.plan_hash());
    assert!(a2.lfs_delta_verified);
    assert_eq!(a2.skipped_completed_sets, 1);
    assert_eq!(a2.completed_total, 2);
    assert_eq!(a2.resume_from_index, 2);
    assert!(plan_a.is_complete());
}
