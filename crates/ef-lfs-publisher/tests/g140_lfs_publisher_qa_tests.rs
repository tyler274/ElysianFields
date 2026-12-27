#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ef_lfs_publisher::{
    CDN_PACK_SCHEMA_VERSION, CdnPackEntry, CdnPackIndex, HARD_MAX_LFS_OBJECT_BYTES,
    LFS_OID_HEX_LEN, LfsBatchByteLedger, LfsDeltaPlan, LfsPointerBoundError, LfsPublishError,
    MIN_LFS_OBJECT_SIZE_BYTES, PUBLISHER_CDN_PACK_SCHEMA_VERSION, PromoteConfig,
    build_cdn_pack_index, build_lfs_upload_plan, checked_accumulate_lfs_batch_bytes_pure,
    clamp_lfs_object_size_ceiling_pure, diff_pack_indices, is_lower_hex_byte_pure,
    promote_dist_to_lfs_stage, try_build_cdn_pack_index, validate_lfs_object_size_pure,
    validate_lfs_oid_bytes_pure, validate_lfs_oid_hex_pure, validate_set_slug,
};
use ef_mtg_importer::{LfsAssetEntry, LfsAuditReport, sha256_hex};

static QA_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    fn new(label: &str) -> Self {
        let seq = QA_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-lfs-qa-{label}-{pid}-{seq}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create scoped temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn entry(path: &str, size_bytes: u64, oid: String, is_lfs: bool) -> CdnPackEntry {
    CdnPackEntry {
        relative_path: path.to_owned(),
        size_bytes,
        sha256_hex: oid,
        is_lfs,
    }
}

#[test]
fn lfs_manifest_oid_size_and_batch_ledger_bounds() {
    assert_eq!(PUBLISHER_CDN_PACK_SCHEMA_VERSION, CDN_PACK_SCHEMA_VERSION);
    assert_eq!(LFS_OID_HEX_LEN, 64);

    let good_oid = sha256_hex(b"penacony-card-art");
    assert_eq!(validate_lfs_oid_hex_pure(&good_oid), Ok(good_oid.as_str()));
    assert!(validate_lfs_oid_bytes_pure(good_oid.as_bytes()).is_ok());

    for bad_hex in *b"AFGg \n-" {
        assert!(!is_lower_hex_byte_pure(bad_hex));
    }
    assert_eq!(
        validate_lfs_oid_hex_pure(&good_oid[..63]),
        Err(LfsPointerBoundError::InvalidOidLength { actual_len: 63 })
    );
    let too_long = format!("{good_oid}0");
    assert_eq!(
        validate_lfs_oid_hex_pure(&too_long),
        Err(LfsPointerBoundError::InvalidOidLength { actual_len: 65 })
    );
    let upper = good_oid.to_ascii_uppercase();
    assert!(matches!(
        validate_lfs_oid_hex_pure(&upper),
        Err(LfsPointerBoundError::InvalidOidCharacter { .. })
    ));

    // Size ceiling clamping and exact boundary enforcement.
    assert_eq!(
        clamp_lfs_object_size_ceiling_pure(0),
        MIN_LFS_OBJECT_SIZE_BYTES
    );
    assert_eq!(
        clamp_lfs_object_size_ceiling_pure(u64::MAX),
        HARD_MAX_LFS_OBJECT_BYTES
    );
    assert_eq!(
        validate_lfs_object_size_pure(0, 1_024),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: 0,
            max_bytes: 1_024,
        })
    );
    assert_eq!(validate_lfs_object_size_pure(1_024, 1_024), Ok(1_024));
    assert_eq!(
        validate_lfs_object_size_pure(1_025, 1_024),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: 1_025,
            max_bytes: 1_024,
        })
    );
    assert_eq!(
        checked_accumulate_lfs_batch_bytes_pure(u64::MAX, 1, u64::MAX),
        None
    );

    // Atomic rollback on error inside LfsBatchByteLedger.
    let mut ledger = LfsBatchByteLedger::new(200);
    assert_eq!(ledger.record_object(&good_oid, 120, 500), Ok(120));
    assert_eq!(
        ledger.record_object(&good_oid, 100, 500),
        Err(LfsPointerBoundError::BatchByteBudgetExceeded {
            accumulated: 120,
            object_bytes: 100,
            max_batch_bytes: 200,
        })
    );
    assert_eq!(ledger.object_count, 1);
    assert_eq!(ledger.total_bytes, 120);

    // Count overflow fails atomically without mutating total_bytes.
    ledger.object_count = u32::MAX;
    assert_eq!(
        ledger.record_object(&good_oid, 10, 500),
        Err(LfsPointerBoundError::BatchObjectCountOverflow)
    );
    assert_eq!(ledger.total_bytes, 120);
}

