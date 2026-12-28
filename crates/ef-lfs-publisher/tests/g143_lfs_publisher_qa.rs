//! G143.43 QA suite for `ef-lfs-publisher`.
//!
//! Covers atomic `LfsBatchByteLedger` rejection on malformed OIDs and extreme
//! sizes, backslash/parent-dir traversal hardening in the staging promoter,
//! non-ASCII/control OID rejection in `try_build_cdn_pack_index`, and pure-ASCII
//! argv-only `git lfs` upload plans including removal-only staging.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use ef_lfs_publisher::{
    DEFAULT_MAX_LFS_BATCH_BYTES, DEFAULT_MAX_LFS_OBJECT_BYTES, HARD_MAX_LFS_OBJECT_BYTES,
    LfsBatchByteLedger, LfsDeltaPlan, LfsPointerBoundError, LfsPublishError, PromoteConfig,
    build_lfs_upload_plan, promote_dist_to_lfs_stage, try_build_cdn_pack_index,
};
use ef_mtg_importer::{LfsAssetEntry, LfsAuditReport, sha256_hex};

#[test]
fn lfs_batch_ledger_rejects_bad_oids_and_size_bounds_atomically() {
    let valid_oid = sha256_hex(b"g143-valid-lfs-object");
    let mut ledger = LfsBatchByteLedger::new(DEFAULT_MAX_LFS_BATCH_BYTES);

    assert_eq!(
        ledger.record_object(&valid_oid, DEFAULT_MAX_LFS_OBJECT_BYTES, u64::MAX),
        Ok(DEFAULT_MAX_LFS_OBJECT_BYTES)
    );
    assert_eq!(ledger.object_count, 1);

    // Non-ASCII and uppercase OIDs fail without mutating ledger state.
    let non_ascii_oid = format!("{}e", "0".repeat(62)) + "\u{00e9}";
    assert!(matches!(
        ledger.record_object(&non_ascii_oid, 16, DEFAULT_MAX_LFS_OBJECT_BYTES),
        Err(LfsPointerBoundError::InvalidOidLength { .. })
    ));
    let upper_oid = valid_oid.to_ascii_uppercase();
    assert!(matches!(
        ledger.record_object(&upper_oid, 16, DEFAULT_MAX_LFS_OBJECT_BYTES),
        Err(LfsPointerBoundError::InvalidOidCharacter { .. })
    ));
    assert_eq!(
        ledger.record_object(&valid_oid, 0, u64::MAX),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: 0,
            max_bytes: HARD_MAX_LFS_OBJECT_BYTES,
        })
    );
    assert_eq!(
        ledger.record_object(&valid_oid, HARD_MAX_LFS_OBJECT_BYTES + 1, u64::MAX),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: HARD_MAX_LFS_OBJECT_BYTES + 1,
            max_bytes: HARD_MAX_LFS_OBJECT_BYTES,
        })
    );
    assert_eq!(ledger.object_count, 1);
    assert_eq!(ledger.total_bytes, DEFAULT_MAX_LFS_OBJECT_BYTES);
}

