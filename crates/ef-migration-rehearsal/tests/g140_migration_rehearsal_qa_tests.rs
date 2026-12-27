#![forbid(unsafe_code)]
//! G140 QA tests for schema migration rehearsal, rollback, fencing, and checksum integrity.

use ef_migration_rehearsal::export_import::{
    DomainLeaseSet, DomainWriterFence, ImportCheckpoint, MigrationTargetStores, StorageDomain,
    build_468_patient_logical_export, run_fenced_logical_import, verify_migration_parity,
};
use ef_migration_rehearsal::shadow_and_handoff::{
    CutoverRollbackSnapshot, ExecutionMode, OutboundEffectKind, OutboundEffectSink,
    ShadowDiffAudit, execute_clean_rollback,
};
use ef_migration_rehearsal::{
    MAX_REHEARSAL_ROWS, MAX_SCHEMA_VERSION, MIGRATION_BOUNDS_KANI_HARNESS_COUNT,
    MIN_SCHEMA_VERSION, MigrationBoundsError, MigrationPhase, MigrationStepState, RehearsalError,
    apply_or_rollback_version_pure, check_row_conservation_pure,
    is_strictly_monotonic_schema_step_pure,
};

#[test]
fn schema_step_state_machine_bounds_conservation_and_rollback() {
    assert_eq!(MIGRATION_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Schema version bounds at constructor edges.
    assert_eq!(
        MigrationStepState::new(0),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds { version: 0 })
    );
    assert_eq!(
        MigrationStepState::new(MAX_SCHEMA_VERSION + 1),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds {
            version: MAX_SCHEMA_VERSION + 1
        })
    );
    assert_eq!(
        MigrationStepState::new(u32::MAX),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds { version: u32::MAX })
    );

    // Monotonic predicate boundaries.
    assert!(!is_strictly_monotonic_schema_step_pure(0, 1));
    assert!(!is_strictly_monotonic_schema_step_pure(5, 5));
    assert!(!is_strictly_monotonic_schema_step_pure(5, 4));
    assert!(!is_strictly_monotonic_schema_step_pure(
        MAX_SCHEMA_VERSION,
        MAX_SCHEMA_VERSION + 1
    ));
    assert!(is_strictly_monotonic_schema_step_pure(
        MIN_SCHEMA_VERSION,
        MAX_SCHEMA_VERSION
    ));

    // Pure apply / rollback helper preserves prior version on failure or invalid step.
    assert_eq!(apply_or_rollback_version_pure(3, 4, true), (4, true));
    assert_eq!(apply_or_rollback_version_pure(3, 4, false), (3, false));
    assert_eq!(apply_or_rollback_version_pure(4, 3, true), (4, false));

    // Exact overflow-safe row conservation checks.
    assert!(check_row_conservation_pure(0, 0, 0));
    assert!(check_row_conservation_pure(
        MAX_REHEARSAL_ROWS - 1,
        1,
        MAX_REHEARSAL_ROWS
    ));
    assert!(!check_row_conservation_pure(
        MAX_REHEARSAL_ROWS,
        1,
        MAX_REHEARSAL_ROWS + 1
    ));
    assert!(!check_row_conservation_pure(u64::MAX, 1, 0));
    assert!(!check_row_conservation_pure(
        u64::MAX,
        u64::MAX,
        MAX_REHEARSAL_ROWS
    ));

    // Full stateful lifecycle: Idle -> Applying -> RolledBack -> Applying -> Committed.
    let mut state = MigrationStepState::new(MIN_SCHEMA_VERSION).expect("init v1");
    assert_eq!(state.phase(), MigrationPhase::Idle);
    assert_eq!(state.prior_version(), None);
    assert_eq!(
        state.commit_step(0, 0),
        Err(MigrationBoundsError::InvalidPhaseTransition {
            phase: MigrationPhase::Idle
        })
    );
    assert_eq!(
        state.rollback_step(),
        Err(MigrationBoundsError::InvalidPhaseTransition {
            phase: MigrationPhase::Idle
        })
    );

    // Non-monotonic and over-cap begin_step fail closed without mutating state.
    assert_eq!(
        state.begin_step(1, 10),
        Err(MigrationBoundsError::InvalidSchemaStep {
            from_version: 1,
            to_version: 1
        })
    );
    assert_eq!(
        state.begin_step(2, MAX_REHEARSAL_ROWS + 1),
        Err(MigrationBoundsError::RowCountExceedsCap {
            total: MAX_REHEARSAL_ROWS + 1,
            cap: MAX_REHEARSAL_ROWS
        })
    );
    assert_eq!(state.phase(), MigrationPhase::Idle);

    // Enter Applying; reject re-entrant begin and non-conserved commit; then rollback cleanly.
    state.begin_step(2, 468).expect("begin 1->2");
    assert_eq!(state.phase(), MigrationPhase::Applying);
    assert_eq!(state.prior_version(), Some(1));
    assert_eq!(
        state.begin_step(3, 468),
        Err(MigrationBoundsError::InvalidPhaseTransition {
            phase: MigrationPhase::Applying
        })
    );
    assert_eq!(
        state.commit_step(400, 67),
        Err(MigrationBoundsError::RowCountConservationMismatch {
            migrated: 400,
            skipped: 67,
            total: 468
        })
    );
    assert_eq!(
        state.commit_step(u64::MAX, 1),
        Err(MigrationBoundsError::RowCountConservationMismatch {
            migrated: u64::MAX,
            skipped: 1,
            total: 468
        })
    );
    assert_eq!(state.rollback_step(), Ok(1));
    assert_eq!(state.phase(), MigrationPhase::RolledBack);
    assert_eq!(state.current_version(), 1);
    assert_eq!(state.total_rows(), 0);
    assert!(state.is_rows_conserved());

    // Re-attempt step 1->2 and commit with exact conservation; verify JSON round-trip.
    state.begin_step(2, 468).expect("retry begin 1->2");
    assert_eq!(state.commit_step(421, 47), Ok(2));
    assert_eq!(state.phase(), MigrationPhase::Committed);
    assert_eq!(state.migrated_rows(), 421);
    assert_eq!(state.skipped_rows(), 47);
    assert_eq!(state.total_rows(), 468);
    assert!(state.is_rows_conserved());

    let encoded_a = serde_json::to_string(&state).expect("serialize state");
    let decoded: MigrationStepState = serde_json::from_str(&encoded_a).expect("deserialize state");
    let encoded_b = serde_json::to_string(&decoded).expect("re-serialize state");
    assert_eq!(decoded, state);
    assert_eq!(encoded_a, encoded_b);
    assert!(encoded_a.is_ascii());

    // No further monotonic step possible once at MAX_SCHEMA_VERSION.
    let mut top = MigrationStepState::new(MAX_SCHEMA_VERSION).expect("init max");
    assert_eq!(
        top.begin_step(MAX_SCHEMA_VERSION, 1),
        Err(MigrationBoundsError::InvalidSchemaStep {
            from_version: MAX_SCHEMA_VERSION,
            to_version: MAX_SCHEMA_VERSION
        })
    );
    assert_eq!(
        top.rollback_step(),
        Err(MigrationBoundsError::InvalidPhaseTransition {
            phase: MigrationPhase::Idle
        })
    );
}

