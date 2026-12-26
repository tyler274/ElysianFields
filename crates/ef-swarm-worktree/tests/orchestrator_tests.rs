#![forbid(unsafe_code)]

use ef_swarm_worktree::{
    CleanRoomPolicy, CleanRoomRule, GcOptions, IntegrateRequest, LaneMergeStatus, LaneSpec,
    MANIFEST_FILENAME, OwnershipFindingKind, WaveManifest, WaveSpec, WorktreeError,
    audit_wave_status, dir_size_bytes, format_status_table, integrate_wave, is_forbidden_path,
    normalize_repo_path, parse_worktree_porcelain, path_matches_pattern, patterns_overlap,
    resolve_cargo_toml_conflicts, run_gc, scan_diff_added_lines, scan_files, scan_text,
    showcase_worktree_orchestrator, spawn_wave, validate_wave_spec,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempSandbox {
    root: PathBuf,
}

impl TempSandbox {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("ef-swarm-wt-{label}-{pid}-{id}"));
        if root.exists() {
            let _ = std::fs::remove_dir_all(&root);
        }
        std::fs::create_dir_all(&root).expect("create temp sandbox");
        Self { root }
    }

    fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempSandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn git_cmd(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed in {:?}:\nstdout: {}\nstderr: {}",
        args,
        cwd,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_test_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).expect("create repo dir");
    git_cmd(&repo, &["init", "-b", "main"]);
    git_cmd(&repo, &["config", "user.name", "Test Agent"]);
    git_cmd(&repo, &["config", "user.email", "test@example.invalid"]);
    git_cmd(&repo, &["config", "merge.conflictStyle", "diff3"]);
    std::fs::write(
        repo.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n]\n",
    )
    .expect("write Cargo.toml");
    std::fs::create_dir_all(repo.join("crates/core/src")).expect("create core crate");
    std::fs::write(
        repo.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .expect("write core Cargo.toml");
    std::fs::write(repo.join("crates/core/src/lib.rs"), "pub fn base() {}\n")
        .expect("write core lib.rs");
    std::fs::create_dir_all(repo.join("assets/rules")).expect("create assets/rules");
    std::fs::write(repo.join("assets/rules/sample.txt"), "rules placeholder\n")
        .expect("write rules file");
    git_cmd(&repo, &["add", "."]);
    git_cmd(&repo, &["commit", "-m", "chore: initial repo"]);
    repo
}

fn make_lane(name: &str, branch: &str, path: &str) -> LaneSpec {
    LaneSpec {
        name: name.to_string(),
        branch: branch.to_string(),
        owned_paths: vec![path.to_string()],
        cargo_package: Some(name.to_string()),
        description: format!("lane {name}"),
    }
}

fn commit_file(dir: &Path, rel: &str, content: &str, msg: &str) {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    std::fs::write(&full, content).expect("write file");
    git_cmd(dir, &["add", rel]);
    git_cmd(dir, &["commit", "-m", msg]);
}

#[test]
fn normalize_and_match_repo_paths() {
    assert_eq!(normalize_repo_path("./crates//alpha/"), "crates/alpha/");
    assert_eq!(normalize_repo_path("crates\\beta\\src"), "crates/beta/src");
    assert!(path_matches_pattern(
        "crates/alpha/src/lib.rs",
        "crates/alpha/"
    ));
    assert!(path_matches_pattern("crates/alpha", "crates/alpha/"));
    assert!(!path_matches_pattern(
        "crates/alpha-two/lib.rs",
        "crates/alpha/"
    ));
    assert!(path_matches_pattern("docs/notes/a.md", "docs/*.md"));
    assert!(is_forbidden_path(
        "assets/rules/manual.txt",
        &["assets/rules/".to_string()]
    ));
}

