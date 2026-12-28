#![forbid(unsafe_code)]
//! Regression tests for manifest pre-validation, duplicate-key rejection,
//! strict birth-date parsing, and tampered deserialized migration step states.

use ef_migration_rehearsal::export_import::{
    DomainLeaseSet, DomainWriterFence, ImportCheckpoint, MigrationTargetStores, StorageDomain,
    build_468_patient_logical_export, run_fenced_logical_import, verify_migration_parity,
};
use ef_migration_rehearsal::{
    MigrationBoundsError, MigrationPhase, MigrationStepState, RehearsalError,
};

fn acquire_all_leases(fence: &mut DomainWriterFence) -> DomainLeaseSet {
    DomainLeaseSet {
        clinic: fence.acquire_exclusive(StorageDomain::CurieClinic, "audit-writer"),
        mobile: fence.acquire_exclusive(StorageDomain::CurieMobile, "audit-writer"),
        connected_care: fence.acquire_exclusive(StorageDomain::ConnectedCare, "audit-writer"),
    }
}

#[test]
fn fenced_import_rejects_tampered_manifest_and_duplicate_keys_before_mutating_state() {
    let base = build_468_patient_logical_export().expect("build export");
    let mut fence = DomainWriterFence::new();
    let leases = acquire_all_leases(&mut fence);

    // 1. Tampered manifest digest must fail closed before writing any record.
    let mut bad_manifest = base.clone();
    bad_manifest.manifest_sha256 = "a".repeat(64);
    let mut target = MigrationTargetStores::default();
    let mut checkpoint = ImportCheckpoint::default();
    let err = run_fenced_logical_import(
        &bad_manifest,
        &fence,
        &leases,
        &mut target,
        &mut checkpoint,
        None,
    )
    .expect_err("tampered manifest must fail before import");
    assert!(matches!(
        err,
        RehearsalError::ChecksumMismatch { subject, .. } if subject == bad_manifest.export_id
    ));
    assert!(checkpoint.committed_patient_keys.is_empty());
    assert_eq!(checkpoint.resume_cycles, 0);
    assert!(target.imported_checksums.is_empty());

    // 2. Duplicate patient_key inside export bundle must fail closed atomically.
    let mut dup_bundle = base;
    let first = dup_bundle.records[0].clone();
    dup_bundle.records.push(first);
    let dup_err = run_fenced_logical_import(
        &dup_bundle,
        &fence,
        &leases,
        &mut target,
        &mut checkpoint,
        None,
    )
    .expect_err("duplicate patient_key must fail");
    assert!(matches!(dup_err, RehearsalError::DomainFailure { .. }));
    assert!(checkpoint.committed_patient_keys.is_empty());
    assert_eq!(checkpoint.resume_cycles, 0);
}

#[test]
fn fenced_import_rejects_trailing_segments_in_birth_date() {
    let mut bundle = build_468_patient_logical_export().expect("build export");
    let linked = bundle
        .records
        .iter_mut()
        .find(|r| r.connected_care_linked)
        .expect("at least one linked record");
    linked.birth_date = "1985-05-12-99".to_owned();

    let mut fence = DomainWriterFence::new();
    let leases = acquire_all_leases(&mut fence);
    let mut target = MigrationTargetStores::default();
    let mut checkpoint = ImportCheckpoint::default();

    let err =
        run_fenced_logical_import(&bundle, &fence, &leases, &mut target, &mut checkpoint, None)
            .expect_err("trailing birth_date segments must be rejected");
    assert!(matches!(
        err,
        RehearsalError::DomainFailure { reason } if reason.contains("trailing segments")
    ));
}

#[test]
fn migration_step_state_rejects_tampered_deserialized_commit_and_rollback() {
    let raw = r#"{
        "current_version": 5,
        "target_version": 3,
        "prior_version": 9999,
        "phase": "applying",
        "migrated_rows": 0,
        "skipped_rows": 0,
        "total_rows": 0
    }"#;
    let mut tampered: MigrationStepState =
        serde_json::from_str(raw).expect("deserialize tampered state");
    assert_eq!(tampered.phase(), MigrationPhase::Applying);

    assert_eq!(
        tampered.commit_step(0, 0),
        Err(MigrationBoundsError::InvalidSchemaStep {
            from_version: 5,
            to_version: 3,
        })
    );
    assert_eq!(tampered.phase(), MigrationPhase::Applying);
    assert_eq!(tampered.current_version(), 5);

    assert_eq!(
        tampered.rollback_step(),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds { version: 9999 })
    );
    assert_eq!(tampered.phase(), MigrationPhase::Applying);
    assert_eq!(tampered.current_version(), 5);
}

#[test]
fn verify_migration_parity_rejects_missing_or_mismatched_imported_checksum() {
    let bundle = build_468_patient_logical_export().expect("build export");
    let mut fence = DomainWriterFence::new();
    let leases = acquire_all_leases(&mut fence);
    let mut target = MigrationTargetStores::default();
    let mut checkpoint = ImportCheckpoint::default();

    run_fenced_logical_import(&bundle, &fence, &leases, &mut target, &mut checkpoint, None)
        .expect("clean import");

    let key = bundle.records[0].patient_key.clone();
    let saved = target
        .imported_checksums
        .insert(key.clone(), "b".repeat(64))
        .expect("saved checksum");
    let mismatch = verify_migration_parity(&bundle, &target, &checkpoint);
    assert!(matches!(
        mismatch,
        Err(RehearsalError::ChecksumMismatch { subject, .. }) if subject == key
    ));

    let _ = target.imported_checksums.remove(&key);
    let missing = verify_migration_parity(&bundle, &target, &checkpoint);
    assert!(matches!(missing, Err(RehearsalError::DomainFailure { .. })));

    let _ = target.imported_checksums.insert(key, saved);
    let ok = verify_migration_parity(&bundle, &target, &checkpoint).expect("restored parity");
    assert!(ok.checksum_parity_matched);
}