#[test]
fn logical_export_digest_determinism_stale_fencing_and_manifest_tamper_rejection() {
    let export_a = build_468_patient_logical_export().expect("export a");
    let export_b = build_468_patient_logical_export().expect("export b");
    assert_eq!(export_a.manifest_sha256, export_b.manifest_sha256);
    assert_eq!(export_a.total_resource_rows, export_b.total_resource_rows);
    assert_eq!(export_a.manifest_sha256.len(), 64);
    assert!(export_a.manifest_sha256.is_ascii());

    // Acquire leases, then rotate each domain individually to confirm stale lease rejection.
    let mut fence = DomainWriterFence::new();
    let stale_leases = DomainLeaseSet {
        clinic: fence.acquire_exclusive(StorageDomain::CurieClinic, "writer-v1"),
        mobile: fence.acquire_exclusive(StorageDomain::CurieMobile, "writer-v1"),
        connected_care: fence.acquire_exclusive(StorageDomain::ConnectedCare, "writer-v1"),
    };
    let mut target = MigrationTargetStores::default();
    let mut checkpoint = ImportCheckpoint::default();

    let _new_mobile = fence.acquire_exclusive(StorageDomain::CurieMobile, "writer-v2");
    assert!(matches!(
        run_fenced_logical_import(
            &export_a,
            &fence,
            &stale_leases,
            &mut target,
            &mut checkpoint,
            None
        ),
        Err(RehearsalError::SplitBrainWriteRejected {
            domain: "curie_mobile",
            active_epoch: 2,
            caller_epoch: 1,
            ..
        })
    ));
    assert_eq!(checkpoint.committed_patient_keys.len(), 0);

    // Acquire fresh leases for all domains and complete import cleanly.
    let fresh_leases = DomainLeaseSet {
        clinic: fence.acquire_exclusive(StorageDomain::CurieClinic, "writer-v2"),
        mobile: fence.acquire_exclusive(StorageDomain::CurieMobile, "writer-v2"),
        connected_care: fence.acquire_exclusive(StorageDomain::ConnectedCare, "writer-v2"),
    };
    run_fenced_logical_import(
        &export_a,
        &fence,
        &fresh_leases,
        &mut target,
        &mut checkpoint,
        None,
    )
    .expect("fenced import with fresh leases");

    // Clean manifest passes; tampered manifest digest fails closed with ChecksumMismatch.
    let ok_parity = verify_migration_parity(&export_a, &target, &checkpoint).expect("clean parity");
    assert!(ok_parity.checksum_parity_matched);
    assert_eq!(
        ok_parity.source_manifest_sha256,
        ok_parity.target_manifest_sha256
    );

    let mut tampered = export_a.clone();
    tampered.manifest_sha256 = "0".repeat(64);
    assert!(matches!(
        verify_migration_parity(&tampered, &target, &checkpoint),
        Err(RehearsalError::ChecksumMismatch { .. })
    ));
}

