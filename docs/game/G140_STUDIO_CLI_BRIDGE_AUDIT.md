# G140 Studio CLI Bridge Audit

Crate: `crates/ef-studio-cli-bridge`
Scope: `src/`, `tests/g140_studio_cli_bridge_audit_tests.rs`, `docs/game/G140_STUDIO_CLI_BRIDGE_AUDIT.md`
Base commit: `bea1ecda`

## Findings and Fixes

1. **Bounded `--scene-file` loading (`src/pipeline.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_SCENE_FILE_BYTES = 8 MiB`.
   - Replaced unbounded `fs::read_to_string(path)` in `run_inspect_scene` with `read_scene_file_bounded`, which checks `metadata.len()` fail-closed and reads at most `MAX_SCENE_FILE_BYTES + 1` bytes via `Read::take` to prevent TOCTOU oversized reads before JSON parsing.
2. **Upper bounds for image, atlas, and sample-rate inputs (`src/pipeline.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_ART_DIMENSION_PX = 4096`, `MAX_ATLAS_DIMENSION_PX = 8192`, and `MAX_SAMPLE_RATE_HZ = 192_000`.
   - Rejected `art_width`/`art_height` and `thumb_width`/`thumb_height` above `MAX_ART_DIMENSION_PX`, `max_atlas_dim` outside `1..=MAX_ATLAS_DIMENSION_PX`, and `sample_rate_hz` above `MAX_SAMPLE_RATE_HZ`.
3. **Blank `set_code` guard on `bake-assets` (`src/pipeline.rs`)**:
   - Added `args.set_code.trim().is_empty()` validation in `run_bake_assets` matching `run_check_card_bundle`.
   - Left `execute_workflow_internal` unchanged so blank `set_code` still fails at `check_card_bundle` and rolls back `inspect_scene` and `validate_rig` as asserted by `tests/studio_cli_bridge_tests.rs`.
4. **Bare filename parent handling (`src/pipeline.rs`)**:
   - Filtered `path.parent()` with `!p.as_os_str().is_empty()` in `StagingTracker::write_file` and `execute_workflow_internal` (`manifest_out`) so bare filenames do not fail `fs::create_dir_all("")`.
5. **Saturating arithmetic hardening (`src/pipeline.rs`)**:
   - Widened `art_bytes` summation to `u64` with `saturating_add`.
   - Switched `key_art_bundles`, `vrm_rigs_baked`, `emitted`, and `out.key_art_bundles + out.vrm_rigs_baked` to `saturating_add`.
6. **Preserved invariants**:
   - Crate-root `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, and both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/ipc_frame_and_timeout_bounds.rs` remain intact.

## Tests Added

`crates/ef-studio-cli-bridge/tests/g140_studio_cli_bridge_audit_tests.rs` (3 tests):
- `inspect_scene_rejects_oversized_scene_file`
- `bake_assets_and_check_card_bundle_enforce_bounds_and_set_code`
- `showcase_artifact_is_deterministic_ascii_and_free_of_gated_tokens`

## Verification

- `cargo fmt -p ef-studio-cli-bridge -- --check`: PASS
- `cargo clippy -j 2 -p ef-studio-cli-bridge --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-studio-cli-bridge --lib --tests --offline --locked`: 28 passed, 0 failed (`0` unit, `3` `g140_studio_cli_bridge_audit_tests`, `3` `g140_studio_cli_bridge_qa_tests`, `2` `ipc_frame_and_timeout_bounds_tests`, `20` `studio_cli_bridge_tests`)
- `python3 scripts/check_wall.py`: 3468 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
