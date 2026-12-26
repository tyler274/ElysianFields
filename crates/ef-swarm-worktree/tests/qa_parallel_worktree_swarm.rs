#![forbid(unsafe_code)]

use ef_swarm_worktree::{
    CleanRoomPolicy, GcOptions, IntegrateRequest, IntegrationReport, LaneMergeStatus, LaneSpec,
    MANIFEST_FILENAME, OwnershipFindingKind, WaveManifest, WaveSpec, WaveStatusReport,
    audit_wave_status, dir_size_bytes, integrate_wave, run_gc, spawn_wave,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(0);

const LANE_COUNT: usize = 8;
const SYNTHETIC_BAN_TOKEN: &str = "SYNTHETIC_CLEANROOM_SENTINEL";

struct TempSandbox {
    root: PathBuf,
}

impl TempSandbox {
    fn new(label: &str) -> Self {
        let id = SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("ef-qa-wt-stress-{label}-{pid}-{id}"));
        if root.exists() {
            let _ = std::fs::remove_dir_all(&root);
        }
        std::fs::create_dir_all(&root).expect("create isolated temp sandbox");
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
        .expect("invoke git");
    assert!(
        out.status.success(),
        "git {:?} failed in {}:\nstdout: {}\nstderr: {}",
        args,
        cwd.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_workspace_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("crates/core/src")).expect("create core crate dir");
    std::fs::create_dir_all(repo.join("assets/rules")).expect("create rules dir");

    git_cmd(&repo, &["init", "-b", "main"]);
    git_cmd(&repo, &["config", "user.name", "QA Swarm Runner"]);
    git_cmd(&repo, &["config", "user.email", "qa-swarm@example.invalid"]);
    git_cmd(&repo, &["config", "merge.conflictStyle", "diff3"]);

    std::fs::write(
        repo.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n]\n",
    )
    .expect("write workspace Cargo.toml");
    std::fs::write(
        repo.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .expect("write core Cargo.toml");
    std::fs::write(
        repo.join("crates/core/src/lib.rs"),
        "pub fn core_marker() -> &'static str {\n    \"core\"\n}\n",
    )
    .expect("write core lib.rs");
    std::fs::write(
        repo.join("assets/rules/immutable.txt"),
        "baseline immutable rules fixture\n",
    )
    .expect("write immutable rules fixture");

    git_cmd(&repo, &["add", "."]);
    git_cmd(&repo, &["commit", "-m", "chore: initialize qa workspace"]);
    repo
}

fn build_eight_lane_spec(sandbox: &Path, wave_id: &str) -> WaveSpec {
    let lanes = (1..=LANE_COUNT)
        .map(|idx| {
            let name = format!("lane-{idx:02}");
            let pkg = format!("ef-qa-crate-{idx:02}");
            LaneSpec {
                name: name.clone(),
                branch: format!("feat/{wave_id}-{name}"),
                owned_paths: vec![format!("crates/{pkg}/")],
                cargo_package: Some(pkg),
                description: format!("Parallel QA lane {idx} owning its isolated crate"),
            }
        })
        .collect();

    WaveSpec {
        wave_id: wave_id.to_string(),
        base_ref: "main".to_string(),
        worktree_root: sandbox.join("worktrees"),
        target_dir_root: sandbox.join("targets"),
        shared_additive_paths: vec!["Cargo.toml".to_string(), "Cargo.lock".to_string()],
        forbidden_paths: vec!["assets/rules/".to_string()],
        lanes,
    }
}

fn write_and_commit_lane_crate(worktree: &Path, pkg: &str, idx: usize) {
    let crate_dir = worktree.join("crates").join(pkg);
    std::fs::create_dir_all(crate_dir.join("src")).expect("create crate src");
    std::fs::create_dir_all(crate_dir.join("tests")).expect("create crate tests");

    std::fs::write(
        crate_dir.join("Cargo.toml"),
        format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
    )
    .expect("write lane crate Cargo.toml");

    std::fs::write(
        crate_dir.join("src/lib.rs"),
        format!("pub fn lane_id() -> usize {{\n    {idx}\n}}\n"),
    )
    .expect("write lane crate lib.rs");

    std::fs::write(
        crate_dir.join("tests/smoke.rs"),
        format!("#[test]\nfn lane_{idx:02}_smoke() {{\n    assert_eq!({idx}, {idx});\n}}\n"),
    )
    .expect("write lane crate smoke test");

    std::fs::write(
        worktree.join("Cargo.toml"),
        format!(
            "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/core\",\n    \"crates/{pkg}\",\n]\n"
        ),
    )
    .expect("update workspace Cargo.toml");

    git_cmd(worktree, &["add", "Cargo.toml", &format!("crates/{pkg}")]);
    git_cmd(
        worktree,
        &["commit", "-m", &format!("feat({pkg}): add lane crate")],
    );
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ef-worktree"))
        .args(args)
        .output()
        .expect("invoke ef-worktree binary")
}

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

#[test]
fn eight_lane_parallel_spawn_audit_and_diff3_cargo_union_integration() {
    let sb = TempSandbox::new("8lane-union");
    let repo = init_workspace_repo(sb.path());
    let spec = build_eight_lane_spec(sb.path(), "wave-8");

    let manifest = spawn_wave(&repo, &spec).expect("spawn 8 isolated worktrees");
    assert_eq!(manifest.lanes.len(), LANE_COUNT);
    assert!(spec.worktree_root.join(MANIFEST_FILENAME).is_file());

    // Execute all 8 lanes concurrently on separate OS threads inside their isolated worktrees.
    std::thread::scope(|scope| {
        for (offset, lane) in manifest.lanes.iter().enumerate() {
            let idx = offset + 1;
            let wt = lane.worktree_path.clone();
            let pkg = lane.cargo_package.clone().expect("cargo package");
            scope.spawn(move || {
                write_and_commit_lane_crate(&wt, &pkg, idx);
            });
        }
    });

    // Clean audit: 0 findings, all 8 lanes ahead by 1, Cargo.toml tracked as shared additive edit.
    let clean_report = audit_wave_status(&repo, &manifest).expect("clean status audit");
    assert!(
        clean_report.clean,
        "expected clean wave status, got findings: {:?}",
        clean_report.findings
    );
    assert!(clean_report.findings.is_empty());
    assert_eq!(clean_report.lanes.len(), LANE_COUNT);
    for lane_status in &clean_report.lanes {
        assert!(lane_status.exists);
        assert_eq!(lane_status.ahead, 1);
        assert_eq!(lane_status.behind, 0);
        assert!(lane_status.dirty_files.is_empty());
        assert!(lane_status.untracked_files.is_empty());
        assert_eq!(lane_status.shared_edits, vec!["Cargo.toml"]);
        assert!(lane_status.out_of_bounds_files.is_empty());
    }

    // Inject BOTH an out-of-bounds edit and a cross-lane collision on an unshared core file.
    let core_rel = "crates/core/src/lib.rs";
    let original_core =
        std::fs::read_to_string(manifest.lanes[0].worktree_path.join(core_rel)).expect("read core");
    std::fs::write(
        manifest.lanes[0].worktree_path.join(core_rel),
        "pub fn violated_by_lane_01() {}\n",
    )
    .expect("write oob lane 01");
    std::fs::write(
        manifest.lanes[1].worktree_path.join(core_rel),
        "pub fn violated_by_lane_02() {}\n",
    )
    .expect("write colliding lane 02");

    let dirty_report = audit_wave_status(&repo, &manifest).expect("dirty status audit");
    assert!(!dirty_report.clean);
    assert!(dirty_report.findings.iter().any(|f| {
        f.kind == OwnershipFindingKind::OutOfBoundsEdit
            && f.path == core_rel
            && f.lanes == vec!["lane-01"]
    }));
    assert!(dirty_report.findings.iter().any(|f| {
        f.kind == OwnershipFindingKind::OutOfBoundsEdit
            && f.path == core_rel
            && f.lanes == vec!["lane-02"]
    }));
    assert!(dirty_report.findings.iter().any(|f| {
        f.kind == OwnershipFindingKind::CrossLaneCollision
            && f.path == core_rel
            && f.lanes == vec!["lane-01", "lane-02"]
    }));

    // Restore both lanes to clean state before integration.
    std::fs::write(
        manifest.lanes[0].worktree_path.join(core_rel),
        &original_core,
    )
    .expect("restore lane 01 core");
    std::fs::write(
        manifest.lanes[1].worktree_path.join(core_rel),
        &original_core,
    )
    .expect("restore lane 02 core");
    assert!(audit_wave_status(&repo, &manifest).expect("re-audit").clean);

    // Sequentially integrate all 8 parallel lane branches into a fresh integration branch.
    git_cmd(&repo, &["checkout", "-b", "integration/wave-8", "main"]);
    let integration = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/wave-8".to_string(),
            lane_branches: manifest.lanes.iter().map(|l| l.branch.clone()).collect(),
            hygiene_policy: CleanRoomPolicy::default(),
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("integrate all 8 parallel lanes");

    assert!(integration.passed, "expected clean 8-lane integration");
    assert_eq!(integration.outcomes.len(), LANE_COUNT);
    assert_eq!(integration.hygiene_violations, 0);
    assert_eq!(
        integration.outcomes[0].status,
        LaneMergeStatus::MergedCleanly
    );
    for outcome in &integration.outcomes[1..] {
        assert_eq!(
            outcome.status,
            LaneMergeStatus::MergedWithCargoUnion,
            "lane {} should resolve via diff3 Cargo.toml union",
            outcome.branch
        );
        assert_eq!(outcome.cargo_conflicts_resolved, 1);
        assert!(outcome.unresolved_files.is_empty());
    }
    assert_eq!(integration.total_cargo_conflicts_resolved, LANE_COUNT - 1);

    let final_cargo = std::fs::read_to_string(repo.join("Cargo.toml")).expect("read merged Cargo");
    for marker in ["<<<<<<<", "|||||||", "=======", ">>>>>>>"] {
        assert!(
            !final_cargo.contains(marker),
            "leftover conflict marker {marker} in merged Cargo.toml:\n{final_cargo}"
        );
    }
    assert_eq!(
        count_occurrences(&final_cargo, "\"crates/core\","),
        1,
        "core member must appear exactly once"
    );
    for idx in 1..=LANE_COUNT {
        let pkg = format!("ef-qa-crate-{idx:02}");
        let entry = format!("\"crates/{pkg}\",");
        assert_eq!(
            count_occurrences(&final_cargo, &entry),
            1,
            "member {entry} must appear exactly once in merged Cargo.toml:\n{final_cargo}"
        );
        assert!(repo.join(format!("crates/{pkg}/Cargo.toml")).is_file());
        assert!(repo.join(format!("crates/{pkg}/src/lib.rs")).is_file());
        assert!(repo.join(format!("crates/{pkg}/tests/smoke.rs")).is_file());
    }
}

#[test]
fn hygiene_gate_blocks_rolls_back_and_passes_after_cleanup() {
    let sb = TempSandbox::new("hygiene-rollback");
    let repo = init_workspace_repo(sb.path());
    // Ensure re-integration after rollback stays deterministic even when git rerere is enabled.
    git_cmd(&repo, &["config", "rerere.enabled", "true"]);
    let spec = build_eight_lane_spec(sb.path(), "wave-hygiene");
    let manifest = spawn_wave(&repo, &spec).expect("spawn wave");

    // Lane 1 merges cleanly and updates Cargo.toml first so lane 2 triggers a diff3 union conflict.
    let lane1 = &manifest.lanes[0];
    let pkg1 = lane1.cargo_package.as_deref().expect("pkg1");
    write_and_commit_lane_crate(&lane1.worktree_path, pkg1, 1);

    // Lane 2 adds a crate AND embeds a banned sentinel token in source code.
    let lane2 = &manifest.lanes[1];
    let pkg2 = lane2.cargo_package.as_deref().expect("pkg2");
    write_and_commit_lane_crate(&lane2.worktree_path, pkg2, 2);
    let bad_file = lane2
        .worktree_path
        .join(format!("crates/{pkg2}/src/lib.rs"));
    std::fs::write(
        &bad_file,
        format!("pub fn lane_id() -> usize {{ /* {SYNTHETIC_BAN_TOKEN} */ 2 }}\n"),
    )
    .expect("inject banned sentinel");
    git_cmd(
        &lane2.worktree_path,
        &["add", &format!("crates/{pkg2}/src/lib.rs")],
    );
    git_cmd(&lane2.worktree_path, &["commit", "-m", "feat: dirty token"]);

    git_cmd(&repo, &["checkout", "-b", "integration/hygiene", "main"]);
    let mut policy = CleanRoomPolicy::default();
    policy.add_banned_token(SYNTHETIC_BAN_TOKEN);

    let first_pass = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/hygiene".to_string(),
            lane_branches: vec![lane1.branch.clone(), lane2.branch.clone()],
            hygiene_policy: policy.clone(),
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("integrate with hygiene gate");

    assert!(!first_pass.passed);
    assert_eq!(first_pass.outcomes.len(), 2);
    assert_eq!(
        first_pass.outcomes[0].status,
        LaneMergeStatus::MergedCleanly
    );
    assert_eq!(
        first_pass.outcomes[1].status,
        LaneMergeStatus::HygieneRolledBack
    );
    assert!(first_pass.outcomes[1].merge_commit.is_none());
    assert_eq!(first_pass.hygiene_violations, 1);

    // Ensure target branch rolled back cleanly: lane 2 crate AND its Cargo.toml entry are absent.
    let after_rollback_head = git_cmd(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(
        Some(after_rollback_head),
        first_pass.outcomes[0].merge_commit
    );
    let cargo_after_rollback =
        std::fs::read_to_string(repo.join("Cargo.toml")).expect("read Cargo after rollback");
    assert!(cargo_after_rollback.contains(&format!("\"crates/{pkg1}\",")));
    assert!(!cargo_after_rollback.contains(&format!("\"crates/{pkg2}\",")));
    assert!(!repo.join(format!("crates/{pkg2}")).exists());

    // Remove the banned token from lane 2 and re-run integration.
    std::fs::write(&bad_file, "pub fn lane_id() -> usize {\n    2\n}\n")
        .expect("clean banned sentinel");
    git_cmd(
        &lane2.worktree_path,
        &["add", &format!("crates/{pkg2}/src/lib.rs")],
    );
    git_cmd(
        &lane2.worktree_path,
        &["commit", "-m", "fix: remove banned sentinel"],
    );

    let second_pass = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/hygiene".to_string(),
            lane_branches: vec![lane2.branch.clone()],
            hygiene_policy: policy,
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("re-integrate cleaned lane");

    assert!(
        second_pass.passed,
        "expected cleaned lane re-integration to pass, got: {second_pass:#?}"
    );
    assert_eq!(second_pass.hygiene_violations, 0);
    assert_eq!(
        second_pass.outcomes[0].status,
        LaneMergeStatus::MergedWithCargoUnion
    );
    let final_cargo = std::fs::read_to_string(repo.join("Cargo.toml")).expect("read final Cargo");
    assert!(final_cargo.contains(&format!("\"crates/{pkg1}\",")));
    assert!(final_cargo.contains(&format!("\"crates/{pkg2}\",")));
    assert!(repo.join(format!("crates/{pkg2}/src/lib.rs")).is_file());
}

#[test]
fn gc_dry_run_exact_bytes_and_apply_preserves_active_lanes() {
    let sb = TempSandbox::new("gc-8lane");
    let repo = init_workspace_repo(sb.path());
    let spec = build_eight_lane_spec(sb.path(), "wave-gc8");
    let manifest = spawn_wave(&repo, &spec).expect("spawn 8 lanes");

    // Populate every lane with committed work and deterministic target artifacts.
    for (offset, lane) in manifest.lanes.iter().enumerate() {
        let idx = offset + 1;
        let pkg = lane.cargo_package.as_deref().expect("pkg");
        write_and_commit_lane_crate(&lane.worktree_path, pkg, idx);
        let payload_len = idx * 1024;
        std::fs::write(
            lane.cargo_target_dir.join(format!("artifact-{idx:02}.bin")),
            vec![idx as u8; payload_len],
        )
        .expect("write lane target artifact");
    }

    // Merge the first 5 lanes into integration/wave-gc8; leave lanes 6..=8 active & unmerged.
    git_cmd(&repo, &["checkout", "-b", "integration/wave-gc8", "main"]);
    let merged_branches: Vec<String> = manifest.lanes[..5]
        .iter()
        .map(|l| l.branch.clone())
        .collect();
    let merge_report = integrate_wave(
        &repo,
        &IntegrateRequest {
            target_branch: "integration/wave-gc8".to_string(),
            lane_branches: merged_branches,
            hygiene_policy: CleanRoomPolicy::default(),
            fail_fast: true,
            rollback_on_hygiene_failure: true,
        },
    )
    .expect("merge 5 of 8 lanes");
    assert!(merge_report.passed);

    // Add 2 extra orphaned target-* directories unrelated to current worktrees.
    let extra_a = spec.target_dir_root.join("target-stale-wave-a");
    let extra_b = spec.target_dir_root.join("target-stale-wave-b");
    std::fs::create_dir_all(&extra_a).expect("create extra_a");
    std::fs::create_dir_all(&extra_b).expect("create extra_b");
    std::fs::write(extra_a.join("stale.rlib"), vec![0xAAu8; 3072]).expect("write extra_a");
    std::fs::write(extra_b.join("stale.rlib"), vec![0xBBu8; 5120]).expect("write extra_b");

    // Compute exact expected reclaimable bytes across the 5 merged worktrees, their 5 target dirs,
    // and the 2 extra orphaned target-* dirs.
    let expected_wt_bytes: u64 = manifest.lanes[..5]
        .iter()
        .map(|l| dir_size_bytes(&l.worktree_path))
        .sum();
    let expected_target_bytes: u64 = manifest.lanes[..5]
        .iter()
        .map(|l| dir_size_bytes(&l.cargo_target_dir))
        .sum::<u64>()
        + dir_size_bytes(&extra_a)
        + dir_size_bytes(&extra_b);
    let expected_total = expected_wt_bytes + expected_target_bytes;

    let dry = run_gc(
        &repo,
        &GcOptions {
            base_ref: "integration/wave-gc8".to_string(),
            target_dir_root: Some(spec.target_dir_root.clone()),
            apply: false,
            force: false,
        },
    )
    .expect("gc dry-run");

    assert!(!dry.applied);
    assert_eq!(dry.worktrees.len(), 5);
    assert_eq!(dry.orphan_targets.len(), 7);
    assert_eq!(dry.total_reclaimable_bytes, expected_total);
    assert_eq!(dry.total_reclaimed_bytes, 0);
    for lane in &manifest.lanes {
        assert!(lane.worktree_path.exists());
        assert!(lane.cargo_target_dir.exists());
    }
    assert!(extra_a.exists() && extra_b.exists());

    let applied = run_gc(
        &repo,
        &GcOptions {
            base_ref: "integration/wave-gc8".to_string(),
            target_dir_root: Some(spec.target_dir_root),
            apply: true,
            force: false,
        },
    )
    .expect("gc apply");

    assert!(applied.applied);
    assert_eq!(applied.worktrees.len(), 5);
    assert_eq!(applied.orphan_targets.len(), 7);
    assert!(applied.worktrees.iter().all(|w| w.removed));
    assert!(applied.orphan_targets.iter().all(|t| t.removed));
    assert_eq!(applied.total_reclaimed_bytes, expected_total);

    for lane in &manifest.lanes[..5] {
        assert!(!lane.worktree_path.exists(), "merged wt must be removed");
        assert!(
            !lane.cargo_target_dir.exists(),
            "merged target dir must be removed"
        );
    }
    assert!(!extra_a.exists() && !extra_b.exists());
    assert!(repo.exists(), "primary checkout must remain untouched");
    for lane in &manifest.lanes[5..] {
        assert!(lane.worktree_path.exists(), "active wt must be preserved");
        assert!(
            lane.cargo_target_dir.exists(),
            "active target dir must be preserved"
        );
    }
}

#[test]
fn cli_binary_end_to_end_spawn_status_integrate_gc_and_showcase() {
    let sb = TempSandbox::new("cli-e2e");
    let repo = init_workspace_repo(sb.path());
    let spec = build_eight_lane_spec(sb.path(), "wave-cli8");
    let spec_path = sb.path().join("wave-cli8.json");
    std::fs::write(
        &spec_path,
        serde_json::to_string_pretty(&spec).expect("serialize spec"),
    )
    .expect("write spec json");

    // 1. showcase --json
    let showcase_out = run_cli(&["showcase", "--json"]);
    assert!(
        showcase_out.status.success(),
        "showcase failed: {}",
        String::from_utf8_lossy(&showcase_out.stderr)
    );
    let showcase_json: Value =
        serde_json::from_slice(&showcase_out.stdout).expect("parse showcase json");
    assert_eq!(showcase_json["binary_name"], "ef-worktree");
    let subcommands = showcase_json["subcommands"]
        .as_array()
        .expect("subcommands array");
    for expected in ["spawn", "status", "integrate", "gc", "hygiene", "showcase"] {
        assert!(
            subcommands.iter().any(|v| v == expected),
            "missing subcommand {expected}"
        );
    }

    // 2. spawn --json
    let spawn_out = run_cli(&[
        "spawn",
        "--repo",
        repo.to_str().expect("repo str"),
        "--spec",
        spec_path.to_str().expect("spec str"),
        "--json",
    ]);
    assert!(
        spawn_out.status.success(),
        "spawn failed: {}",
        String::from_utf8_lossy(&spawn_out.stderr)
    );
    let manifest: WaveManifest =
        serde_json::from_slice(&spawn_out.stdout).expect("parse manifest json");
    assert_eq!(manifest.lanes.len(), LANE_COUNT);
    let manifest_path = spec.worktree_root.join(MANIFEST_FILENAME);

    for (offset, lane) in manifest.lanes.iter().enumerate() {
        let idx = offset + 1;
        let pkg = lane.cargo_package.as_deref().expect("pkg");
        write_and_commit_lane_crate(&lane.worktree_path, pkg, idx);
        std::fs::write(lane.cargo_target_dir.join("out.bin"), vec![1u8; 512])
            .expect("write artifact");
    }

    // 3. status --json --strict (clean -> exit 0)
    let status_ok = run_cli(&[
        "status",
        "--repo",
        repo.to_str().expect("repo str"),
        "--manifest",
        manifest_path.to_str().expect("manifest str"),
        "--json",
        "--strict",
    ]);
    assert!(
        status_ok.status.success(),
        "status --strict should exit 0 when clean: {}",
        String::from_utf8_lossy(&status_ok.stderr)
    );
    let status_report: WaveStatusReport =
        serde_json::from_slice(&status_ok.stdout).expect("parse status json");
    assert!(status_report.clean);
    assert!(status_report.findings.is_empty());

    // 4. status --json --strict (OOB edit -> exit 1)
    let oob_path = manifest.lanes[0]
        .worktree_path
        .join("crates/core/src/lib.rs");
    let orig_core = std::fs::read_to_string(&oob_path).expect("read core");
    std::fs::write(&oob_path, "pub fn unauthorized() {}\n").expect("write oob");
    let status_fail = run_cli(&[
        "status",
        "--repo",
        repo.to_str().expect("repo str"),
        "--manifest",
        manifest_path.to_str().expect("manifest str"),
        "--json",
        "--strict",
    ]);
    assert_eq!(status_fail.status.code(), Some(1));
    let dirty_report: WaveStatusReport =
        serde_json::from_slice(&status_fail.stdout).expect("parse dirty status json");
    assert!(!dirty_report.clean);
    assert!(
        dirty_report
            .findings
            .iter()
            .any(|f| f.kind == OwnershipFindingKind::OutOfBoundsEdit)
    );
    std::fs::write(&oob_path, orig_core).expect("restore core");

    // 5. integrate --json across all 8 lanes with a configured banned token
    git_cmd(&repo, &["checkout", "-b", "integration/cli-8", "main"]);
    let mut integrate_args: Vec<String> = vec![
        "integrate".to_string(),
        "--repo".to_string(),
        repo.to_string_lossy().into_owned(),
        "--target".to_string(),
        "integration/cli-8".to_string(),
        "--ban".to_string(),
        SYNTHETIC_BAN_TOKEN.to_string(),
        "--json".to_string(),
    ];
    for lane in &manifest.lanes {
        integrate_args.push("--lane".to_string());
        integrate_args.push(lane.branch.clone());
    }
    let integrate_refs: Vec<&str> = integrate_args.iter().map(String::as_str).collect();
    let integrate_out = run_cli(&integrate_refs);
    assert!(
        integrate_out.status.success(),
        "integrate failed: {}",
        String::from_utf8_lossy(&integrate_out.stderr)
    );
    let integration_report: IntegrationReport =
        serde_json::from_slice(&integrate_out.stdout).expect("parse integration json");
    assert!(integration_report.passed);
    assert_eq!(integration_report.outcomes.len(), LANE_COUNT);
    assert_eq!(
        integration_report.total_cargo_conflicts_resolved,
        LANE_COUNT - 1
    );

    // 6. gc (default dry-run) --json
    let gc_out = run_cli(&[
        "gc",
        "--repo",
        repo.to_str().expect("repo str"),
        "--base",
        "integration/cli-8",
        "--target-root",
        spec.target_dir_root.to_str().expect("target root str"),
        "--json",
    ]);
    assert!(
        gc_out.status.success(),
        "gc dry-run failed: {}",
        String::from_utf8_lossy(&gc_out.stderr)
    );
    let gc_json: Value = serde_json::from_slice(&gc_out.stdout).expect("parse gc json");
    assert_eq!(gc_json["applied"], false);
    assert_eq!(gc_json["total_reclaimed_bytes"], 0);
    assert!(gc_json["total_reclaimable_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(
        gc_json["worktrees"].as_array().expect("worktrees").len(),
        LANE_COUNT
    );
    assert_eq!(
        gc_json["orphan_targets"]
            .as_array()
            .expect("orphan_targets")
            .len(),
        LANE_COUNT
    );
    for lane in &manifest.lanes {
        assert!(lane.worktree_path.exists(), "dry-run must not delete lanes");
    }
}