#[test]
fn patterns_overlap_detects_exact_prefix_and_glob() {
    assert!(patterns_overlap("crates/a/", "crates/a/src/lib.rs"));
    assert!(patterns_overlap("crates/a/src", "crates/a/"));
    assert!(patterns_overlap("crates/a/lib.rs", "crates/a/lib.rs"));
    assert!(patterns_overlap("crates/a/*.rs", "crates/a/src/main.rs"));
    assert!(!patterns_overlap("crates/alpha/", "crates/alpha-extra/"));
    assert!(!patterns_overlap("crates/alpha/", "crates/beta/"));
}

#[test]
fn spawn_six_parallel_lanes_cleanly() {
    let sb = TempSandbox::new("spawn6");
    let repo = init_test_repo(sb.path());
    let wt_root = sb.path().join("worktrees");
    let tgt_root = sb.path().join("targets");

    let lanes: Vec<LaneSpec> = (1..=6)
        .map(|n| {
            make_lane(
                &format!("lane-{n}"),
                &format!("feat/lane-{n}"),
                &format!("crates/lane-{n}/"),
            )
        })
        .collect();

    let spec = WaveSpec {
        wave_id: "wave-6".to_string(),
        base_ref: "main".to_string(),
        worktree_root: wt_root.clone(),
        target_dir_root: tgt_root.clone(),
        shared_additive_paths: vec!["Cargo.toml".to_string()],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes,
    };

    let manifest = spawn_wave(&repo, &spec).expect("spawn 6 lanes");
    assert_eq!(manifest.lanes.len(), 6);
    assert!(wt_root.join(MANIFEST_FILENAME).is_file());

    let loaded = WaveManifest::load(&wt_root.join(MANIFEST_FILENAME)).expect("reload manifest");
    assert_eq!(loaded, manifest);

    for lane in &manifest.lanes {
        assert!(lane.worktree_path.is_dir());
        assert!(lane.cargo_target_dir.is_dir());
        assert!(lane.worktree_path.join("Cargo.toml").is_file());
        let branch = git_cmd(&lane.worktree_path, &["branch", "--show-current"]);
        assert_eq!(branch, lane.branch);
    }

    let status = audit_wave_status(&repo, &manifest).expect("status audit");
    assert!(status.clean);
    assert_eq!(status.lanes.len(), 6);
}

#[test]
fn reject_overlapping_owned_paths_before_touching_git() {
    let sb = TempSandbox::new("overlap");
    let repo = init_test_repo(sb.path());
    let wt_root = sb.path().join("worktrees");
    let tgt_root = sb.path().join("targets");

    let spec = WaveSpec {
        wave_id: "wave-bad".to_string(),
        base_ref: "main".to_string(),
        worktree_root: wt_root.clone(),
        target_dir_root: tgt_root,
        shared_additive_paths: vec![],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![
            make_lane("a", "feat/a", "crates/shared/"),
            make_lane("b", "feat/b", "crates/shared/src/lib.rs"),
        ],
    };

    let err = spawn_wave(&repo, &spec).expect_err("must reject overlap");
    assert!(matches!(err, WorktreeError::OwnershipOverlap { .. }));
    assert!(
        !wt_root.exists(),
        "must not create worktrees on invalid plan"
    );
}

#[test]
fn reject_forbidden_path_in_lane_spec() {
    let sb = TempSandbox::new("forbidden");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-forbid".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![make_lane("bad", "feat/bad", "assets/rules/sample.txt")],
    };
    let err = validate_wave_spec(&spec, &repo).expect_err("must block forbidden path");
    assert!(matches!(err, WorktreeError::ForbiddenPath { .. }));
}

#[test]
fn reject_worktree_root_inside_primary_checkout() {
    let sb = TempSandbox::new("inside-primary");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-inside".to_string(),
        base_ref: "main".to_string(),
        worktree_root: repo.join("nested-wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec![],
        lanes: vec![make_lane("a", "feat/a", "crates/a/")],
    };
    let err = validate_wave_spec(&spec, &repo).expect_err("must reject nested worktree_root");
    assert!(matches!(err, WorktreeError::Validation(_)));
}

