#![forbid(unsafe_code)]
//! G146 LFS pack index OID validation, encoded separator rejection, and batch
//! byte accounting E2E suite for `ef-lfs-publisher`.

use ef_lfs_publisher::{
    HARD_MAX_LFS_OBJECT_BYTES, LfsBatchByteLedger, LfsPointerBoundError, LfsPublishError,
    try_build_cdn_pack_index, validate_lfs_oid_hex_pure,
};
use ef_mtg_importer::{LfsAssetEntry, LfsAuditReport, sha256_hex};

fn single_audit(rel_path: &str, oid: String) -> LfsAuditReport {
    LfsAuditReport {
        root_dir: "dist".to_owned(),
        total_files: 1,
        lfs_tracked_files: 1,
        plain_text_files: 0,
        total_lfs_bytes: 64,
        untracked_large_binaries: Vec::new(),
        entries: vec![LfsAssetEntry {
            relative_path: rel_path.to_owned(),
            size_bytes: 64,
            sha256_hex: oid,
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        }],
        passed: true,
        manifest_hash: 0,
    }
}

#[test]
fn g146_lfs_pack_index_rejects_encoded_colon_userinfo_traversal_and_bidi() {
    let valid_oid = sha256_hex(b"g146-lfs-sample");
    assert!(validate_lfs_oid_hex_pure(&valid_oid).is_ok());

    for bad_path in [
        "cards/a%3ab.png",
        "cards/user%40host.png",
        "cards/%2e%2e/evil.png",
        "cards/%252f/evil.png",
        "cards/a\u{202E}b.png",
        "cards/a\u{0085}b.png",
    ] {
        let audit = single_audit(bad_path, valid_oid.clone());
        assert!(
            matches!(
                try_build_cdn_pack_index(&audit, "hsr-test"),
                Err(LfsPublishError::InvalidPath { .. })
            ),
            "must reject LFS path {bad_path:?}"
        );
    }

    let ok = try_build_cdn_pack_index(&single_audit("cards/ok.png", valid_oid), "hsr-test")
        .expect("valid pack index");
    assert_eq!(ok.entries.len(), 1);
    assert_eq!(ok.total_lfs_bytes, 64);
}

#[test]
fn g146_lfs_batch_ledger_enforces_oid_case_and_overflow_safe_budget() {
    let valid_oid = sha256_hex(b"g146-batch");
    let upper_oid = valid_oid.to_ascii_uppercase();
    let mut ledger = LfsBatchByteLedger::new(100);
    assert!(matches!(
        ledger.record_object(&upper_oid, 10, 100),
        Err(LfsPointerBoundError::InvalidOidCharacter { .. })
    ));
    assert_eq!(ledger.record_object(&valid_oid, 60, 100), Ok(60));
    assert!(matches!(
        ledger.record_object(&valid_oid, 50, HARD_MAX_LFS_OBJECT_BYTES),
        Err(LfsPointerBoundError::BatchByteBudgetExceeded { .. })
    ));
    assert_eq!(ledger.object_count, 1);
    assert_eq!(ledger.total_bytes, 60);
}
