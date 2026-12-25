use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ef_card_assets::{
    encode_rgba_png, generate_card_slab_glb, penacony_mythic_asset_inputs, render_card_svg,
};
use ef_lfs_publisher::{
    CDN_PACK_SCHEMA_VERSION, CdnPackEntry, CdnPackIndex, LfsDeltaPlan, LfsPublishError,
    LfsUploadPlan, PromoteConfig, PromotionReport, build_cdn_pack_index, build_lfs_upload_plan,
    diff_pack_indices, promote_dist_to_lfs_stage,
};
use ef_mtg_importer::sha256_hex;

const REPO_GITATTRIBUTES: &str = include_str!("../../../.gitattributes");
const MAX_NON_LFS_BYTES: u64 = 100 * 1024;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-lfs-pub-{label}-{pid}-{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_sample_card_assets(dir: &Path) {
    fs::create_dir_all(dir.join("cards")).expect("create cards dir");
    fs::create_dir_all(dir.join("meshes")).expect("create meshes dir");
    fs::create_dir_all(dir.join("sidecars")).expect("create sidecars dir");

    let sample = penacony_mythic_asset_inputs()
        .into_iter()
        .next()
        .expect("at least one mythic sample input");
    let rgba = vec![0x44u8; 4 * 4 * 4];
    let png = encode_rgba_png(4, 4, &rgba).expect("encode png");
    let glb = generate_card_slab_glb(&sample);
    let svg = render_card_svg(&sample);

    fs::write(dir.join("cards/tst-001.png"), png).expect("write png");
    fs::write(dir.join("meshes/tst-001.glb"), glb).expect("write glb");
    fs::write(dir.join("cards/tst-001.svg"), svg).expect("write svg");
    fs::write(
        dir.join("sidecars/tst-001.json"),
        r#"{"card_id":"tst-001","set":"demo"}"#,
    )
    .expect("write json");
}

#[test]
fn promote_dist_stages_verified_generated_card_assets() {
    let temp = TempDir::new("promote-ok");
    let source_dir = temp.path().join("dist/card_assets/penacony-demo");
    let stage_root = temp.path().join("assets/generated_cards");
    write_sample_card_assets(&source_dir);

    let cfg = PromoteConfig {
        source_dir,
        stage_root: stage_root.clone(),
        set_slug: "penacony-demo".to_owned(),
        virtual_prefix: "assets/generated_cards/penacony-demo".to_owned(),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };

    let report = promote_dist_to_lfs_stage(&cfg, REPO_GITATTRIBUTES).expect("promotion succeeds");
    assert!(report.passed);
    assert_eq!(report.set_slug, "penacony-demo");
    assert_eq!(report.files_copied, 4);
    assert_eq!(report.lfs_tracked_files, 2);
    assert_eq!(report.plain_text_files, 2);
    assert!(report.total_lfs_bytes > 0);
    assert_eq!(report.staged_dir, stage_root.join("penacony-demo"));
    assert!(report.staged_dir.join("cards/tst-001.png").is_file());
    assert!(report.staged_dir.join("meshes/tst-001.glb").is_file());
    assert!(report.staged_dir.join("cards/tst-001.svg").is_file());
    assert!(report.staged_dir.join("sidecars/tst-001.json").is_file());

    let encoded = serde_json::to_string(&report).expect("serialize PromotionReport");
    let decoded: PromotionReport =
        serde_json::from_str(&encoded).expect("deserialize PromotionReport");
    assert_eq!(report, decoded);
}

#[test]
fn promote_dist_fails_closed_on_untracked_large_bin_without_touching_destination() {
    let temp = TempDir::new("fail-closed");
    let source_dir = temp.path().join("dist/card_assets/bad_set");
    let stage_root = temp.path().join("assets/generated_cards");
    fs::create_dir_all(&source_dir).expect("create source dir");

    let oversized = vec![0xABu8; 102 * 1024];
    fs::write(source_dir.join("rogue.bin"), oversized).expect("write oversized bin");

    // Deliberately omit `.bin` LFS rule so the auditor must fail closed.
    let incomplete_rules = "assets/generated_cards/**/*.png filter=lfs diff=lfs merge=lfs -text\n";
    let cfg = PromoteConfig {
        source_dir,
        stage_root: stage_root.clone(),
        set_slug: "bad_set".to_owned(),
        virtual_prefix: "assets/generated_cards/bad_set".to_owned(),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };

    let err = promote_dist_to_lfs_stage(&cfg, incomplete_rules).expect_err("must fail closed");
    match err {
        LfsPublishError::AuditFailed {
            set_slug,
            untracked_files,
        } => {
            assert_eq!(set_slug, "bad_set");
            assert_eq!(
                untracked_files,
                vec!["assets/generated_cards/bad_set/rogue.bin".to_owned()]
            );
        }
        other => panic!("expected AuditFailed, got {other:?}"),
    }

    assert!(!stage_root.join("bad_set").exists());
    assert!(!stage_root.exists());
}

#[test]
fn promote_dist_rejects_bad_slugs_and_path_traversal() {
    let temp = TempDir::new("bad-paths");
    let source_dir = temp.path().join("src");
    let stage_root = temp.path().join("stage");
    fs::create_dir_all(&source_dir).expect("create src");

    for bad_slug in ["", "Upper", "has space", "../escape", "a/b", "-flag", "x;y"] {
        let cfg = PromoteConfig {
            source_dir: source_dir.clone(),
            stage_root: stage_root.clone(),
            set_slug: bad_slug.to_owned(),
            virtual_prefix: "assets/generated_cards/ok".to_owned(),
            max_non_lfs_bytes: MAX_NON_LFS_BYTES,
        };
        let err =
            promote_dist_to_lfs_stage(&cfg, REPO_GITATTRIBUTES).expect_err("bad slug must fail");
        assert!(matches!(err, LfsPublishError::InvalidSetSlug { .. }));
    }

    let traversal_source = PromoteConfig {
        source_dir: temp.path().join("src/../src"),
        stage_root: stage_root.clone(),
        set_slug: "valid_set".to_owned(),
        virtual_prefix: "assets/generated_cards/valid_set".to_owned(),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&traversal_source, REPO_GITATTRIBUTES),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    let traversal_prefix = PromoteConfig {
        source_dir,
        stage_root,
        set_slug: "valid_set".to_owned(),
        virtual_prefix: "assets/../secrets".to_owned(),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&traversal_prefix, REPO_GITATTRIBUTES),
        Err(LfsPublishError::InvalidPath { .. })
    ));
}