#[test]
fn reject_duplicate_lane_name_and_branch_and_traversal() {
    let sb = TempSandbox::new("dups");
    let repo = init_test_repo(sb.path());

    let dup_name = WaveSpec {
        wave_id: "w".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec![],
        lanes: vec![
            make_lane("same", "feat/1", "crates/1/"),
            make_lane("same", "feat/2", "crates/2/"),
        ],
    };
    assert!(matches!(
        validate_wave_spec(&dup_name, &repo),
        Err(WorktreeError::Validation(_))
    ));

    let dup_branch = WaveSpec {
        lanes: vec![
            make_lane("one", "feat/same", "crates/1/"),
            make_lane("two", "feat/same", "crates/2/"),
        ],
        ..dup_name.clone()
    };
    assert!(matches!(
        validate_wave_spec(&dup_branch, &repo),
        Err(WorktreeError::Validation(_))
    ));

    let traversal = WaveSpec {
        lanes: vec![make_lane("one", "feat/1", "../escape/")],
        ..dup_name
    };
    assert!(matches!(
        validate_wave_spec(&traversal, &repo),
        Err(WorktreeError::Validation(_))
    ));
}

#[test]
fn reject_empty_lanes_and_empty_owned_paths() {
    let sb = TempSandbox::new("empty");
    let repo = init_test_repo(sb.path());
    let empty_wave = WaveSpec {
        wave_id: "w".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec![],
        lanes: vec![],
    };
    assert!(validate_wave_spec(&empty_wave, &repo).is_err());

    let empty_owned = WaveSpec {
        lanes: vec![LaneSpec {
            name: "a".to_string(),
            branch: "feat/a".to_string(),
            owned_paths: vec![],
            cargo_package: None,
            description: String::new(),
        }],
        ..empty_wave
    };
    assert!(validate_wave_spec(&empty_owned, &repo).is_err());
}

#[test]
fn parse_worktree_porcelain_handles_flags() {
    let sample = "\
worktree /workspace/repo
HEAD 1111111111111111111111111111111111111111
branch refs/heads/main

worktree /workspace/wt-detached
HEAD 2222222222222222222222222222222222222222
detached
locked reason

worktree /workspace/wt-gone
HEAD 3333333333333333333333333333333333333333
branch refs/heads/feat/gone
prunable gitdir file points to non-existent location
";
    let entries = parse_worktree_porcelain(sample);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].branch.as_deref(), Some("main"));
    assert!(entries[1].detached);
    assert_eq!(entries[1].locked_reason.as_deref(), Some("reason"));
    assert!(entries[2].prunable_reason.is_some());
    assert_eq!(entries[2].branch.as_deref(), Some("feat/gone"));
}

