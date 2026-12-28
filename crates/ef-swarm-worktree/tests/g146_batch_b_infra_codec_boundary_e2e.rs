//! G146 Batch B E2E coverage for `ef-swarm-worktree`: git ref control/BiDi
//! injection rejection and relative repo path traversal bounds.

#![forbid(unsafe_code)]

use ef_swarm_worktree::git::validate_git_ref;
use ef_swarm_worktree::validate_relative_repo_path;

#[test]
fn swarm_worktree_rejects_bidi_refs_and_path_traversal() {
    for bad_ref in [
        "",
        "-option",
        "main..dev",
        "main\u{200B}",
        "main\u{202E}",
        "main\x07",
    ] {
        assert!(validate_git_ref(bad_ref).is_err(), "bad ref: {bad_ref:?}");
    }
    assert!(validate_git_ref("feat/g146-clean-ref").is_ok());

    for bad_path in ["", "/abs/path", "../escape", "crates/../secret", "a\0b"] {
        assert!(
            validate_relative_repo_path(bad_path).is_err(),
            "bad path: {bad_path:?}"
        );
    }
    assert!(validate_relative_repo_path("crates/ef-swarm-worktree/src/lib.rs").is_ok());
}
