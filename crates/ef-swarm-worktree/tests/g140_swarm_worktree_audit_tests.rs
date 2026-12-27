use ef_swarm_worktree::cargo_union::resolve_cargo_toml_conflicts;
use ef_swarm_worktree::gc::{GcOptions, run_gc};
use ef_swarm_worktree::git::{
    ahead_behind, branch_exists, diff_name_only, is_ancestor, rev_parse_commit, validate_git_ref,
};
use ef_swarm_worktree::hygiene::{
    CleanRoomPolicy, MAX_POLICY_JSON_BYTES, scan_diff_added_lines, scan_files,
};
use ef_swarm_worktree::integrate::{IntegrateRequest, integrate_wave};
use ef_swarm_worktree::manifest::{LaneSpec, WaveSpec, validate_wave_spec};
use ef_swarm_worktree::status::{LaneStatus, WaveStatusReport, format_status_table};
use ef_swarm_worktree::{WorktreeError, showcase_worktree_orchestrator};
use std::path::{Path, PathBuf};
use std::process::Command;

struct AuditTempDir(PathBuf);

impl AuditTempDir {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ef-g140-wt-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create audit temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for AuditTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn init_mini_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).expect("create repo dir");
    for args in [
        &["init", "-b", "main"][..],
        &["config", "user.email", "audit@example.invalid"][..],
        &["config", "user.name", "Audit Bot"][..],
    ] {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .status()
            .expect("run git init step");
        assert!(status.success(), "git {args:?} failed");
    }
    std::fs::write(repo.join("README.md"), "seed\n").expect("write seed");
    for args in [
        &["add", "README.md"][..],
        &["commit", "-m", "chore: seed"][..],
    ] {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .status()
            .expect("run git commit step");
        assert!(status.success(), "git {args:?} failed");
    }
    repo
}

fn sample_lane(name: &str, branch: &str, path: &str) -> LaneSpec {
    LaneSpec {
        name: name.to_string(),
        branch: branch.to_string(),
        owned_paths: vec![path.to_string()],
        cargo_package: None,
        description: String::new(),
    }
}

#[test]
fn git_ref_validation_blocks_option_injection_and_bad_bytes() {
    for good in [
        "main",
        "HEAD",
        "HEAD~1",
        "feat/lane-alpha",
        "refs/heads/main",
        "v1.0.0",
    ] {
        assert!(
            validate_git_ref(good).is_ok(),
            "expected valid ref '{good}'"
        );
    }
    for bad in [
        "",
        "-B",
        "--force",
        "--output=/nope",
        "main..HEAD",
        "feat/a b",
        "feat/a\nb",
        "feat/a\tb",
        "feat/a\0b",
    ] {
        assert!(
            matches!(validate_git_ref(bad), Err(WorktreeError::Validation(_))),
            "expected rejection for '{bad:?}'"
        );
    }

    let tmp = AuditTempDir::new("git-ref");
    let repo = init_mini_repo(tmp.path());
    assert!(matches!(
        rev_parse_commit(&repo, "--verify"),
        Err(WorktreeError::Validation(_))
    ));
    assert!(matches!(
        ahead_behind(&repo, "--all", "HEAD"),
        Err(WorktreeError::Validation(_))
    ));
    assert!(matches!(
        is_ancestor(&repo, "-q", "HEAD"),
        Err(WorktreeError::Validation(_))
    ));
    assert!(matches!(
        branch_exists(&repo, "--all"),
        Err(WorktreeError::Validation(_))
    ));
    assert!(matches!(
        diff_name_only(&repo, "--output=/nope", "HEAD"),
        Err(WorktreeError::Validation(_))
    ));
}