#[test]
fn rollback_checksum_failure_shadow_mode_and_live_cutover_audit_behave_deterministically() {
    let mut fence = DomainWriterFence::new();
    let _legacy = fence.acquire_exclusive(StorageDomain::ConnectedCare, "legacy-bridge");
    let mut snapshot = CutoverRollbackSnapshot::capture(
        "snap-qa-001",
        "legacy-bridge",
        b"synthetic-pre-cutover-bytes".to_vec(),
    );
    assert_eq!(snapshot.state_sha256.len(), 64);

    // Tampered snapshot digest fails closed atomically with RollbackVerificationFailed:
    // neither active_bytes nor the active writer lease is mutated.
    let candidate_lease = fence.acquire_exclusive(StorageDomain::ConnectedCare, "elysian-bridge");
    snapshot.state_sha256 = "f".repeat(64);
    let mut active_bytes = b"candidate-live-bytes".to_vec();
    let err = execute_clean_rollback(
        StorageDomain::ConnectedCare,
        &mut fence,
        &snapshot,
        &mut active_bytes,
    )
    .expect_err("tampered rollback digest must fail closed");
    assert!(matches!(
        err,
        RehearsalError::RollbackVerificationFailed { .. }
    ));
    assert_eq!(active_bytes, b"candidate-live-bytes");
    assert!(fence.verify_writer(&candidate_lease).is_ok());

    // LiveCutover dispatches outbound effects; ShadowZeroOutbound strictly suppresses all of them.
    let mut live_sink = OutboundEffectSink::new(ExecutionMode::LiveCutover);
    live_sink.emit(OutboundEffectKind::EhrWrite, "live-1");
    live_sink.emit(OutboundEffectKind::FcmPush, "live-2");
    assert_eq!(live_sink.dispatched_count(), 2);
    assert_eq!(live_sink.suppressed_count(), 0);
    assert!(
        live_sink
            .audit_log()
            .iter()
            .all(|e| !e.suppressed_by_shadow)
    );

    let mut shadow_sink = OutboundEffectSink::new(ExecutionMode::ShadowZeroOutbound);
    shadow_sink.emit(OutboundEffectKind::EhrWrite, "shadow-1");
    shadow_sink.emit(OutboundEffectKind::SmsDispatch, "shadow-2");
    assert_eq!(shadow_sink.dispatched_count(), 0);
    assert_eq!(shadow_sink.suppressed_count(), 2);
    assert!(
        shadow_sink
            .audit_log()
            .iter()
            .all(|e| e.suppressed_by_shadow)
    );

    // ShadowDiffAudit catches body-only mismatches even when HTTP statuses match.
    let status_same_body_diff = ShadowDiffAudit::compare(
        "/api/status",
        200,
        200,
        br#"{"ok":true}"#,
        br#"{"ok":false}"#,
    );
    assert!(!status_same_body_diff.parity_matched);
    assert_ne!(
        status_same_body_diff.reference_digest,
        status_same_body_diff.replacement_digest
    );
}
