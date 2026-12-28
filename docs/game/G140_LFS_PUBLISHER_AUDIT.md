# G140 LFS Publisher Audit (`ef-lfs-publisher`)

## Scope

Audited all 5 source files under `crates/ef-lfs-publisher/src/` on branch `feat/g140-lfs-publisher-audit` (base `71f2309a`).

Modified files:
- `crates/ef-lfs-publisher/src/promoter.rs`
- `crates/ef-lfs-publisher/src/upload_plan.rs`

Added files:
- `crates/ef-lfs-publisher/tests/g140_lfs_publisher_audit_tests.rs`
- `docs/game/G140_LFS_PUBLISHER_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-lfs-publisher/src/lib.rs` (`#![forbid(unsafe_code)]`, pure ASCII)
- `crates/ef-lfs-publisher/src/pack_index.rs` (pure ASCII, length-prefixed FNV-1a index hashing, zero-duplicate delta)
- `crates/ef-lfs-publisher/src/lfs_pointer_oid_and_size_bounds.rs` (`#![forbid(unsafe_code)]`, pure ASCII, both zero-escape `#[cfg(kani)]` harnesses intact)

## Findings and Fixes

1. **Symlink rejection, directory-depth cap, and path hardening (`promoter.rs`)**:
   - Explicitly rejected symlinks inside `source_dir` (`file_type.is_symlink()`) with `LfsPublishError::InvalidPath` before creating destination directories or copying bytes.
   - Bounded recursive directory traversal in `collect_files_recursive` via `MAX_PROMOTE_DIR_DEPTH = 32` to prevent stack overflow on deeply nested trees.
   - Rejected overlapping `source_dir` and `staged_dir` (either path starting with the other), control characters in `source_dir` / `stage_root`, and whitespace or `:` in `virtual_prefix`.
   - Switched `files_copied` increment to `saturating_add(1)`.
2. **Stricter Git ref segment validation (`upload_plan.rs`)**:
   - Rejected remote names equal to `"."` or ending with `"."`.
   - Validated every `/`-separated branch segment so intermediate segments starting with `"."`, ending with `"."`, or ending with `".lock"` (e.g., `foo.lock/bar`, `foo./bar`, `foo/.bar`, `foo/./bar`) fail closed per `git check-ref-format`.

## Verification

- `cargo fmt -p ef-lfs-publisher -- --check`: PASS
- `cargo clippy -j 2 -p ef-lfs-publisher --lib --tests --offline --locked -- -D warnings`: PASS (3.82s)
- `cargo test -j 2 -p ef-lfs-publisher --lib --tests --offline --locked`: PASS (`0` lib + `4` audit + `4` qa + `3` bounds + `6` lfs_publisher = `17 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3402 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