#[test]
fn wave_spec_rejects_dot_lane_bad_refs_abs_paths_and_dotdot_primary_escape() {
    let tmp = AuditTempDir::new("wave-spec");
    let repo = init_mini_repo(tmp.path());
    let base = WaveSpec {
        wave_id: "wave-audit".to_string(),
        base_ref: "main".to_string(),
        worktree_root: tmp.path().join("wt"),
        target_dir_root: tmp.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![sample_lane("alpha", "feat/alpha", "crates/alpha/")],
    };
    assert!(validate_wave_spec(&base, &repo).is_ok());

    // Single-dot lane name must be rejected.
    let dot_lane = WaveSpec {
        lanes: vec![sample_lane(".", "feat/dot", "crates/dot/")],
        ..base.clone()
    };
    assert!(matches!(
        validate_wave_spec(&dot_lane, &repo),
        Err(WorktreeError::Validation(_))
    ));

    // Control characters in wave_id must be rejected.
    let ctrl_wave = WaveSpec {
        wave_id: "wave\nctrl".to_string(),
        ..base.clone()
    };
    assert!(matches!(
        validate_wave_spec(&ctrl_wave, &repo),
        Err(WorktreeError::Validation(_))
    ));

    // Option-like base_ref must be rejected.
    let bad_base = WaveSpec {
        base_ref: "--all".to_string(),
        ..base.clone()
    };
    assert!(matches!(
        validate_wave_spec(&bad_base, &repo),
        Err(WorktreeError::Validation(_))
    ));

    // Malformed branch names must be rejected.
    for bad_branch in [
        "/leading",
        "feat//double",
        "feat/lock.lock",
        "feat/@{u}",
        "feat/tab\tname",
        " feat/padded",
    ] {
        let spec = WaveSpec {
            lanes: vec![sample_lane("alpha", bad_branch, "crates/alpha/")],
            ..base.clone()
        };
        assert!(
            matches!(
                validate_wave_spec(&spec, &repo),
                Err(WorktreeError::Validation(_))
            ),
            "expected rejection for branch '{bad_branch:?}'"
        );
    }

    // Absolute, drive-prefixed, and NUL owned_paths must be rejected.
    for bad_owned in ["/etc/passwd", "\\windows\\sys", "C:\\temp", "crates/a\0b"] {
        let spec = WaveSpec {
            lanes: vec![sample_lane("alpha", "feat/alpha", bad_owned)],
            ..base.clone()
        };
        assert!(
            matches!(
                validate_wave_spec(&spec, &repo),
                Err(WorktreeError::Validation(_))
            ),
            "expected rejection for owned_path '{bad_owned:?}'"
        );
    }

    // Non-existent worktree_root traversing back into primary checkout must be rejected.
    let escaped_wt = repo.join("..").join("repo").join("nonexistent-wt-child");
    let nested_spec = WaveSpec {
        worktree_root: escaped_wt,
        ..base.clone()
    };
    assert!(matches!(
        validate_wave_spec(&nested_spec, &repo),
        Err(WorktreeError::Validation(_))
    ));

    // Non-existent target_dir_root traversing back into primary checkout must be rejected.
    let escaped_tgt = repo.join("..").join("repo").join("nonexistent-tgt-child");
    let nested_tgt_spec = WaveSpec {
        target_dir_root: escaped_tgt,
        ..base
    };
    assert!(matches!(
        validate_wave_spec(&nested_tgt_spec, &repo),
        Err(WorktreeError::Validation(_))
    ));
}

#[test]
fn cargo_union_rejects_out_of_order_markers_and_unsafe_member_entries() {
    let out_of_order_base = "\
[workspace]
members = [
<<<<<<< HEAD
    \"crates/a\",
=======
    \"crates/b\",
||||||| base
    \"crates/c\",
>>>>>>> feat
]
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(out_of_order_base),
        Err(WorktreeError::CargoMerge(_))
    ));

    let dup_sep = "\
[workspace]
members = [
<<<<<<< HEAD
    \"crates/a\",
=======
    \"crates/b\",
=======
    \"crates/c\",
>>>>>>> feat
]
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(dup_sep),
        Err(WorktreeError::CargoMerge(_))
    ));

    let empty_member = "\
[workspace]
members = [
<<<<<<< HEAD
    \"\",
=======
    \"crates/b\",
>>>>>>> feat
]
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(empty_member),
        Err(WorktreeError::CargoMerge(_))
    ));

    let backslash_member = "\
[workspace]
members = [
<<<<<<< HEAD
    \"crates\\a\",
=======
    \"crates/b\",
>>>>>>> feat
]
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(backslash_member),
        Err(WorktreeError::CargoMerge(_))
    ));

    let ctrl_member = "[workspace]\nmembers = [\n<<<<<<< HEAD\n    \"crates/a\x07\",\n=======\n    \"crates/b\",\n>>>>>>> feat\n]\n";
    assert!(matches!(
        resolve_cargo_toml_conflicts(ctrl_member),
        Err(WorktreeError::CargoMerge(_))
    ));
}

