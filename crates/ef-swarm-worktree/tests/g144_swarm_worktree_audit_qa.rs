#![forbid(unsafe_code)]

use std::path::Path;

use ef_swarm_worktree::git::validate_git_ref;
use ef_swarm_worktree::{LaneSpec, WaveSpec, validate_relative_repo_path, validate_wave_spec};

#[test]
fn git_ref_and_wave_spec_reject_control_and_bidi_obfuscation() {
    for bad_ref in [
        "",
        "-v",
        "main..HEAD",
        "refs\u{180E}main",
        "refs\u{2064}main",
        "refs\u{202E}main",
        "refs\u{00AD}main",
    ] {
        assert!(
            validate_git_ref(bad_ref).is_err(),
            "expected git ref rejection for {bad_ref:?}"
        );
    }
    assert!(validate_git_ref("HEAD").is_ok());

    let primary = Path::new("/repo");
    let mut wave = WaveSpec {
        wave_id: "wave\u{202E}1".to_owned(),
        base_ref: "HEAD".to_owned(),
        worktree_root: Path::new("/worktrees/w1").to_path_buf(),
        target_dir_root: Path::new("/targets/w1").to_path_buf(),
        shared_additive_paths: Vec::new(),
        forbidden_paths: Vec::new(),
        lanes: vec![LaneSpec {
            name: "lane-a".to_owned(),
            branch: "feat/a".to_owned(),
            owned_paths: vec!["crates/ef-a/".to_owned()],
            cargo_package: None,
            description: "a".to_owned(),
        }],
    };
    assert!(validate_wave_spec(&wave, primary).is_err());

    wave.wave_id = "wave-1".to_owned();
    wave.lanes[0].branch = "feat/\u{2063}a".to_owned();
    assert!(validate_wave_spec(&wave, primary).is_err());

    wave.lanes[0].branch = "feat/a".to_owned();
    wave.lanes[0].owned_paths = vec!["crates/ef-\u{180E}a/".to_owned()];
    assert!(validate_wave_spec(&wave, primary).is_err());

    wave.lanes[0].owned_paths = vec!["crates/ef-a/".to_owned()];
    assert!(validate_wave_spec(&wave, primary).is_ok());
}

#[test]
fn relative_repo_path_rejects_escape_and_drive_prefixes() {
    for bad in [
        "",
        "/etc/passwd",
        "C:\\Windows\\System32",
        "crates/../secret",
        "crates\\ef-a",
        "crates/ef\0a",
    ] {
        assert!(
            validate_relative_repo_path(bad).is_err(),
            "expected path rejection for {bad:?}"
        );
    }
    assert!(validate_relative_repo_path("crates/ef-swarm-worktree/src/lib.rs").is_ok());
}