#[test]
fn delta_plan_skips_unchanged_detects_modified_deduplicates_copies_and_lists_removed() {
    let oid_keep = sha256_hex(b"keep-bytes");
    let oid_old = sha256_hex(b"old-bytes");
    let oid_mod = sha256_hex(b"mod-bytes");
    let oid_new = sha256_hex(b"new-bytes");
    let oid_rm = sha256_hex(b"rm-bytes");

    let prev = CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: "core-01".to_owned(),
        entries: vec![
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/keep.png".to_owned(),
                size_bytes: 100,
                sha256_hex: oid_keep.clone(),
                is_lfs: true,
            },
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/mod.png".to_owned(),
                size_bytes: 200,
                sha256_hex: oid_old,
                is_lfs: true,
            },
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/removed.glb".to_owned(),
                size_bytes: 300,
                sha256_hex: oid_rm,
                is_lfs: true,
            },
        ],
        total_bytes: 600,
        total_lfs_bytes: 600,
        index_hash: 1,
    };

    // Re-running identical index emits zero uploads.
    let noop_delta = diff_pack_indices(&prev, &prev);
    assert!(noop_delta.added_oids.is_empty());
    assert!(noop_delta.changed_oids.is_empty());
    assert_eq!(noop_delta.unchanged_oids.len(), 3);
    assert!(noop_delta.removed_paths.is_empty());
    assert_eq!(noop_delta.bytes_to_upload, 0);

    let next = CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: "core-01".to_owned(),
        entries: vec![
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/keep.png".to_owned(),
                size_bytes: 100,
                sha256_hex: oid_keep.clone(),
                is_lfs: true,
            },
            // Renamed/duplicated copy of an existing OID must NOT trigger upload.
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/keep_copy.png".to_owned(),
                size_bytes: 100,
                sha256_hex: oid_keep.clone(),
                is_lfs: true,
            },
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/mod.png".to_owned(),
                size_bytes: 250,
                sha256_hex: oid_mod.clone(),
                is_lfs: true,
            },
            // Two new files sharing the exact same OID count once.
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/new_a.png".to_owned(),
                size_bytes: 400,
                sha256_hex: oid_new.clone(),
                is_lfs: true,
            },
            CdnPackEntry {
                relative_path: "assets/generated_cards/core-01/new_b.png".to_owned(),
                size_bytes: 400,
                sha256_hex: oid_new.clone(),
                is_lfs: true,
            },
        ],
        total_bytes: 1250,
        total_lfs_bytes: 1250,
        index_hash: 2,
    };

    let delta = diff_pack_indices(&prev, &next);
    assert_eq!(delta.unchanged_oids, vec![oid_keep]);
    assert_eq!(delta.changed_oids, vec![oid_mod]);
    assert_eq!(delta.added_oids, vec![oid_new]);
    assert_eq!(
        delta.removed_paths,
        vec!["assets/generated_cards/core-01/removed.glb".to_owned()]
    );
    assert_eq!(delta.bytes_to_upload, 250 + 400);

    let json = serde_json::to_string(&delta).expect("serialize delta");
    let decoded: LfsDeltaPlan = serde_json::from_str(&json).expect("deserialize delta");
    assert_eq!(delta, decoded);
}