#[test]
fn status_detects_out_of_bounds_edit_and_cross_lane_collision() {
    let sb = TempSandbox::new("status-oob");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-audit".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec!["Cargo.toml".to_string()],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![
            make_lane("alpha", "feat/alpha", "crates/alpha/"),
            make_lane("beta", "feat/beta", "crates/beta/"),
        ],
    };
    let manifest = spawn_wave(&repo, &spec).expect("spawn");
    let alpha_wt = &manifest.lanes[0].worktree_path;
    let beta_wt = &manifest.lanes[1].worktree_path;

    // Alpha makes a valid edit inside owned path AND a colliding out-of-bounds edit.
    commit_file(
        alpha_wt,
        "crates/alpha/src/lib.rs",
        "pub fn a() {}\n",
        "feat: alpha",
    );
    std::fs::write(
        alpha_wt.join("crates/core/src/lib.rs"),
        "pub fn edited_a() {}\n",
    )
    .expect("dirty oob");
    // Shared additive edit should NOT be flagged as collision.
    std::fs::write(
        alpha_wt.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n    \"crates/alpha\",\n]\n",
    )
    .expect("alpha Cargo.toml");

    // Beta touches the SAME unshared file in crates/core.
    std::fs::write(
        beta_wt.join("crates/core/src/lib.rs"),
        "pub fn edited_b() {}\n",
    )
    .expect("beta oob");
    std::fs::write(
        beta_wt.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n    \"crates/beta\",\n]\n",
    )
    .expect("beta Cargo.toml");

    let report = audit_wave_status(&repo, &manifest).expect("audit");
    assert!(!report.clean);
    assert!(report.findings.iter().any(|f| {
        f.kind == OwnershipFindingKind::OutOfBoundsEdit
            && f.path == "crates/core/src/lib.rs"
            && f.lanes == vec!["alpha"]
    }));
    assert!(report.findings.iter().any(|f| {
        f.kind == OwnershipFindingKind::CrossLaneCollision
            && f.path == "crates/core/src/lib.rs"
            && f.lanes.len() == 2
    }));
    assert!(!report.findings.iter().any(|f| f.path == "Cargo.toml"));
    assert_eq!(report.lanes[0].shared_edits, vec!["Cargo.toml"]);
    assert_eq!(report.lanes[0].ahead, 1);

    let table = format_status_table(&report);
    assert!(table.contains("alpha"));
    assert!(table.contains("FINDING"));
}

#[test]
fn status_detects_forbidden_path_and_missing_worktree() {
    let sb = TempSandbox::new("status-forbid-missing");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-fm".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![
            make_lane("one", "feat/one", "crates/one/"),
            make_lane("two", "feat/two", "crates/two/"),
        ],
    };
    let manifest = spawn_wave(&repo, &spec).expect("spawn");
    std::fs::write(
        manifest.lanes[0]
            .worktree_path
            .join("assets/rules/sample.txt"),
        "changed\n",
    )
    .expect("touch forbidden");
    std::fs::remove_dir_all(&manifest.lanes[1].worktree_path).expect("delete wt");

    let report = audit_wave_status(&repo, &manifest).expect("audit");
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == OwnershipFindingKind::ForbiddenPathTouched)
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == OwnershipFindingKind::MissingWorktree)
    );
}

#[test]
fn cargo_union_resolves_diff3_additive_conflict() {
    let conflicted = "\
[workspace]
resolver = \"3\"
members = [
    \"crates/core\",
<<<<<<< HEAD
    \"crates/alpha\",
    \"crates/beta\",
||||||| base
=======
    \"crates/gamma\",
>>>>>>> feat/gamma
]
";
    let res = resolve_cargo_toml_conflicts(conflicted).expect("resolve diff3");
    assert_eq!(res.conflicts_resolved, 1);
    assert_eq!(res.unresolved_conflicts, 0);
    assert_eq!(res.added_members, vec!["crates/gamma"]);
    assert!(res.content.contains("\"crates/core\","));
    assert!(res.content.contains("\"crates/alpha\","));
    assert!(res.content.contains("\"crates/beta\","));
    assert!(res.content.contains("\"crates/gamma\","));
    assert!(!res.content.contains("<<<<<<<"));
}

#[test]
fn cargo_union_resolves_two_way_conflict() {
    let conflicted = "\
[workspace]
members = [
<<<<<<< HEAD
    \"crates/a\",
    \"crates/b\",
=======
    \"crates/a\",
    \"crates/c\",
>>>>>>> feat/c
]
";
    let res = resolve_cargo_toml_conflicts(conflicted).expect("resolve 2-way");
    assert_eq!(res.conflicts_resolved, 1);
    assert_eq!(res.added_members, vec!["crates/c"]);
    assert!(res.content.contains("\"crates/a\","));
    assert!(res.content.contains("\"crates/b\","));
    assert!(res.content.contains("\"crates/c\","));
}