#[test]
fn pack_index_sha256_determinism_and_zero_duplicate_delta() {
    let oid_a = sha256_hex(b"art-a");
    let oid_b = sha256_hex(b"art-b");
    let oid_c = sha256_hex(b"art-c");
    let oid_txt = sha256_hex(b"meta-json");

    let mk_audit = |entries: Vec<LfsAssetEntry>| LfsAuditReport {
        root_dir: "dist".to_owned(),
        total_files: entries.len(),
        lfs_tracked_files: entries.iter().filter(|e| e.tracked_by_lfs).count(),
        plain_text_files: entries.iter().filter(|e| !e.tracked_by_lfs).count(),
        total_lfs_bytes: entries
            .iter()
            .filter(|e| e.tracked_by_lfs)
            .map(|e| e.size_bytes)
            .sum(),
        untracked_large_binaries: Vec::new(),
        entries,
        passed: true,
        manifest_hash: 0,
    };

    // Permuted input order yields identical sorted CdnPackIndex and index_hash.
    let audit_1 = mk_audit(vec![
        LfsAssetEntry {
            relative_path: "b.png".to_owned(),
            size_bytes: 200,
            sha256_hex: oid_b.clone(),
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        },
        LfsAssetEntry {
            relative_path: "a.png".to_owned(),
            size_bytes: 100,
            sha256_hex: oid_a.clone(),
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        },
    ]);
    let mut reversed_entries = audit_1.entries.clone();
    reversed_entries.reverse();
    let audit_2 = mk_audit(reversed_entries);

    let idx_1 = build_cdn_pack_index(&audit_1, "set_alpha");
    let idx_2 = build_cdn_pack_index(&audit_2, "set_alpha");
    let idx_other_slug = build_cdn_pack_index(&audit_1, "set_beta");
    let checked_idx =
        try_build_cdn_pack_index(&audit_1, "set_alpha").expect("valid OIDs pass checked build");
    assert_eq!(checked_idx, idx_1);
    assert_eq!(idx_1, idx_2);
    assert_eq!(idx_1.total_bytes, 300);
    assert_eq!(idx_1.total_lfs_bytes, 300);
    assert_ne!(idx_1.index_hash, idx_other_slug.index_hash);

    // Checked pack-index builder rejects malformed, uppercase, and wrong-length OIDs.
    for bad_oid in [
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        format!("{}g", "0".repeat(63)),
        format!(" {} ", "0".repeat(62)),
    ] {
        let bad_audit = mk_audit(vec![LfsAssetEntry {
            relative_path: "bad.png".to_owned(),
            size_bytes: 100,
            sha256_hex: bad_oid,
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        }]);
        assert!(matches!(
            try_build_cdn_pack_index(&bad_audit, "set_alpha"),
            Err(LfsPublishError::InvalidOid { path, .. }) if path == "bad.png"
        ));
    }

    // OID appearing in BOTH a modified path and a newly added path counts once under changed_oids.
    let next = CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: "set_alpha".to_owned(),
        entries: vec![
            entry("a.png", 100, oid_a.clone(), true),
            entry("b.png", 350, oid_c.clone(), true),
            entry("b_copy.png", 350, oid_c.clone(), true),
            entry("a_copy.png", 100, oid_a.clone(), true),
            entry("meta.json", 40, oid_txt, false),
        ],
        total_bytes: 940,
        total_lfs_bytes: 900,
        index_hash: 0,
    };
    let delta = diff_pack_indices(&idx_1, &next);
    assert_eq!(delta.added_oids, Vec::<String>::new());
    assert_eq!(delta.changed_oids, vec![oid_c]);
    assert_eq!(delta.unchanged_oids, vec![oid_a]);
    assert_eq!(delta.bytes_to_upload, 350);
    assert!(delta.removed_paths.is_empty());

    // Removed paths report both LFS and non-LFS entries dropped from prev.
    let prev_with_txt = CdnPackIndex {
        entries: vec![
            entry("old.txt", 12, sha256_hex(b"old"), false),
            entry("old.png", 64, oid_b, true),
        ],
        ..idx_1
    };
    let delta_removed = diff_pack_indices(&prev_with_txt, &next);
    assert_eq!(
        delta_removed.removed_paths,
        vec!["old.png".to_owned(), "old.txt".to_owned()]
    );
}

