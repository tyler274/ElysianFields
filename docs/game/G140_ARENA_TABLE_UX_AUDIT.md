# G140.388 `ef-arena-table-ux` Audit Report

## Scope
Audited all 9 modules in `crates/ef-arena-table-ux/src/` with zero `Cargo.toml`/`Cargo.lock` edits, zero modifications to existing zero-escape Kani harnesses (`complex_board_clarity_ux.rs`), and default features (no `--features bevy-plugin` build).

## Findings & Fixes
1. **`src/layout.rs` (`ManaPoolSummary::total`)**:
   - **Unsigned `u32` overflow**: `self.white + self.blue + self.black + self.red + self.green + self.colorless` panicked in debug / wrapped in release when summing huge mana pools. **Fix**: chained `.saturating_add(...)`.
2. **`src/clustering.rs` (`next_unique_cluster_id`)**:
   - **Duplicate `cluster_id` at `u64::MAX`**: When `preferred` collided and `max == u64::MAX`, `max.saturating_add(1)` returned `u64::MAX`, colliding with the existing cluster ID. **Fix**: return `max_id + 1` when `max_id < u64::MAX`, otherwise pick the first unused ID from `0..u64::MAX`.

## Clean Modules & Follow-Up Note
- `src/complex_board_clarity_ux.rs`: Pure integer, zero floats, `#![forbid(unsafe_code)]`, 2 intact zero-escape Kani harnesses (left untouched).
- `src/arrows_and_inspector.rs`, `src/hand_and_phase.rs`, `src/lib.rs`, `src/model_3d.rs`, `src/stack_overlay.rs`: 100% pure ASCII, zero `unsafe`, zero `.unwrap()`/`.expect()`/`panic!`.
- **Follow-up (optional `bevy-plugin` feature, unedited here to avoid uncompiled feature edits)**: In `src/bevy_plugin.rs`, `on_cluster_pointer_over`, `on_cluster_pointer_out`, and `on_cluster_pointer_click` increment `state.revision`, which causes `sync_table_cluster_entities` to despawn and respawn every `TableClusterEntity` on hover/click even though `frame.clusters` did not change. Consider separating arrow/selection updates from cluster-entity revision bumps in a `bevy-plugin`-verified follow-up.

## Tests Added
- `crates/ef-arena-table-ux/tests/g140_arena_table_ux_audit_tests.rs` (2 tests covering `ManaPoolSummary::total` saturation and unique `cluster_id` allocation when `u64::MAX` is occupied).
