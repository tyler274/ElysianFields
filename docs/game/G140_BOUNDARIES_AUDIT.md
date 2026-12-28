# G140 Deep Audit: `ef-boundaries`

## Scope

Deep security, bounds, overflow/underflow, determinism, pure-ASCII, and
clean-room audit of `crates/ef-boundaries` (`#![forbid(unsafe_code)]`, workspace
architecture boundary verifier for headless purity, cross-product isolation,
client secret scanning, and native health bridge restrictions).

Audited files:
- `crates/ef-boundaries/src/lib.rs`
- `crates/ef-boundaries/src/boundary_clamp_and_zone_bounds.rs` (untouched; 2 Kani harnesses preserved)

## Findings and Fixes

1. **Bounded, symlink-safe file reads and deterministic scanning (`src/lib.rs`)**:
   - Added and exported `MAX_BOUNDARY_FILE_BYTES = 16 * 1024 * 1024` (16 MiB)
     and private `read_bounded_utf8` using `fs::symlink_metadata` (`is_file()`)
     plus `Read::take(MAX_BOUNDARY_FILE_BYTES + 1)`.
   - Replaced `fs::read_to_string` in `load_workspace_manifests`,
     `scan_dir_for_secrets`, and `scan_dir_for_mobile_ui_health_bridges`,
     switched directory traversal to `symlink_metadata` so symlinks are never
     followed into cycles or outside the workspace root, and sorted directory
     entries via `sorted_dir_paths` for deterministic violation ordering.
   - Added `is_safe_member_rel_path` in `load_workspace_manifests` rejecting
     empty, null-containing, absolute, or parent-traversal (`..`) workspace
     member entries.

2. **Package-alias (`package = "..."`) dependency resolution (`src/lib.rs`)**:
   - Previously, `parse_effective_dependencies` recorded only the TOML key,
     allowing renamed dependencies such as `engine = { package = "bevy" }` or
     `[dependencies.engine]\npackage = "bevy"` to bypass headless,
     cross-product, and persistence checks.
   - Added `extract_package_field` and resolved inline, multiline, and table
     `package = "..."` aliases to their canonical crate name when auditing and
     evaluating default-enabled optional `bevy` dependencies.

3. **Non-weak default feature forwarding and parser hardening (`src/lib.rs`)**:
   - Updated `parse_default_enabled_deps` to recognize non-weak feature
     forwarding (`bevy/std`, `dep:bevy/std`) while continuing to ignore weak
     dependencies (`bevy?/std`).
   - Updated `strip_toml_comment` to respect TOML single-quoted literal
     strings, replaced `count_char`'s truncating `as i32` cast with
     `i32::try_from(...).unwrap_or(i32::MAX)`, and switched `brace_depth`
     updates to `saturating_add` / `saturating_sub`.

## Regression Tests Added

Added `crates/ef-boundaries/tests/g140_boundaries_audit_tests.rs`
(3 tests, `#![forbid(unsafe_code)]`, pure ASCII):
- `package_alias_dependencies_are_resolved_for_boundary_checks`
- `non_weak_default_feature_forwarding_activates_optional_bevy`
- `load_workspace_manifests_rejects_traversal_member_paths`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-boundaries -- --check`: PASS
- `cargo clippy -j 2 -p ef-boundaries --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-boundaries --lib --tests --offline --locked`: PASS (9/9 total: 0 lib, 2 `boundary_clamp_and_zone_bounds_tests`, 3 `g140_boundaries_audit_tests`, 4 `workspace_boundaries`)
- `python3 scripts/check_wall.py`: PASS (3496 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Direct External Deps: 0`, `Merge Candidates: 0`)
- Pure-ASCII and clean-room scan across `crates/ef-boundaries/**/*.rs`: PASS