#[test]
fn staging_promoter_validates_slug_paths_and_fails_closed() {
    for valid in ["set_01", "penacony-mythic", "a", "0_z"] {
        assert!(validate_set_slug(valid).is_ok());
    }
    for invalid in ["", "-bad", "BadCase", "has/slash", "has space", "bad..slug"] {
        assert!(matches!(
            validate_set_slug(invalid),
            Err(LfsPublishError::InvalidSetSlug { .. })
        ));
    }

    let tmp = ScopedTempDir::new("stage");
    let src = tmp.path().join("src");
    let stage = tmp.path().join("stage");
    fs::create_dir_all(&src).expect("create src");
    fs::write(src.join("big.bin"), vec![0x5a_u8; 2_048]).expect("write big binary");

    // Traversal in virtual_prefix fails closed without creating stage dir.
    let bad_prefix = PromoteConfig {
        source_dir: src.clone(),
        stage_root: stage.clone(),
        set_slug: "qa_set".to_owned(),
        virtual_prefix: "assets/../escape".to_owned(),
        max_non_lfs_bytes: 512,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&bad_prefix, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));
    assert!(!stage.exists());

    // Absolute virtual_prefix and source_dir == staged_dir are rejected.
    let abs_prefix = PromoteConfig {
        virtual_prefix: "/abs/prefix".to_owned(),
        ..bad_prefix.clone()
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&abs_prefix, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    let same_dir = PromoteConfig {
        source_dir: stage.join("qa_set"),
        stage_root: stage.clone(),
        set_slug: "qa_set".to_owned(),
        virtual_prefix: "assets/generated_cards/qa_set".to_owned(),
        max_non_lfs_bytes: 512,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&same_dir, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    // Untracked large binary fails closed before creating staged_dir.
    let audit_fail_cfg = PromoteConfig {
        source_dir: src.clone(),
        stage_root: stage.clone(),
        set_slug: "qa_set".to_owned(),
        virtual_prefix: "assets/generated_cards/qa_set".to_owned(),
        max_non_lfs_bytes: 512,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&audit_fail_cfg, ""),
        Err(LfsPublishError::AuditFailed { .. })
    ));
    assert!(!stage.join("qa_set").exists());

    // Tracking *.bin with LFS allows promotion and preserves exact bytes.
    let gitattrs = "assets/generated_cards/**/*.bin filter=lfs diff=lfs merge=lfs -text\n";
    let report = promote_dist_to_lfs_stage(&audit_fail_cfg, gitattrs).expect("promote succeeds");
    assert!(report.passed);
    assert_eq!(report.files_copied, 1);
    assert_eq!(report.lfs_tracked_files, 1);
    assert_eq!(report.total_lfs_bytes, 2_048);
    assert_eq!(
        sha256_hex(&fs::read(report.staged_dir.join("big.bin")).expect("read staged")),
        sha256_hex(&vec![0x5a_u8; 2_048])
    );
}

#[test]
fn upload_plan_is_argv_only_and_rejects_unsafe_git_refs() {
    let empty_delta = LfsDeltaPlan {
        added_oids: Vec::new(),
        changed_oids: Vec::new(),
        unchanged_oids: vec![sha256_hex(b"same")],
        removed_paths: Vec::new(),
        bytes_to_upload: 0,
    };
    let dry_plan = build_lfs_upload_plan(&empty_delta, "qa_set", "origin", "feat/qa-lfs")
        .expect("dry plan valid");
    assert!(dry_plan.dry_run_only);
    assert!(dry_plan.steps.iter().all(|s| s.program == "git"));
    assert!(
        dry_plan
            .steps
            .iter()
            .any(|s| s.args.iter().any(|a| a == "--dry-run"))
    );

    // Reject shell metacharacters, leading dashes, traversal, and invalid branch endings.
    for bad_remote in ["", "-origin", "origin;rm", "ori gin", "a..b"] {
        assert!(matches!(
            build_lfs_upload_plan(&empty_delta, "qa_set", bad_remote, "main"),
            Err(LfsPublishError::InvalidGitRef {
                field: "remote",
                ..
            })
        ));
    }
    for bad_branch in [
        "",
        "-main",
        "/lead",
        "trail/",
        "double//slash",
        "bad.",
        "bad.lock",
        "a..b",
        "bad branch",
    ] {
        assert!(matches!(
            build_lfs_upload_plan(&empty_delta, "qa_set", "origin", bad_branch),
            Err(LfsPublishError::InvalidGitRef {
                field: "branch",
                ..
            })
        ));
    }
}
