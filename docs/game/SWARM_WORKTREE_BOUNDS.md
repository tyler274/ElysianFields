# `ef-swarm-worktree` Lease and Path Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-swarm-worktree/src/worktree_lease_and_path_bounds.rs`.

## Reused Crate Definitions

- `crate::manifest::DEFAULT_FORBIDDEN_PREFIXES`
- `crate::manifest::is_forbidden_path`

## Guarantees

1. **Lease Cap Clamping and Exact Conservation**: `WorktreeLeaseLedger` clamps
   `max_leases` into `[1, 64]` (default `16`), maintains `active + released == total`
   with checked `u64` math, and fails closed on cap exhaustion, underflow release,
   overflow, or conservation mismatch.
2. **Fail-Closed Relative Path Sanitation**: `validate_relative_path_bytes` rejects
   empty paths, oversized paths (`> 512` bytes), leading `/`, Windows drive prefixes
   (`X:`), backslashes, NUL bytes, and `..` traversal segments.
   `validate_allowed_repo_path` additionally enforces `DEFAULT_FORBIDDEN_PREFIXES`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SWARM_WORKTREE_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_worktree_lease_cap_and_exact_conservation`
- `kani_relative_path_sanitation_fail_closed`
