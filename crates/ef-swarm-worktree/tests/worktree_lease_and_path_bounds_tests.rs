//! Integration tests for `ef_swarm_worktree::worktree_lease_and_path_bounds`.

use ef_swarm_worktree::{
    DEFAULT_MAX_CONCURRENT_LEASES, MAX_CONCURRENT_LEASES, MAX_RELATIVE_PATH_BYTES,
    MIN_CONCURRENT_LEASES, SWARM_WORKTREE_BOUNDS_KANI_HARNESS_COUNT, WorktreeBoundsError,
    WorktreeLeaseLedger, clamp_max_leases, validate_allowed_repo_path, validate_lease_accounting,
    validate_relative_repo_path,
};

#[test]
fn worktree_lease_cap_and_exact_conservation_hold() {
    assert_eq!(SWARM_WORKTREE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_max_leases(0), MIN_CONCURRENT_LEASES);
    assert_eq!(
        clamp_max_leases(DEFAULT_MAX_CONCURRENT_LEASES),
        DEFAULT_MAX_CONCURRENT_LEASES
    );
    assert_eq!(clamp_max_leases(u32::MAX), MAX_CONCURRENT_LEASES);

    let ledger = WorktreeLeaseLedger::new(2);
    assert!(ledger.is_conserved());
    assert_eq!(
        ledger.release(),
        Err(WorktreeBoundsError::NoActiveLeaseToRelease)
    );

    let l1 = ledger.acquire().expect("first lease");
    let l2 = l1.acquire().expect("second lease");
    assert_eq!(
        l2.acquire(),
        Err(WorktreeBoundsError::LeaseCapExceeded {
            active: 3,
            max_leases: 2,
        })
    );
    let l3 = l2.release().expect("release one");
    assert_eq!(l3.active, 1);
    assert_eq!(l3.released, 1);
    assert_eq!(l3.total, 2);
    assert!(l3.is_conserved());

    assert_eq!(
        validate_lease_accounting(1, 2, 4, 4),
        Err(WorktreeBoundsError::LeaseConservationMismatch {
            active: 1,
            released: 2,
            total: 4,
        })
    );
    assert_eq!(
        validate_lease_accounting(1, u64::MAX, u64::MAX, 4),
        Err(WorktreeBoundsError::LeaseCounterOverflow)
    );
}

#[test]
fn relative_path_sanitation_fails_closed_on_all_hazards() {
    assert_eq!(
        validate_relative_repo_path(""),
        Err(WorktreeBoundsError::EmptyPath)
    );
    let too_long = "a".repeat(MAX_RELATIVE_PATH_BYTES + 1);
    assert_eq!(
        validate_relative_repo_path(&too_long),
        Err(WorktreeBoundsError::PathTooLong {
            len: MAX_RELATIVE_PATH_BYTES + 1,
            max_len: MAX_RELATIVE_PATH_BYTES,
        })
    );
    assert_eq!(
        validate_relative_repo_path("/etc/passwd"),
        Err(WorktreeBoundsError::AbsolutePathForbidden)
    );
    assert_eq!(
        validate_relative_repo_path("C:/windows/system32"),
        Err(WorktreeBoundsError::AbsolutePathForbidden)
    );
    assert_eq!(
        validate_relative_repo_path("crates\\ef-core\\src\\lib.rs"),
        Err(WorktreeBoundsError::BackslashForbidden)
    );
    assert_eq!(
        validate_relative_repo_path("crates/ef-core\0/src/lib.rs"),
        Err(WorktreeBoundsError::NulByteForbidden)
    );
    for bad in ["..", "../foo", "crates/../secret", "crates/.."] {
        assert_eq!(
            validate_relative_repo_path(bad),
            Err(WorktreeBoundsError::ParentTraversalForbidden),
            "expected traversal rejection for {bad}"
        );
    }

    assert_eq!(
        validate_relative_repo_path("crates/ef-swarm-worktree/src/lib.rs"),
        Ok("crates/ef-swarm-worktree/src/lib.rs")
    );
    assert_eq!(
        validate_allowed_repo_path("crates/ef-swarm-worktree/src/lib.rs"),
        Ok("crates/ef-swarm-worktree/src/lib.rs")
    );
    assert_eq!(
        validate_allowed_repo_path("assets/rules/MagicCompRules-20261106.txt"),
        Err(WorktreeBoundsError::ForbiddenPrefixMatched)
    );
}
