#![forbid(unsafe_code)]

//! Pure-Rust parallel multi-agent git worktree orchestrator.
//!
//! Coordinates 8-20 concurrent development lanes in isolated git worktrees
//! with separate `CARGO_TARGET_DIR` roots, pre-flight ownership collision
//! validation, live ownership audits, diff3-safe `Cargo.toml` `[workspace]
//! members` union merging, configurable clean-room hygiene scanning, and
//! dry-run-by-default garbage collection.

pub mod cargo_union;
pub mod gc;
pub mod git;
pub mod hygiene;
pub mod integrate;
pub mod manifest;
pub mod spawn;
pub mod status;
pub mod worktree_lease_and_path_bounds;

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Maximum JSON byte size accepted when loading wave specs or manifests (16 MiB).
pub const MAX_JSON_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn read_bounded_utf8(path: &Path, max_bytes: u64) -> Result<String, WorktreeError> {
    let file = std::fs::File::open(path).map_err(|source| WorktreeError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut buf = Vec::new();
    let limit = max_bytes.saturating_add(1);
    file.take(limit)
        .read_to_end(&mut buf)
        .map_err(|source| WorktreeError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if (buf.len() as u64) > max_bytes {
        return Err(WorktreeError::Validation(format!(
            "file '{}' exceeds max allowed size of {max_bytes} bytes",
            path.display()
        )));
    }
    String::from_utf8(buf).map_err(|err| WorktreeError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, err),
    })
}

pub use cargo_union::{CargoMergeResult, resolve_cargo_toml_conflicts};
pub use gc::{GcCandidate, GcOptions, GcReport, OrphanTargetCandidate, dir_size_bytes, run_gc};
pub use hygiene::{
    CleanRoomPolicy, CleanRoomRule, HygieneReport, HygieneViolation, scan_diff_added_lines,
    scan_files, scan_text,
};
pub use integrate::{
    IntegrateRequest, IntegrationReport, LaneMergeOutcome, LaneMergeStatus, integrate_wave,
};
pub use manifest::{
    DEFAULT_FORBIDDEN_PREFIXES, LaneManifest, LaneSpec, MANIFEST_FILENAME, WaveManifest, WaveSpec,
    is_forbidden_path, normalize_repo_path, path_matches_pattern, patterns_overlap,
    validate_wave_spec,
};
pub use spawn::spawn_wave;
pub use status::{
    LaneStatus, OwnershipFinding, OwnershipFindingKind, PorcelainWorktree, WaveStatusReport,
    audit_wave_status, format_status_table, parse_worktree_porcelain,
};
pub use worktree_lease_and_path_bounds::{
    DEFAULT_MAX_CONCURRENT_LEASES, MAX_CONCURRENT_LEASES, MAX_RELATIVE_PATH_BYTES,
    MIN_CONCURRENT_LEASES, SWARM_WORKTREE_BOUNDS_KANI_HARNESS_COUNT, WorktreeBoundsError,
    WorktreeLeaseLedger, clamp_max_leases, clamp_u32, validate_allowed_repo_path,
    validate_lease_accounting, validate_relative_path_bytes, validate_relative_repo_path,
};

/// Errors produced by `ef-swarm-worktree` operations.
#[derive(Debug, Error)]
pub enum WorktreeError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("ownership overlap between lane '{lane_a}' ({path_a}) and lane '{lane_b}' ({path_b})")]
    OwnershipOverlap {
        lane_a: String,
        path_a: String,
        lane_b: String,
        path_b: String,
    },

    #[error("forbidden path guard triggered for lane '{lane}': {path} ({reason})")]
    ForbiddenPath {
        lane: String,
        path: String,
        reason: String,
    },

    #[error("git command failed ({command}): {stderr}")]
    Git { command: String, stderr: String },

    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Cargo.toml merge conflict cannot be auto-resolved: {0}")]
    CargoMerge(String),

    #[error("clean-room hygiene gate failed with {count} violation(s)")]
    HygieneFailed { count: usize },
}

/// Summary descriptor returned by [`showcase_worktree_orchestrator`] for MCP/CLI discovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeOrchestratorShowcase {
    pub crate_name: String,
    pub binary_name: String,
    pub subcommands: Vec<String>,
    pub invariants: Vec<String>,
    pub sample_wave: WaveSpec,
}

/// Returns a structured showcase summary of the worktree orchestrator for MCP and CLI wiring.
#[must_use]
pub fn showcase_worktree_orchestrator() -> WorktreeOrchestratorShowcase {
    WorktreeOrchestratorShowcase {
        crate_name: "ef-swarm-worktree".to_string(),
        binary_name: "ef-worktree".to_string(),
        subcommands: vec![
            "spawn".to_string(),
            "status".to_string(),
            "integrate".to_string(),
            "gc".to_string(),
            "hygiene".to_string(),
            "showcase".to_string(),
        ],
        invariants: vec![
            "zero overlapping owned_paths validated before touching git".to_string(),
            "isolated per-lane CARGO_TARGET_DIR directories".to_string(),
            "primary checkout and assets/rules/ text assets are never mutated or staged"
                .to_string(),
            "diff3-safe Cargo.toml [workspace] members union conflict resolver".to_string(),
            "configurable pure-Rust clean-room hygiene gate".to_string(),
            "dry-run-by-default garbage collection with exact byte accounting".to_string(),
        ],
        sample_wave: WaveSpec {
            wave_id: "wave-example".to_string(),
            base_ref: "HEAD".to_string(),
            worktree_root: PathBuf::from("/workspace/worktrees/wave-example"),
            target_dir_root: PathBuf::from("/workspace/targets/wave-example"),
            shared_additive_paths: vec!["Cargo.toml".to_string(), "Cargo.lock".to_string()],
            forbidden_paths: DEFAULT_FORBIDDEN_PREFIXES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            lanes: vec![
                LaneSpec {
                    name: "lane-alpha".to_string(),
                    branch: "feat/wave-alpha".to_string(),
                    owned_paths: vec!["crates/ef-alpha/".to_string()],
                    cargo_package: Some("ef-alpha".to_string()),
                    description: "Alpha subsystem lane".to_string(),
                },
                LaneSpec {
                    name: "lane-beta".to_string(),
                    branch: "feat/wave-beta".to_string(),
                    owned_paths: vec!["crates/ef-beta/".to_string()],
                    cargo_package: Some("ef-beta".to_string()),
                    description: "Beta subsystem lane".to_string(),
                },
            ],
        },
    }
}
