#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use ef_swarm_worktree::{
    CleanRoomPolicy, GcOptions, IntegrateRequest, MAX_JSON_FILE_BYTES, WaveManifest, WaveSpec,
    audit_wave_status, format_status_table, integrate_wave, run_gc, scan_diff_added_lines,
    showcase_worktree_orchestrator, spawn_wave,
};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "ef-worktree",
    about = "Parallel multi-agent git worktree orchestrator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Validate a WaveSpec JSON and provision isolated git worktrees and target dirs.
    Spawn {
        /// Path to WaveSpec JSON file.
        #[arg(long)]
        spec: PathBuf,
        /// Path inside the git repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Emit WaveManifest as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show lane status and run a live ownership collision audit.
    Status {
        /// Path to .swarm-wave-manifest.json.
        #[arg(long)]
        manifest: PathBuf,
        /// Path inside the git repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Emit WaveStatusReport as JSON.
        #[arg(long)]
        json: bool,
        /// Exit non-zero if any ownership finding is reported.
        #[arg(long)]
        strict: bool,
    },
    /// Merge completed lane branches sequentially with diff3 Cargo.toml union resolution and hygiene checks.
    Integrate {
        /// Target integration branch name.
        #[arg(long)]
        target: String,
        /// Lane branches to merge in order.
        #[arg(long = "lane", required = true)]
        lanes: Vec<String>,
        /// Path inside the git repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Optional CleanRoomPolicy JSON file.
        #[arg(long)]
        policy_file: Option<PathBuf>,
        /// Additional banned-token rule (repeatable).
        #[arg(long = "ban")]
        banned_tokens: Vec<String>,
        /// Allowlisted path prefix/glob skipped by hygiene scan (repeatable).
        #[arg(long = "allow")]
        allow_paths: Vec<String>,
        /// Continue merging remaining lanes after a conflict.
        #[arg(long)]
        continue_on_conflict: bool,
        /// Do not reset integration branch when hygiene fails.
        #[arg(long)]
        no_rollback_on_hygiene: bool,
        /// Emit IntegrationReport as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Identify merged/stale worktrees and orphaned target-* directories.
    Gc {
        /// Path inside the git repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Base reference used to determine merged branches.
        #[arg(long, default_value = "HEAD")]
        base: String,
        /// Optional root containing per-lane target-* directories.
        #[arg(long)]
        target_root: Option<PathBuf>,
        /// Apply removals (default is safe dry-run).
        #[arg(long)]
        apply: bool,
        /// Remove locked or dirty merged worktrees.
        #[arg(long)]
        force: bool,
        /// Emit GcReport as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Run clean-room hygiene scan on added lines in a git diff range.
    Hygiene {
        /// Path inside the git repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Base ref for diff scan.
        #[arg(long, default_value = "HEAD~1")]
        base: String,
        /// Optional head ref (if omitted, scans staged diff).
        #[arg(long)]
        head: Option<String>,
        /// Optional CleanRoomPolicy JSON file.
        #[arg(long)]
        policy_file: Option<PathBuf>,
        /// Additional banned-token rule (repeatable).
        #[arg(long = "ban")]
        banned_tokens: Vec<String>,
        /// Allowlisted path prefix/glob skipped by hygiene scan (repeatable).
        #[arg(long = "allow")]
        allow_paths: Vec<String>,
        /// Emit HygieneReport as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print orchestrator capability showcase metadata.
    Showcase {
        /// Emit JSON showcase payload.
        #[arg(long)]
        json: bool,
    },
}

fn load_policy(
    policy_file: Option<PathBuf>,
    banned_tokens: Vec<String>,
    allow_paths: Vec<String>,
) -> Result<CleanRoomPolicy, ef_swarm_worktree::WorktreeError> {
    let mut policy = match policy_file {
        Some(path) => CleanRoomPolicy::load(&path)?,
        None => CleanRoomPolicy::default(),
    };
    for token in banned_tokens {
        policy.add_banned_token(token);
    }
    policy.allowlist_paths.extend(allow_paths);
    Ok(policy)
}

fn run(cli: Cli) -> Result<bool, ef_swarm_worktree::WorktreeError> {
    match cli.command {
        Commands::Spawn { spec, repo, json } => {
            let file = std::fs::File::open(&spec).map_err(|source| {
                ef_swarm_worktree::WorktreeError::Io {
                    path: spec.clone(),
                    source,
                }
            })?;
            let mut buf = Vec::new();
            file.take(MAX_JSON_FILE_BYTES.saturating_add(1))
                .read_to_end(&mut buf)
                .map_err(|source| ef_swarm_worktree::WorktreeError::Io {
                    path: spec.clone(),
                    source,
                })?;
            if (buf.len() as u64) > MAX_JSON_FILE_BYTES {
                return Err(ef_swarm_worktree::WorktreeError::Validation(format!(
                    "spec '{}' exceeds max allowed size of {MAX_JSON_FILE_BYTES} bytes",
                    spec.display()
                )));
            }
            let raw =
                String::from_utf8(buf).map_err(|err| ef_swarm_worktree::WorktreeError::Io {
                    path: spec.clone(),
                    source: std::io::Error::new(std::io::ErrorKind::InvalidData, err),
                })?;
            let wave_spec: WaveSpec = serde_json::from_str(&raw)?;
            let manifest = spawn_wave(&repo, &wave_spec)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!(
                    "Spawned wave '{}' with {} lane(s) at {}",
                    manifest.wave_id,
                    manifest.lanes.len(),
                    manifest.worktree_root.display()
                );
            }
            Ok(true)
        }
        Commands::Status {
            manifest,
            repo,
            json,
            strict,
        } => {
            let wave_manifest = WaveManifest::load(&manifest)?;
            let report = audit_wave_status(&repo, &wave_manifest)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}", format_status_table(&report));
            }
            Ok(!strict || report.clean)
        }
        Commands::Integrate {
            target,
            lanes,
            repo,
            policy_file,
            banned_tokens,
            allow_paths,
            continue_on_conflict,
            no_rollback_on_hygiene,
            json,
        } => {
            let policy = load_policy(policy_file, banned_tokens, allow_paths)?;
            let report = integrate_wave(
                &repo,
                &IntegrateRequest {
                    target_branch: target,
                    lane_branches: lanes,
                    hygiene_policy: policy,
                    fail_fast: !continue_on_conflict,
                    rollback_on_hygiene_failure: !no_rollback_on_hygiene,
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Integrate '{}' -> {} outcome(s), {} Cargo.toml conflicts resolved, {} hygiene violation(s), passed={}",
                    report.target_branch,
                    report.outcomes.len(),
                    report.total_cargo_conflicts_resolved,
                    report.hygiene_violations,
                    report.passed
                );
            }
            Ok(report.passed)
        }
        Commands::Gc {
            repo,
            base,
            target_root,
            apply,
            force,
            json,
        } => {
            let report = run_gc(
                &repo,
                &GcOptions {
                    base_ref: base,
                    target_dir_root: target_root,
                    apply,
                    force,
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                let mode = if report.applied { "APPLY" } else { "DRY-RUN" };
                println!(
                    "GC [{mode}]: {} worktree(s), {} orphan target(s), reclaimable={}B, reclaimed={}B",
                    report.worktrees.len(),
                    report.orphan_targets.len(),
                    report.total_reclaimable_bytes,
                    report.total_reclaimed_bytes
                );
            }
            Ok(true)
        }
        Commands::Hygiene {
            repo,
            base,
            head,
            policy_file,
            banned_tokens,
            allow_paths,
            json,
        } => {
            let policy = load_policy(policy_file, banned_tokens, allow_paths)?;
            let report = scan_diff_added_lines(&repo, &base, head.as_deref(), &policy)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Hygiene: scanned={} skipped={} violations={} passed={}",
                    report.scanned_files,
                    report.skipped_files,
                    report.violations.len(),
                    report.passed
                );
            }
            Ok(report.passed)
        }
        Commands::Showcase { json } => {
            let showcase = showcase_worktree_orchestrator();
            if json {
                println!("{}", serde_json::to_string_pretty(&showcase)?);
            } else {
                println!(
                    "{} ({}) - commands: {}",
                    showcase.crate_name,
                    showcase.binary_name,
                    showcase.subcommands.join(", ")
                );
            }
            Ok(true)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}