#[test]
fn hygiene_scan_blocks_path_traversal_oversized_policy_and_option_refs() {
    let tmp = AuditTempDir::new("hygiene");
    let repo = init_mini_repo(tmp.path());
    let mut policy = CleanRoomPolicy::default();
    policy.add_banned_token("FORBIDDEN_MARKER");

    std::fs::write(tmp.path().join("outside.rs"), "FORBIDDEN_MARKER\n").expect("write outside");

    for bad_rel in [
        "../outside.rs",
        "/etc/hosts",
        "C:\\windows\\foo.rs",
        "a\0b.rs",
    ] {
        let res = scan_files(&repo, &[bad_rel.to_string()], &policy);
        assert!(
            matches!(res, Err(WorktreeError::Validation(_))),
            "expected scan_files to reject '{bad_rel:?}'"
        );
    }

    #[cfg(unix)]
    {
        let link_path = repo.join("linked.rs");
        std::os::unix::fs::symlink(tmp.path().join("outside.rs"), &link_path)
            .expect("create symlink");
        let report = scan_files(&repo, &["linked.rs".to_string()], &policy)
            .expect("symlink should be skipped safely");
        assert_eq!(report.scanned_files, 0);
        assert_eq!(report.skipped_files, 1);
        assert!(report.passed);
    }

    let big_policy_path = tmp.path().join("oversized-policy.json");
    let big_payload = " ".repeat((MAX_POLICY_JSON_BYTES as usize) + 1);
    std::fs::write(&big_policy_path, big_payload).expect("write oversized policy");
    assert!(matches!(
        CleanRoomPolicy::load(&big_policy_path),
        Err(WorktreeError::Validation(_))
    ));

    assert!(matches!(
        scan_diff_added_lines(&repo, "--output=/nope", Some("HEAD"), &policy),
        Err(WorktreeError::Validation(_))
    ));
    assert!(matches!(
        scan_diff_added_lines(&repo, "HEAD", Some("--stat"), &policy),
        Err(WorktreeError::Validation(_))
    ));
}

#[test]
fn integrate_wave_rejects_option_injecting_branches() {
    let tmp = AuditTempDir::new("integrate-inject");
    let repo = init_mini_repo(tmp.path());

    let bad_target = IntegrateRequest {
        target_branch: "--force".to_string(),
        lane_branches: vec!["main".to_string()],
        hygiene_policy: CleanRoomPolicy::default(),
        fail_fast: true,
        rollback_on_hygiene_failure: true,
    };
    assert!(matches!(
        integrate_wave(&repo, &bad_target),
        Err(WorktreeError::Validation(_))
    ));

    let bad_lane = IntegrateRequest {
        target_branch: "main".to_string(),
        lane_branches: vec!["--allow-unrelated-histories".to_string()],
        hygiene_policy: CleanRoomPolicy::default(),
        fail_fast: true,
        rollback_on_hygiene_failure: true,
    };
    assert!(matches!(
        integrate_wave(&repo, &bad_lane),
        Err(WorktreeError::Validation(_))
    ));
}

#[test]
fn status_table_short_sha_handles_multibyte_utf8_without_panic() {
    let report = WaveStatusReport {
        wave_id: "w-utf8".to_string(),
        base_ref: "main".to_string(),
        base_commit: "\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}xyz"
            .to_string(),
        lanes: vec![LaneStatus {
            name: "alpha".to_string(),
            branch: "feat/alpha".to_string(),
            actual_branch: Some("feat/alpha".to_string()),
            worktree_path: PathBuf::from("wt/alpha"),
            exists: true,
            head_commit: Some("\u{20ac}\u{20ac}\u{20ac}\u{20ac}abcdef".to_string()),
            ahead: 0,
            behind: 0,
            dirty_files: vec![],
            untracked_files: vec![],
            committed_files: vec![],
            shared_edits: vec![],
            out_of_bounds_files: vec![],
        }],
        findings: vec![],
        clean: true,
    };
    let table = format_status_table(&report);
    assert!(table.contains("alpha"));
    assert!(table.contains("CLEAN"));
}

#[cfg(unix)]
#[test]
fn gc_skips_symlinked_orphan_target_directories() {
    let tmp = AuditTempDir::new("gc-symlink");
    let repo = init_mini_repo(tmp.path());
    let target_root = tmp.path().join("targets");
    let real_victim = tmp.path().join("real-victim");
    std::fs::create_dir_all(&target_root).expect("create target root");
    std::fs::create_dir_all(&real_victim).expect("create real victim");
    let victim_file = real_victim.join("keep.txt");
    std::fs::write(&victim_file, "do-not-delete").expect("write victim file");

    std::os::unix::fs::symlink(&real_victim, target_root.join("target-stale"))
        .expect("create target symlink");

    let report = run_gc(
        &repo,
        &GcOptions {
            base_ref: "main".to_string(),
            target_dir_root: Some(target_root),
            apply: true,
            force: false,
        },
    )
    .expect("run gc");

    assert!(report.orphan_targets.is_empty());
    assert!(victim_file.exists());
}

#[test]
fn showcase_cli_text_output_is_pure_ascii() {
    let showcase = showcase_worktree_orchestrator();
    let json = serde_json::to_string(&showcase).expect("serialize showcase");
    assert!(json.is_ascii());

    let out = Command::new(env!("CARGO_BIN_EXE_ef-worktree"))
        .args(["showcase"])
        .output()
        .expect("run ef-worktree showcase");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).expect("utf8 stdout");
    assert!(stdout.is_ascii(), "non-ASCII CLI output: {stdout:?}");
    assert!(stdout.contains("ef-worktree"));
}
