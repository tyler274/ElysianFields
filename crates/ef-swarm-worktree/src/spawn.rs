#![forbid(unsafe_code)]

use crate::WorktreeError;
use crate::git;
use crate::manifest::{
    LaneManifest, MANIFEST_FILENAME, WaveManifest, WaveSpec, validate_wave_spec,
};
use std::path::{Path, PathBuf};

/// Validates `spec`, provisions isolated git worktrees and `CARGO_TARGET_DIR`
/// directories for every lane, and persists `.swarm-wave-manifest.json`.
///
/// If provisioning fails mid-wave, any worktrees created during this call are
/// rolled back before returning the error.
pub fn spawn_wave(repo_path: &Path, spec: &WaveSpec) -> Result<WaveManifest, WorktreeError> {
    let primary_checkout = git::repo_toplevel(repo_path)?;
    validate_wave_spec(spec, &primary_checkout)?;
    let base_commit = git::rev_parse_commit(&primary_checkout, &spec.base_ref)?;

    let worktree_root = abs_clean(&spec.worktree_root)?;
    let target_dir_root = abs_clean(&spec.target_dir_root)?;
    std::fs::create_dir_all(&worktree_root).map_err(|source| WorktreeError::Io {
        path: worktree_root.clone(),
        source,
    })?;
    std::fs::create_dir_all(&target_dir_root).map_err(|source| WorktreeError::Io {
        path: target_dir_root.clone(),
        source,
    })?;

    let mut lane_manifests = Vec::with_capacity(spec.lanes.len());
    let mut created_worktrees: Vec<PathBuf> = Vec::new();

    for lane in &spec.lanes {
        let wt_path = worktree_root.join(&lane.name);
        let cargo_target_dir = target_dir_root.join(format!("target-{}", lane.name));

        if wt_path.exists() {
            rollback_worktrees(&primary_checkout, &created_worktrees);
            return Err(WorktreeError::Validation(format!(
                "lane '{}' worktree path already exists: {}",
                lane.name,
                wt_path.display()
            )));
        }

        if let Err(err) =
            std::fs::create_dir_all(&cargo_target_dir).map_err(|source| WorktreeError::Io {
                path: cargo_target_dir.clone(),
                source,
            })
        {
            rollback_worktrees(&primary_checkout, &created_worktrees);
            return Err(err);
        }

        let wt_str = wt_path.to_string_lossy().into_owned();
        if let Err(err) = git::git_ok(
            &primary_checkout,
            &["worktree", "add", "-B", &lane.branch, &wt_str, &base_commit],
        ) {
            rollback_worktrees(&primary_checkout, &created_worktrees);
            return Err(err);
        }
        created_worktrees.push(wt_path.clone());

        lane_manifests.push(LaneManifest {
            name: lane.name.clone(),
            branch: lane.branch.clone(),
            worktree_path: wt_path,
            cargo_target_dir,
            owned_paths: lane.owned_paths.clone(),
            cargo_package: lane.cargo_package.clone(),
            description: lane.description.clone(),
        });
    }

    let manifest = WaveManifest {
        wave_id: spec.wave_id.clone(),
        base_ref: spec.base_ref.clone(),
        base_commit,
        primary_checkout,
        worktree_root: worktree_root.clone(),
        target_dir_root,
        shared_additive_paths: spec.shared_additive_paths.clone(),
        forbidden_paths: spec.forbidden_paths.clone(),
        lanes: lane_manifests,
    };

    let manifest_path = worktree_root.join(MANIFEST_FILENAME);
    if let Err(err) = manifest.save(&manifest_path) {
        rollback_worktrees(&manifest.primary_checkout, &created_worktrees);
        return Err(err);
    }

    Ok(manifest)
}

fn rollback_worktrees(primary: &Path, created: &[PathBuf]) {
    for wt in created.iter().rev() {
        let wt_str = wt.to_string_lossy();
        let _res = git::git_raw(primary, &["worktree", "remove", "--force", &wt_str]);
    }
    let _prune = git::git_raw(primary, &["worktree", "prune"]);
}

fn abs_clean(path: &Path) -> Result<PathBuf, WorktreeError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        let cwd = std::env::current_dir().map_err(|source| WorktreeError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(cwd.join(path))
    }
}
