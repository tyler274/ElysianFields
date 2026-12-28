# G140 Deep Audit: `ef-swarm-worktree`

Ticket: `DAB-2863` (`[G140.525]`)
Branch: `feat/g140-swarm-worktree-audit` (off `4743e2bd`)
Crate: `crates/ef-swarm-worktree`

## Scope

Full security, bounds, overflow/underflow, determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of all 11 source files in `crates/ef-swarm-worktree/src/`:

- `lib.rs`, `main.rs`, `git.rs`, `spawn.rs`, `gc.rs`, `cargo_union.rs`, `hygiene.rs`, `integrate.rs`, `manifest.rs`, `status.rs`, `worktree_lease_and_path_bounds.rs`.

No edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or any other crate. Zero external dependencies were added. Both zero-escape `#[cfg(kani)]` harnesses in `src/worktree_lease_and_path_bounds.rs` remain intact.

## Findings and Targeted Fixes

1. **Git option injection across git ref/branch helpers (HIGH)** - `src/git.rs`, `src/integrate.rs`, `src/hygiene.rs`, `src/manifest.rs`
   - Added `git::validate_git_ref(rev)` rejecting empty strings, leading `-`, NUL bytes, `..` ranges, whitespace, and control characters.
   - Enforced `validate_git_ref` in `rev_parse_commit`, `ahead_behind`, `is_ancestor`, `branch_exists`, `diff_name_only` (also passing `--` after range), `hygiene::scan_diff_added_lines` (also passing `--` after range), `manifest::validate_wave_spec` (`base_ref`), and `integrate::integrate_wave` (`target_branch` and every `lane_branches` entry prior to checkout/merge).
2. **WaveSpec lane name, branch, owned_path, and primary-checkout escape guards (HIGH)** - `src/manifest.rs`
   - Fixed `is_safe_segment` to reject `"."` (and `".."`), preventing lane worktrees from aliasing `worktree_root`.
   - Rejected control characters and NUL in `wave_id`.
   - Hardened `lane.branch` checks to reject leading/trailing whitespace mismatch, leading `/`, `//`, `.lock` suffix, `@{`, control chars, NUL, and any whitespace.
   - Rejected absolute Unix paths, leading `\`, Windows drive prefixes (`X:`), and NUL bytes in `lane.owned_paths`.
   - Replaced naive `canonicalize().unwrap_or(...)` in `paths_conflict_with_primary` with `normalize_abs_path`, which anchors relative paths to `current_dir`, canonicalizes the deepest existing ancestor (resolving symlinks even when the target does not yet exist), and lexically collapses `.` and `..` across trailing segments.
3. **Hygiene scanner path traversal, symlink escape, and unbounded reads (HIGH)** - `src/hygiene.rs`, `src/lib.rs`, `src/manifest.rs`, `src/main.rs`
   - Added `MAX_JSON_FILE_BYTES = 16 MiB` and `read_bounded_utf8` using `Read::take(max_bytes + 1)` for `WaveManifest::load`, `CleanRoomPolicy::load` (`MAX_POLICY_JSON_BYTES = 1 MiB`), and CLI `spawn` spec loading.
   - Hardened `hygiene::scan_files` to fail closed BEFORE extension/allowlist skipping on NUL bytes, absolute/drive paths, and `..` segments; enforce `symlink_metadata().is_file()` (skipping symlinks); verify `canonicalize(full).starts_with(canonicalize(root))`; and enforce `MAX_HYGIENE_FILE_BYTES = 16 MiB`.
   - Replaced `current_line += 1` with `current_line.saturating_add(1)` in `scan_diff_added_lines`.
4. **Symlink overwrite guard during Cargo.toml conflict resolution (MEDIUM)** - `src/integrate.rs`
   - Verified `symlink_metadata(&cargo_path).is_ok_and(|m| m.is_file())` before reading or writing `Cargo.toml` during automated conflict resolution.
5. **GC integer overflow and symlink-following removal guards (MEDIUM)** - `src/gc.rs`
   - Replaced `.sum::<u64>()` and `+` for `total_reclaimable_bytes` and `total_reclaimed_bytes` with saturating folds/adds.
   - Switched orphan `target-*` directory filtering from `path.is_dir()` (follows symlinks) to `symlink_metadata(&path).is_ok_and(|m| m.is_dir())`.
6. **Cargo.toml conflict parser out-of-order markers and unsafe member literals (MEDIUM)** - `src/cargo_union.rs`
   - Rejected out-of-order `|||||||` (allowed only in `Ours`) and `=======` (allowed only in `Ours`/`Base`).
   - Rejected empty member strings, backslashes, and control characters in `parse_member_entries`.
7. **UTF-8 char-boundary panic guards (LOW)** - `src/status.rs`, `src/git.rs`
   - Updated `status::short_sha` to slice via `char_indices().nth(8)`.
   - Guarded `git::status_paths` slicing with `is_char_boundary(2) && is_char_boundary(3)`.
8. **Pure-ASCII cleanup (LOW)** - `src/main.rs`
   - Replaced `U+2014` em dash in `ef-worktree showcase` text output with ASCII `-`.

## Regression Tests Added

Added `crates/ef-swarm-worktree/tests/g140_swarm_worktree_audit_tests.rs` (8 tests):

- `git_ref_validation_blocks_option_injection_and_bad_bytes`
- `wave_spec_rejects_dot_lane_bad_refs_abs_paths_and_dotdot_primary_escape`
- `cargo_union_rejects_out_of_order_markers_and_unsafe_member_entries`
- `hygiene_scan_blocks_path_traversal_oversized_policy_and_option_refs`
- `integrate_wave_rejects_option_injecting_branches`
- `status_table_short_sha_handles_multibyte_utf8_without_panic`
- `gc_skips_symlinked_orphan_target_directories` (unix)
- `showcase_cli_text_output_is_pure_ascii`

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-swarm-worktree -- --check`: PASS
- `cargo clippy -j 2 -p ef-swarm-worktree --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-swarm-worktree --lib --tests --offline --locked`: PASS (`42/42`: lib 0, bin 0, `g140_swarm_worktree_audit_tests` 8, `g140_swarm_worktree_qa_tests` 3, `orchestrator_tests` 25, `qa_parallel_worktree_swarm` 4, `worktree_lease_and_path_bounds_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3471 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`DRY Ratchet: PASS`, `Merge Candidates (0)`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room & pure-ASCII scan: `CLEAN_ROOM_BAD_HITS=0` (0 non-ASCII, 0 host paths, 0 proof assumption escapes, 0 ticket IDs in `crates/`, 0 gated v4.x tokens, 0 attribution markers).
