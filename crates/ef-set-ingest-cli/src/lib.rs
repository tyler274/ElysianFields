//! Resumable multi-set offline MTG ingestion orchestrator with checkpoints and coverage ratchets.
//!
//! Pure, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod checkpoint;
pub mod manifest_entry_and_collector_bounds;
pub mod orchestrator;

pub use checkpoint::{MultiSetIngestPlan, SetIngestCheckpoint, SetIngestStatus};
pub use manifest_entry_and_collector_bounds::{
    DEFAULT_MANIFEST_ENTRIES_CAP, IngestManifestEntry, IngestManifestSummary,
    MAX_MANIFEST_ENTRIES_CAP, MAX_SET_COLLECTOR_TOTAL, SET_INGEST_BOUNDS_KANI_HARNESS_COUNT,
    SetIngestBoundsError, check_ingest_accounting_pure, clamp_manifest_entry_cap_pure,
    ingest_manifest_entries_bounded, validate_collector_number_pure,
};
pub use orchestrator::{
    IngestBatchConfig, IngestError, MultiSetIngestReport, SetRunOutcome, run_multi_set_ingest_plan,
};

/// Executes a deterministic 3-set offline showcase ingestion plan spanning bulk synthesis,
/// card-factory compilation, coverage ratchet gating, and zero-duplicate LFS delta checks.
///
/// # Panics
///
/// Panics only if the static showcase plan invariants are broken.
#[must_use]
pub fn run_multi_set_ingest_showcase() -> MultiSetIngestReport {
    let sets = vec![
        SetIngestCheckpoint::pending("SHW", 12),
        SetIngestCheckpoint::pending("HSR", 18),
        SetIngestCheckpoint::pending("BLB", 8),
    ];
    let mut plan = MultiSetIngestPlan::new("showcase-multiset-plan", 50.0, sets)
        .expect("static showcase plan must be valid");
    let config = IngestBatchConfig {
        max_sets_per_run: 3,
        ratchet_min_coverage_pct: 50.0,
        verify_lfs_delta: true,
    };
    run_multi_set_ingest_plan(&mut plan, &config).expect("static showcase plan must pass ratchet")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_three_set_plan(ratchet_min: f64) -> MultiSetIngestPlan {
        MultiSetIngestPlan::new(
            "test-batch-001",
            ratchet_min,
            vec![
                SetIngestCheckpoint::pending("SET_A", 12),
                SetIngestCheckpoint::pending("SET_B", 16),
                SetIngestCheckpoint::pending("SET_C", 8),
            ],
        )
        .expect("valid three-set plan")
    }

    #[test]
    fn showcase_runs_all_sets_and_verifies_lfs_delta_dedup() {
        let report = run_multi_set_ingest_showcase();
        assert_eq!(report.plan_id, "showcase-multiset-plan");
        assert_eq!(report.started_from_index, 0);
        assert_eq!(report.skipped_completed_sets, 0);
        assert_eq!(report.processed_sets_this_run, 3);
        assert_eq!(report.completed_total, 3);
        assert_eq!(report.total_sets, 3);
        assert_eq!(report.resume_from_index, 3);
        assert_eq!(report.total_cards_processed, 38);
        assert!(report.lfs_delta_verified);
        assert!(report.lfs_total_bytes_to_upload > 0);
        // Sets 2 and 3 reuse the shared card frame asset OID from Set 1.
        assert_eq!(report.set_outcomes[0].lfs_unchanged_oids, 0);
        assert_eq!(report.set_outcomes[1].lfs_unchanged_oids, 1);
        assert_eq!(report.set_outcomes[2].lfs_unchanged_oids, 1);
        assert_eq!(report.lfs_total_unchanged_oids, 2);
        assert_eq!(report.set_outcomes[0].lfs_dry_run_only, Some(false));
    }

    #[test]
    fn resume_mid_batch_skips_completed_sets_without_reprocessing() {
        let mut plan = make_three_set_plan(50.0);
        let single_cfg = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: true,
        };

        let run1 = run_multi_set_ingest_plan(&mut plan, &single_cfg).expect("run 1 ok");
        assert_eq!(run1.started_from_index, 0);
        assert_eq!(run1.skipped_completed_sets, 0);
        assert_eq!(run1.processed_sets_this_run, 1);
        assert_eq!(run1.resume_from_index, 1);
        assert_eq!(run1.completed_total, 1);
        assert_eq!(run1.set_outcomes[0].set_code, "SET_A");
        assert_eq!(plan.sets[0].status, SetIngestStatus::Completed);
        assert_eq!(plan.sets[1].status, SetIngestStatus::Pending);

        let run2 = run_multi_set_ingest_plan(&mut plan, &single_cfg).expect("run 2 ok");
        assert_eq!(run2.started_from_index, 1);
        assert_eq!(run2.skipped_completed_sets, 1);
        assert_eq!(run2.processed_sets_this_run, 1);
        assert_eq!(run2.resume_from_index, 2);
        assert_eq!(run2.completed_total, 2);
        assert_eq!(run2.set_outcomes[0].set_code, "SET_B");

        let run3 = run_multi_set_ingest_plan(&mut plan, &single_cfg).expect("run 3 ok");
        assert_eq!(run3.started_from_index, 2);
        assert_eq!(run3.skipped_completed_sets, 2);
        assert_eq!(run3.processed_sets_this_run, 1);
        assert_eq!(run3.resume_from_index, 3);
        assert_eq!(run3.completed_total, 3);
        assert_eq!(run3.set_outcomes[0].set_code, "SET_C");
        assert!(plan.is_complete());

        // Fourth invocation is a clean no-op skipping all completed sets.
        let run4 = run_multi_set_ingest_plan(&mut plan, &single_cfg).expect("run 4 noop ok");
        assert_eq!(run4.started_from_index, 3);
        assert_eq!(run4.skipped_completed_sets, 3);
        assert_eq!(run4.processed_sets_this_run, 0);
        assert_eq!(run4.total_cards_processed, 0);
        assert!(run4.set_outcomes.is_empty());
    }

    #[test]
    fn resume_in_progress_set_processes_only_remaining_cards() {
        let mut plan = make_three_set_plan(50.0);
        plan.record_progress(0, 5, 80.0, SetIngestStatus::InProgress)
            .expect("mark first set in progress");
        plan.validate().expect("in-progress plan is valid");

        let cfg = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: false,
        };
        let report = run_multi_set_ingest_plan(&mut plan, &cfg).expect("resume ok");
        assert_eq!(report.set_outcomes[0].set_code, "SET_A");
        assert_eq!(report.set_outcomes[0].cards_processed, 12);
        assert_eq!(report.set_outcomes[0].newly_processed_cards, 7);
        assert_eq!(plan.sets[0].status, SetIngestStatus::Completed);
        assert_eq!(plan.resume_from_index, 1);
    }

    #[test]
    fn ratchet_fails_closed_and_marks_checkpoint_with_valid_digest() {
        let mut plan = make_three_set_plan(50.0);
        let strict_cfg = IngestBatchConfig {
            max_sets_per_run: 3,
            ratchet_min_coverage_pct: 99.9,
            verify_lfs_delta: true,
        };

        let err = run_multi_set_ingest_plan(&mut plan, &strict_cfg)
            .expect_err("strict ratchet must fail closed");
        assert!(matches!(err, IngestError::RatchetFailed { .. }));
        assert_eq!(plan.sets[0].status, SetIngestStatus::RatchetFailed);
        assert!(plan.sets[0].verify_digest());
        assert_eq!(plan.completed_count, 0);
        assert_eq!(plan.resume_from_index, 0);
        // Failed plan still passes ledger integrity checks for diagnostics/retry.
        plan.validate().expect("failed plan keeps valid digest");
    }

    #[test]
    fn config_cannot_weaken_plan_ratchet_floor() {
        let mut plan = make_three_set_plan(99.9);
        let weak_cfg = IngestBatchConfig {
            max_sets_per_run: 2,
            ratchet_min_coverage_pct: 0.0,
            verify_lfs_delta: false,
        };
        let err = run_multi_set_ingest_plan(&mut plan, &weak_cfg)
            .expect_err("plan ratchet floor must dominate weaker config");
        assert!(matches!(err, IngestError::RatchetFailed { .. }));
    }

    #[test]
    fn corrupted_digest_is_rejected_by_validate_and_orchestrator() {
        let mut plan = make_three_set_plan(50.0);
        plan.sets[1].cards_processed = 3;
        let err = plan.validate().expect_err("tampered checkpoint must fail");
        assert!(matches!(err, IngestError::CorruptedDigest { .. }));

        let cfg = IngestBatchConfig::default();
        let run_err = run_multi_set_ingest_plan(&mut plan, &cfg)
            .expect_err("orchestrator must reject corrupted digest");
        assert!(matches!(run_err, IngestError::CorruptedDigest { .. }));
    }

    #[test]
    fn corrupted_digest_on_record_progress_is_rejected() {
        let mut plan = make_three_set_plan(50.0);
        plan.sets[0].digest ^= 0xdead_beef;
        let err = plan
            .record_progress(0, 4, 70.0, SetIngestStatus::InProgress)
            .expect_err("corrupted digest rejected on mutation");
        assert!(matches!(err, IngestError::CorruptedDigest { .. }));
    }

    #[test]
    fn non_monotonic_card_count_regression_is_rejected() {
        let mut plan = make_three_set_plan(50.0);
        plan.record_progress(0, 6, 75.0, SetIngestStatus::InProgress)
            .expect("initial progress ok");
        let err = plan
            .record_progress(0, 4, 80.0, SetIngestStatus::InProgress)
            .expect_err("regressing cards_processed must fail");
        assert!(matches!(err, IngestError::NonMonotonicProgress { .. }));
    }

    #[test]
    fn completed_set_cannot_regress_to_pending_or_in_progress() {
        let mut plan = make_three_set_plan(50.0);
        plan.record_progress(0, 12, 85.0, SetIngestStatus::Completed)
            .expect("complete ok");
        let err = plan
            .record_progress(0, 12, 85.0, SetIngestStatus::InProgress)
            .expect_err("cannot regress completed set");
        assert!(matches!(err, IngestError::NonMonotonicProgress { .. }));
    }

    #[test]
    fn out_of_order_completed_checkpoint_fails_validation() {
        let mut sets = vec![
            SetIngestCheckpoint::pending("SET_A", 10),
            SetIngestCheckpoint::pending("SET_B", 10),
        ];
        sets[1].cards_processed = 10;
        sets[1].coverage_pct = 90.0;
        sets[1].status = SetIngestStatus::Completed;
        sets[1].refresh_digest();

        let err = MultiSetIngestPlan::new("bad-order", 50.0, sets)
            .expect_err("out-of-order completed set must fail");
        assert!(matches!(err, IngestError::NonMonotonicProgress { .. }));
    }

    #[test]
    fn duplicate_and_empty_set_codes_are_rejected() {
        let dup = MultiSetIngestPlan::new(
            "dup-plan",
            50.0,
            vec![
                SetIngestCheckpoint::pending("DUP", 4),
                SetIngestCheckpoint::pending("DUP", 8),
            ],
        );
        assert!(matches!(dup, Err(IngestError::DuplicateSetCode { .. })));

        let empty = MultiSetIngestPlan::new(
            "empty-code",
            50.0,
            vec![SetIngestCheckpoint::pending("   ", 4)],
        );
        assert!(matches!(empty, Err(IngestError::EmptySetCode)));
    }

    #[test]
    fn invalid_config_and_non_finite_thresholds_fail_closed() {
        let mut plan = make_three_set_plan(50.0);

        let zero_max = IngestBatchConfig {
            max_sets_per_run: 0,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: true,
        };
        assert!(matches!(
            run_multi_set_ingest_plan(&mut plan, &zero_max),
            Err(IngestError::InvalidConfig { .. })
        ));

        let nan_ratchet = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: f64::NAN,
            verify_lfs_delta: true,
        };
        assert!(matches!(
            run_multi_set_ingest_plan(&mut plan, &nan_ratchet),
            Err(IngestError::InvalidConfig { .. })
        ));

        let over_hundred = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: 100.1,
            verify_lfs_delta: true,
        };
        assert!(matches!(
            run_multi_set_ingest_plan(&mut plan, &over_hundred),
            Err(IngestError::InvalidConfig { .. })
        ));
    }

    #[test]
    fn report_and_plan_hash_are_strictly_deterministic() {
        let mut plan_a = make_three_set_plan(50.0);
        let mut plan_b = make_three_set_plan(50.0);
        let cfg = IngestBatchConfig {
            max_sets_per_run: 3,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: true,
        };

        let rep_a = run_multi_set_ingest_plan(&mut plan_a, &cfg).expect("run a ok");
        let rep_b = run_multi_set_ingest_plan(&mut plan_b, &cfg).expect("run b ok");

        assert_eq!(rep_a, rep_b);
        assert_eq!(rep_a.report_hash, rep_b.report_hash);
        assert_eq!(plan_a, plan_b);
        assert_eq!(plan_a.plan_hash(), plan_b.plan_hash());
    }

    #[test]
    fn lfs_delta_can_be_disabled_cleanly() {
        let mut plan = make_three_set_plan(50.0);
        let cfg = IngestBatchConfig {
            max_sets_per_run: 2,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: false,
        };

        let report = run_multi_set_ingest_plan(&mut plan, &cfg).expect("run without lfs ok");
        assert!(!report.lfs_delta_verified);
        assert_eq!(report.lfs_total_bytes_to_upload, 0);
        assert_eq!(report.lfs_total_unchanged_oids, 0);
        for outcome in &report.set_outcomes {
            assert_eq!(outcome.lfs_index_hash, None);
            assert_eq!(outcome.lfs_dry_run_only, None);
            assert_eq!(outcome.lfs_bytes_to_upload, 0);
        }
    }

    #[test]
    fn serde_round_trip_preserves_plan_and_report_and_resume() {
        let mut plan = make_three_set_plan(50.0);
        let step_cfg = IngestBatchConfig {
            max_sets_per_run: 1,
            ratchet_min_coverage_pct: 50.0,
            verify_lfs_delta: true,
        };

        let report1 = run_multi_set_ingest_plan(&mut plan, &step_cfg).expect("step 1 ok");
        let plan_json = serde_json::to_string(&plan).expect("serialize plan");
        let mut restored_plan: MultiSetIngestPlan =
            serde_json::from_str(&plan_json).expect("deserialize plan");
        assert_eq!(plan, restored_plan);
        restored_plan.validate().expect("restored plan valid");

        let report_json = serde_json::to_string(&report1).expect("serialize report");
        let restored_report: MultiSetIngestReport =
            serde_json::from_str(&report_json).expect("deserialize report");
        assert_eq!(report1, restored_report);

        let cfg_json = serde_json::to_string(&step_cfg).expect("serialize config");
        let restored_cfg: IngestBatchConfig =
            serde_json::from_str(&cfg_json).expect("deserialize config");
        assert_eq!(step_cfg, restored_cfg);

        // Resuming from deserialized plan skips SET_A and advances cleanly to SET_B.
        let report2 = run_multi_set_ingest_plan(&mut restored_plan, &restored_cfg)
            .expect("resumed step 2 ok");
        assert_eq!(report2.skipped_completed_sets, 1);
        assert_eq!(report2.set_outcomes[0].set_code, "SET_B");
    }

    #[test]
    fn zero_card_set_completes_cleanly_with_full_coverage() {
        let mut plan = MultiSetIngestPlan::new(
            "empty-set-plan",
            50.0,
            vec![SetIngestCheckpoint::pending("EMPTY", 0)],
        )
        .expect("valid empty set plan");
        let cfg = IngestBatchConfig::default();
        let report = run_multi_set_ingest_plan(&mut plan, &cfg).expect("empty set ok");
        assert_eq!(report.processed_sets_this_run, 1);
        assert_eq!(report.set_outcomes[0].cards_processed, 0);
        assert!((report.set_outcomes[0].coverage_pct - 100.0).abs() < f64::EPSILON);
        assert!(plan.is_complete());
    }
}