#[test]
fn cargo_union_honors_diff3_deletion() {
    let conflicted = "\
[workspace]
members = [
<<<<<<< HEAD
    \"crates/keep\",
    \"crates/new-ours\",
||||||| base
    \"crates/keep\",
    \"crates/removed-by-theirs\",
=======
    \"crates/keep\",
    \"crates/new-theirs\",
>>>>>>> feat/theirs
]
";
    let res = resolve_cargo_toml_conflicts(conflicted).expect("resolve deletion");
    assert!(res.content.contains("\"crates/keep\","));
    assert!(res.content.contains("\"crates/new-ours\","));
    assert!(res.content.contains("\"crates/new-theirs\","));
    assert!(!res.content.contains("removed-by-theirs"));
}

#[test]
fn cargo_union_rejects_conflict_outside_workspace_members() {
    let conflicted = "\
[workspace]
members = [
    \"crates/core\",
]

[workspace.dependencies]
<<<<<<< HEAD
serde = \"1.0\"
=======
serde = \"1.1\"
>>>>>>> feat/bump
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(conflicted),
        Err(WorktreeError::CargoMerge(_))
    ));
}

#[test]
fn cargo_union_rejects_non_literal_member_entry() {
    let conflicted = "\
[workspace]
members = [
<<<<<<< HEAD
    weird_expression
=======
    \"crates/x\",
>>>>>>> feat/x
]
";
    assert!(matches!(
        resolve_cargo_toml_conflicts(conflicted),
        Err(WorktreeError::CargoMerge(_))
    ));
}

#[test]
fn integrate_four_lanes_all_adding_crates_to_cargo_toml() {
    let sb = TempSandbox::new("integrate4");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-4-union".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec!["Cargo.toml".to_string()],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![
            make_lane("alpha", "feat/alpha", "crates/alpha/"),
            make_lane("beta", "feat/beta", "crates/beta/"),
            make_lane("gamma", "feat/gamma", "crates/gamma/"),
            make_lane("delta", "feat/delta", "crates/delta/"),
        ],
    };
    let manifest = spawn_wave(&repo, &spec).expect("spawn 4 lanes");

    for lane in &manifest.lanes {
        let crate_name = &lane.name;
        commit_file(
            &lane.worktree_path,
            &format!("crates/{crate_name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{crate_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
            ),
            &format!("feat: add {crate_name} manifest"),
        );
        commit_file(
            &lane.worktree_path,
            &format!("crates/{crate_name}/src/lib.rs"),
            &format!("pub fn {crate_name}() -> &'static str {{ \"{crate_name}\" }}\n"),
            &format!("feat: add {crate_name} lib"),
        );
        commit_file(
            &lane.worktree_path,
            "Cargo.toml",
            &format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n    \"crates/{crate_name}\",\n]\n"
            ),
            &format!("feat: register {crate_name}"),
        );
    }

    git_cmd(&repo, &["checkout", "-b", "integration/wave-4", "main"]);
    let report = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/wave-4".to_string(),
            lane_branches: manifest.lanes.iter().map(|l| l.branch.clone()).collect(),
            hygiene_policy: CleanRoomPolicy::default(),
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("integrate 4 lanes");

    assert!(report.passed);
    assert_eq!(report.outcomes.len(), 4);
    assert!(
        report.total_cargo_conflicts_resolved >= 3,
        "expected >= 3 auto-resolved Cargo.toml conflicts, got {}",
        report.total_cargo_conflicts_resolved
    );
    assert_eq!(report.outcomes[0].status, LaneMergeStatus::MergedCleanly);
    assert!(
        report.outcomes[1..]
            .iter()
            .all(|o| o.status == LaneMergeStatus::MergedWithCargoUnion)
    );

    let final_cargo = std::fs::read_to_string(repo.join("Cargo.toml")).expect("read Cargo.toml");
    for name in ["core", "alpha", "beta", "gamma", "delta"] {
        assert!(
            final_cargo.contains(&format!("\"crates/{name}\",")),
            "missing crate {name} in final Cargo.toml:\n{final_cargo}"
        );
    }
    assert!(!final_cargo.contains("<<<<<<<"));
}

