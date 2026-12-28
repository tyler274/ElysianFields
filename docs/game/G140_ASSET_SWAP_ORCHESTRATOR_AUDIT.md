# G140.393 `ef-asset-swap-orchestrator` Audit Report

## Scope
Audited all 3 source files in `crates/ef-asset-swap-orchestrator/src/` (`lib.rs`, `main.rs`, `swap_rollback_and_slot_bounds.rs`) with zero `Cargo.toml`/`Cargo.lock` edits and zero changes to existing zero-escape Kani harnesses.

## Findings & Fixes
1. **`src/lib.rs` (`UnifiedAssetSwapRegistry::register`)**:
   - **Path-traversal / NUL `character_id` validation**: Rejected `character_id` containing `..`, `/`, `\`, or `\0` with `OrchestratorError::CleanRoomViolation { field: "character_id", .. }` so synthetic `asset_id`s and `mirror://` refs stay clean.
2. **`src/lib.rs` (`UnifiedAssetSwapRegistry::link_against_index`)**:
   - **Empty slug match**: When `normalize_viewer_slug(&record.model.mirror_slug)` produced an empty string, the first `entry.slug == needle` pass could match an entry with an empty slug. **Fix**: treat empty normalized slugs directly as `MissingInMirror`.
3. **`src/lib.rs` (`UnifiedAssetSwapRegistry::evaluate`)**:
   - **Silently swallowed `build_lifecycle_registry()` error**: Previously, `.unwrap_or_else(|_| AssetLifecycleRegistry::new().readiness_report())` dropped errors (such as duplicate `asset_id`s across companion slots) without emitting a blocker in `Commercial` mode. **Fix**: emit a `SwapBlockingItem` with `code: "lifecycle_registry_error"` so `Commercial` evaluation fails closed.

## Clean Modules Verified
- `src/main.rs`: Pure ASCII, `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!`.
- `src/swap_rollback_and_slot_bounds.rs`: Pure integer, zero floats, `#![forbid(unsafe_code)]`, 2 intact zero-escape `#[cfg(kani)]` harnesses (left untouched).

## Tests Added
- `crates/ef-asset-swap-orchestrator/tests/g140_asset_swap_orchestrator_audit_tests.rs` (3 tests covering path-traversal `character_id` rejection, `lifecycle_registry_error` fail-closed gating on duplicate companion `asset_id`, and empty `mirror_slug` handling in `link_against_index`).