#[test]
fn upload_plan_stages_removals_blocks_metacharacters_and_stays_ascii() {
    let removal_only = LfsDeltaPlan {
        added_oids: Vec::new(),
        changed_oids: Vec::new(),
        unchanged_oids: Vec::new(),
        removed_paths: vec!["assets/generated_cards/qa_set/old.png".to_owned()],
        bytes_to_upload: 0,
    };
    let rem_plan = build_lfs_upload_plan(&removal_only, "qa_set", "origin", "main")
        .expect("removal-only plan valid");
    assert!(rem_plan.dry_run_only);
    assert!(
        rem_plan
            .steps
            .iter()
            .any(|s| s.args.first().map(String::as_str) == Some("add"))
    );
    assert!(rem_plan.steps.iter().all(|s| {
        s.program == "git" && s.description.is_ascii() && s.args.iter().all(|arg| arg.is_ascii())
    }));

    let with_upload = LfsDeltaPlan {
        added_oids: vec![sha256_hex(b"new-art")],
        changed_oids: Vec::new(),
        unchanged_oids: Vec::new(),
        removed_paths: Vec::new(),
        bytes_to_upload: 4_096,
    };
    let up_plan = build_lfs_upload_plan(&with_upload, "qa_set", "origin", "release/v1")
        .expect("upload plan valid");
    assert!(!up_plan.dry_run_only);
    assert_eq!(up_plan.bytes_to_upload, 4_096);
    assert!(up_plan.steps.iter().any(|s| {
        s.args.first().map(String::as_str) == Some("lfs")
            && s.args.get(1).map(String::as_str) == Some("push")
            && !s.args.iter().any(|a| a == "--dry-run")
    }));

    for bad_token in [
        "origin$x",
        "origin`id`",
        "origin|cat",
        "origin&bg",
        "origin>out",
        "origin<in",
        "origin\nline",
    ] {
        let r_err = build_lfs_upload_plan(&removal_only, "qa_set", bad_token, "main")
            .expect_err("bad remote");
        assert!(matches!(
            r_err,
            LfsPublishError::InvalidGitRef {
                field: "remote",
                ..
            }
        ));
        assert!(r_err.to_string().is_ascii());

        let b_err = build_lfs_upload_plan(&removal_only, "qa_set", "origin", bad_token)
            .expect_err("bad branch");
        assert!(matches!(
            b_err,
            LfsPublishError::InvalidGitRef {
                field: "branch",
                ..
            }
        ));
        assert!(b_err.to_string().is_ascii());
    }
}

#[test]
fn promoter_and_pack_index_reject_traversal_and_control_oids() {
    let bad_source = PromoteConfig {
        source_dir: PathBuf::from("dist/../secret"),
        stage_root: PathBuf::from("stage"),
        set_slug: "qa_set".to_owned(),
        virtual_prefix: "assets/generated_cards/qa_set".to_owned(),
        max_non_lfs_bytes: 512,
    };
    let src_err = promote_dist_to_lfs_stage(&bad_source, "").expect_err("source traversal");
    assert!(matches!(src_err, LfsPublishError::InvalidPath { .. }));
    assert!(src_err.to_string().is_ascii());

    let bad_stage = PromoteConfig {
        source_dir: PathBuf::from("dist/qa_set"),
        stage_root: PathBuf::from("stage/../escape"),
        ..bad_source.clone()
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&bad_stage, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    for bad_prefix in [r"assets\..\escape", r"\abs\prefix"] {
        let cfg = PromoteConfig {
            source_dir: PathBuf::from("dist/qa_set"),
            stage_root: PathBuf::from("stage"),
            virtual_prefix: bad_prefix.to_owned(),
            ..bad_source.clone()
        };
        let err = promote_dist_to_lfs_stage(&cfg, "").expect_err("bad backslash prefix");
        assert!(matches!(err, LfsPublishError::InvalidPath { .. }));
        assert!(err.to_string().is_ascii());
    }

    let bad_audit = LfsAuditReport {
        root_dir: "dist".to_owned(),
        total_files: 1,
        lfs_tracked_files: 1,
        plain_text_files: 0,
        total_lfs_bytes: 16,
        untracked_large_binaries: Vec::new(),
        entries: vec![LfsAssetEntry {
            relative_path: "card.png".to_owned(),
            size_bytes: 16,
            sha256_hex: format!("{}\n", "a".repeat(63)),
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        }],
        passed: true,
        manifest_hash: 0,
    };
    let oid_err = try_build_cdn_pack_index(&bad_audit, "qa_set").expect_err("control oid");
    assert!(matches!(oid_err, LfsPublishError::InvalidOid { .. }));
    assert!(oid_err.to_string().is_ascii());
}