#[test]
fn integrate_aborts_on_non_cargo_conflict() {
    let sb = TempSandbox::new("integrate-conflict");
    let repo = init_test_repo(sb.path());
    git_cmd(&repo, &["checkout", "-b", "feat/c1", "main"]);
    commit_file(&repo, "crates/core/src/lib.rs", "pub fn c1() {}\n", "c1");
    git_cmd(&repo, &["checkout", "-b", "feat/c2", "main"]);
    commit_file(&repo, "crates/core/src/lib.rs", "pub fn c2() {}\n", "c2");
    git_cmd(&repo, &["checkout", "-b", "integration/conflict", "main"]);

    let report = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/conflict".to_string(),
            lane_branches: vec!["feat/c1".to_string(), "feat/c2".to_string()],
            hygiene_policy: CleanRoomPolicy::default(),
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("integrate handles conflict");

    assert!(!report.passed);
    assert_eq!(report.outcomes[0].status, LaneMergeStatus::MergedCleanly);
    assert_eq!(report.outcomes[1].status, LaneMergeStatus::ConflictAborted);
    assert_eq!(
        report.outcomes[1].unresolved_files,
        vec!["crates/core/src/lib.rs"]
    );
    let lib = std::fs::read_to_string(repo.join("crates/core/src/lib.rs")).expect("read lib");
    assert!(!lib.contains("<<<<<<<"), "merge must be aborted cleanly");
}

#[test]
fn hygiene_scanner_catches_violations_and_respects_allowlist() {
    let mut policy = CleanRoomPolicy::default();
    policy.add_banned_token("FORBIDDEN_MARKER");
    policy.rules.push(CleanRoomRule {
        id: "exact-case".to_string(),
        pattern: "ExactSecret".to_string(),
        case_sensitive: true,
        description: "case-sensitive test rule".to_string(),
    });
    policy.allowlist_paths.push("docs/allowlisted/".to_string());

    let bad = scan_text(
        "src/lib.rs",
        "let ok = 1;\n// forbidden_marker here\n// ExactSecret here\n// exactsecret ok\n",
        &policy,
    );
    assert_eq!(bad.len(), 2);
    assert_eq!(bad[0].line, 2);
    assert_eq!(bad[1].line, 3);

    let allowed = scan_text("docs/allowlisted/note.md", "FORBIDDEN_MARKER\n", &policy);
    assert!(allowed.is_empty());

    let skipped_ext = scan_text("assets/image.png", "FORBIDDEN_MARKER\n", &policy);
    assert!(skipped_ext.is_empty());
}

#[test]
fn hygiene_scan_files_and_diff_added_lines() {
    let sb = TempSandbox::new("hygiene-diff");
    let repo = init_test_repo(sb.path());
    let base = git_cmd(&repo, &["rev-parse", "HEAD"]);

    commit_file(
        &repo,
        "crates/core/src/clean.rs",
        "pub fn clean() -> u32 { 42 }\n",
        "feat: clean file",
    );
    let mut policy = CleanRoomPolicy::default();
    policy.add_banned_token("BANNED_SAMPLE");

    let clean_report =
        scan_diff_added_lines(&repo, &base, Some("HEAD"), &policy).expect("scan clean diff");
    assert!(clean_report.passed);
    assert_eq!(clean_report.scanned_files, 1);

    commit_file(
        &repo,
        "crates/core/src/dirty.rs",
        "pub fn bad() { /* banned_sample */ }\n",
        "feat: dirty file",
    );
    let dirty_report =
        scan_diff_added_lines(&repo, &base, Some("HEAD"), &policy).expect("scan dirty diff");
    assert!(!dirty_report.passed);
    assert_eq!(dirty_report.violations.len(), 1);
    assert_eq!(dirty_report.violations[0].file, "crates/core/src/dirty.rs");

    let file_report = scan_files(
        &repo,
        &[
            "crates/core/src/clean.rs".to_string(),
            "crates/core/src/dirty.rs".to_string(),
        ],
        &policy,
    )
    .expect("scan files");
    assert!(!file_report.passed);
    assert_eq!(file_report.scanned_files, 2);
}