#[test]
fn build_pack_index_and_round_trip_serde() {
    let temp = TempDir::new("pack-index");
    let source_dir = temp.path().join("dist/card_assets/set_a");
    let stage_root = temp.path().join("assets/generated_cards");
    write_sample_card_assets(&source_dir);

    let cfg = PromoteConfig {
        source_dir,
        stage_root,
        set_slug: "set_a".to_owned(),
        virtual_prefix: "assets/generated_cards/set_a".to_owned(),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };
    let report = promote_dist_to_lfs_stage(&cfg, REPO_GITATTRIBUTES).expect("promote");
    let idx1 = build_cdn_pack_index(&report.audit_report, "set_a");
    let idx2 = build_cdn_pack_index(&report.audit_report, "set_a");

    assert_eq!(idx1, idx2);
    assert_eq!(idx1.schema_version, CDN_PACK_SCHEMA_VERSION);
    assert_eq!(idx1.entries.len(), 4);
    assert_eq!(idx1.total_lfs_bytes, report.total_lfs_bytes);
    assert!(idx1.total_bytes >= idx1.total_lfs_bytes);

    let json = serde_json::to_string_pretty(&idx1).expect("serialize CdnPackIndex");
    let round_tripped: CdnPackIndex = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(idx1, round_tripped);
}

#[test]
fn upload_plan_emits_argv_only_commands_and_rejects_injection() {
    let delta = LfsDeltaPlan {
        added_oids: vec!["a".repeat(64)],
        changed_oids: vec!["b".repeat(64)],
        unchanged_oids: vec!["c".repeat(64)],
        removed_paths: Vec::new(),
        bytes_to_upload: 1024,
    };

    let plan = build_lfs_upload_plan(&delta, "penacony-01", "origin", "assets/penacony-01")
        .expect("valid plan");
    assert_eq!(plan.set_slug, "penacony-01");
    assert_eq!(plan.remote_name, "origin");
    assert_eq!(plan.branch_name, "assets/penacony-01");
    assert!(!plan.dry_run_only);
    assert_eq!(plan.bytes_to_upload, 1024);
    assert!(plan.steps.iter().all(|step| step.program == "git"));
    assert!(plan.steps.iter().any(|step| {
        step.args
            .starts_with(&["lfs".to_owned(), "ls-files".to_owned()])
    }));
    assert!(
        plan.steps
            .iter()
            .any(|step| step.args == vec!["lfs".to_owned(), "track".to_owned()])
    );
    assert!(plan.steps.iter().any(|step| step.args
        == vec![
            "add".to_owned(),
            "--".to_owned(),
            "assets/generated_cards/penacony-01".to_owned(),
        ]));
    assert!(plan.steps.iter().any(|step| {
        step.args
            == vec![
                "lfs".to_owned(),
                "push".to_owned(),
                "--dry-run".to_owned(),
                "origin".to_owned(),
                "assets/penacony-01".to_owned(),
            ]
    }));
    assert!(plan.steps.iter().any(|step| {
        step.args
            == vec![
                "lfs".to_owned(),
                "push".to_owned(),
                "origin".to_owned(),
                "assets/penacony-01".to_owned(),
            ]
    }));

    let json = serde_json::to_string(&plan).expect("serialize plan");
    let decoded: LfsUploadPlan = serde_json::from_str(&json).expect("deserialize plan");
    assert_eq!(plan, decoded);

    // No pending uploads -> dry-run-only plan without live `lfs push`.
    let empty_delta = LfsDeltaPlan {
        added_oids: Vec::new(),
        changed_oids: Vec::new(),
        unchanged_oids: vec!["c".repeat(64)],
        removed_paths: Vec::new(),
        bytes_to_upload: 0,
    };
    let dry_plan = build_lfs_upload_plan(&empty_delta, "penacony-01", "origin", "main")
        .expect("empty delta plan");
    assert!(dry_plan.dry_run_only);
    assert!(
        !dry_plan
            .steps
            .iter()
            .any(|step| { step.args == vec!["lfs", "push", "origin", "main"] })
    );

    // Reject shell metachars, whitespace, control chars, flag prefixes, and ref traversal.
    for bad in [
        "",
        "origin;rm -rf /",
        "origin && whoami",
        "origin|cat",
        "$(id)",
        "`id`",
        "has space",
        "has\nnewline",
        "-upload-pack=sh",
        "origin..evil",
        "bad:ref",
    ] {
        assert!(
            matches!(
                build_lfs_upload_plan(&delta, "penacony-01", bad, "main"),
                Err(LfsPublishError::InvalidGitRef {
                    field: "remote",
                    ..
                })
            ),
            "expected remote `{bad}` to be rejected"
        );
        assert!(
            matches!(
                build_lfs_upload_plan(&delta, "penacony-01", "origin", bad),
                Err(LfsPublishError::InvalidGitRef {
                    field: "branch",
                    ..
                })
            ),
            "expected branch `{bad}` to be rejected"
        );
    }

    for bad_branch in ["/leading", "trailing/", "double//slash", "bad.lock", "bad."] {
        assert!(matches!(
            build_lfs_upload_plan(&delta, "penacony-01", "origin", bad_branch),
            Err(LfsPublishError::InvalidGitRef {
                field: "branch",
                ..
            })
        ));
    }
}