#[test]
fn integrate_rolls_back_lane_when_hygiene_fails() {
    let sb = TempSandbox::new("integrate-hygiene");
    let repo = init_test_repo(sb.path());
    git_cmd(&repo, &["checkout", "-b", "feat/hygiene-bad", "main"]);
    commit_file(
        &repo,
        "crates/core/src/bad.rs",
        "// DISALLOWED_TOKEN\n",
        "feat: bad token",
    );
    git_cmd(&repo, &["checkout", "-b", "integration/hygiene", "main"]);
    let before = git_cmd(&repo, &["rev-parse", "HEAD"]);

    let mut policy = CleanRoomPolicy::default();
    policy.add_banned_token("DISALLOWED_TOKEN");

    let report = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/hygiene".to_string(),
            lane_branches: vec!["feat/hygiene-bad".to_string()],
            hygiene_policy: policy,
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("integrate with hygiene gate");

    assert!(!report.passed);
    assert_eq!(report.hygiene_violations, 1);
    assert_eq!(
        report.outcomes[0].status,
        LaneMergeStatus::HygieneRolledBack
    );
    let after = git_cmd(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(before, after, "branch must be rolled back cleanly");
}

#[test]
fn gc_dry_run_and_apply_safely_remove_merged_worktrees_and_orphans() {
    let sb = TempSandbox::new("gc");
    let repo = init_test_repo(sb.path());
    let wt_root = sb.path().join("wt");
    let tgt_root = sb.path().join("tgt");

    let spec = WaveSpec {
        wave_id: "wave-gc".to_string(),
        base_ref: "main".to_string(),
        worktree_root: wt_root.clone(),
        target_dir_root: tgt_root.clone(),
        shared_additive_paths: vec![],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes: vec![
            make_lane("merged", "feat/merged", "crates/merged/"),
            make_lane("active", "feat/active", "crates/active/"),
        ],
    };
    let manifest = spawn_wave(&repo, &spec).expect("spawn gc wave");

    // Lane "merged" commits and gets merged into main.
    commit_file(
        &manifest.lanes[0].worktree_path,
        "crates/merged/src/lib.rs",
        "pub fn done() {}\n",
        "feat: merged lane",
    );
    git_cmd(
        &repo,
        &["merge", "--no-ff", "-m", "merge merged", "feat/merged"],
    );
    std::fs::write(
        manifest.lanes[0].cargo_target_dir.join("artifact.bin"),
        vec![0u8; 4096],
    )
    .expect("write merged target artifact");

    // Lane "active" stays unmerged.
    commit_file(
        &manifest.lanes[1].worktree_path,
        "crates/active/src/lib.rs",
        "pub fn wip() {}\n",
        "feat: active lane",
    );
    std::fs::write(
        manifest.lanes[1].cargo_target_dir.join("active.bin"),
        vec![1u8; 2048],
    )
    .expect("write active target artifact");

    // Create an extra orphaned target directory.
    let orphan = tgt_root.join("target-stale-old");
    std::fs::create_dir_all(&orphan).expect("create orphan");
    std::fs::write(orphan.join("old.bin"), vec![2u8; 1024]).expect("write orphan file");

    let expected_orphan_bytes = dir_size_bytes(&orphan);
    assert_eq!(expected_orphan_bytes, 1024);

    // Dry-run must NOT delete anything.
    let dry = run_gc(
        &repo,
        &GcOptions {
            base_ref: "main".to_string(),
            target_dir_root: Some(tgt_root.clone()),
            apply: false,
            force: false,
        },
    )
    .expect("gc dry-run");
    assert!(!dry.applied);
    assert_eq!(dry.worktrees.len(), 1);
    assert_eq!(dry.orphan_targets.len(), 2);
    assert!(dry.total_reclaimable_bytes >= 5120);
    assert_eq!(dry.total_reclaimed_bytes, 0);
    assert!(manifest.lanes[0].worktree_path.exists());
    assert!(orphan.exists());

    // Apply deletes merged worktree + orphaned targets, keeps primary & active lane!
    let applied = run_gc(
        &repo,
        &GcOptions {
            base_ref: "main".to_string(),
            target_dir_root: Some(tgt_root),
            apply: true,
            force: false,
        },
    )
    .expect("gc apply");
    assert!(applied.applied);
    assert_eq!(applied.worktrees.len(), 1);
    assert!(applied.worktrees[0].removed);
    assert_eq!(
        applied.total_reclaimed_bytes,
        applied.total_reclaimable_bytes
    );
    assert!(!manifest.lanes[0].worktree_path.exists());
    assert!(!manifest.lanes[0].cargo_target_dir.exists());
    assert!(!orphan.exists());
    assert!(repo.exists(), "primary checkout must never be removed");
    assert!(
        manifest.lanes[1].worktree_path.exists(),
        "unmerged active lane must be preserved"
    );
    assert!(
        manifest.lanes[1].cargo_target_dir.exists(),
        "active lane target dir must be preserved"
    );
}

#[test]
fn gc_respects_dirty_merged_worktree_unless_forced() {
    let sb = TempSandbox::new("gc-dirty");
    let repo = init_test_repo(sb.path());
    let spec = WaveSpec {
        wave_id: "wave-gc-dirty".to_string(),
        base_ref: "main".to_string(),
        worktree_root: sb.path().join("wt"),
        target_dir_root: sb.path().join("tgt"),
        shared_additive_paths: vec![],
        forbidden_paths: vec![],
        lanes: vec![make_lane("dirty", "feat/dirty", "crates/dirty/")],
    };
    let manifest = spawn_wave(&repo, &spec).expect("spawn");
    std::fs::write(manifest.lanes[0].worktree_path.join("untracked.tmp"), "wip")
        .expect("create untracked");

    let safe = run_gc(
        &repo,
        &GcOptions {
            base_ref: "main".to_string(),
            target_dir_root: None,
            apply: true,
            force: false,
        },
    )
    .expect("gc safe");
    assert!(safe.worktrees.is_empty());
    assert!(manifest.lanes[0].worktree_path.exists());

    let forced = run_gc(
        &repo,
        &GcOptions {
            base_ref: "main".to_string(),
            target_dir_root: None,
            apply: true,
            force: true,
        },
    )
    .expect("gc force");
    assert_eq!(forced.worktrees.len(), 1);
    assert!(forced.worktrees[0].removed);
    assert!(!manifest.lanes[0].worktree_path.exists());
}

#[test]
fn showcase_helper_returns_valid_sample_wave() {
    let showcase = showcase_worktree_orchestrator();
    assert_eq!(showcase.crate_name, "ef-swarm-worktree");
    assert_eq!(showcase.binary_name, "ef-worktree");
    assert!(showcase.subcommands.contains(&"spawn".to_string()));
    assert!(showcase.subcommands.contains(&"integrate".to_string()));
    assert!(showcase.subcommands.contains(&"gc".to_string()));
    validate_wave_spec(&showcase.sample_wave, Path::new("/workspace/repo"))
        .expect("sample wave must pass validation");
    let json = serde_json::to_string(&showcase).expect("serialize showcase");
    assert!(json.contains("ef-worktree"));
}

#[test]
fn dir_size_bytes_ignores_missing_paths() {
    assert_eq!(dir_size_bytes(Path::new("/nonexistent/path/for/test")), 0);
}
