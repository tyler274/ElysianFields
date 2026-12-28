# G140 Roguelike Core Audit

Crate: `crates/ef-roguelike-core`
Scope: `src/`, `tests/g140_roguelike_core_audit_tests.rs`, `docs/game/G140_ROGUELIKE_CORE_AUDIT.md`
Base commit: `b47a6245`

## Findings and Fixes

1. **Crate-root unsafe guard (`src/lib.rs`)**:
   - Added `#![forbid(unsafe_code)]` at the crate root so every module inherits the lint guarantee rather than only `map_dag_and_relic_synergy_bounds.rs`.
2. **ASCII hygiene (`src/lib.rs`, `src/party.rs`, `src/run.rs`)**:
   - Replaced 4 non-ASCII en dash characters in doc comments (`2-4p` / `2-4 player` / `2-4 seated`) with pure ASCII hyphens.
3. **Bounds-safe `PlaneMap` and `PlaneIndex` accessors (`src/map.rs`)**:
   - Hardened `PlaneIndex::as_zero_based` with `saturating_sub(1)` to avoid underflow on deserialized `PlaneIndex(0)`.
   - Updated `PlaneMap::plane_nodes`, `entry_node`, and `boss_node` to check `plane.get().checked_sub(1)` and use `.get(idx)` instead of direct slice indexing, preventing panics on tampered or truncated maps.
4. **Snapshot invariant validation (`src/run.rs`)**:
   - Hardened `RoguelikeRunState::from_snapshot_json` to validate `squad_hp.max > 0`, `squad_hp.current <= squad_hp.max`, `protocol.level() <= MAX_THRESHOLD_PROTOCOL`, `ExpeditionMode::CoOp` seat/leader rules via `ExpeditionMode::co_op`, exact `PLANE_COUNT` non-empty planes, valid per-node `PlaneIndex` bounds, and existence of `current_node` in `map`.
5. **Saturating arithmetic hardening (`src/party.rs`, `src/map_dag_and_relic_synergy_bounds.rs`)**:
   - Updated `MapVoteTally::resolve` to use `saturating_add(1)` and `count.saturating_mul(2) > total`.
   - Updated `BoundedRelicInventory::total_stacks` to use `.fold(0u32, u32::saturating_add)`.
6. **Preserved intentional contracts**:
   - Left `RunHpState::apply_damage` / `apply_heal` using `i32::try_from(amount).unwrap_or(i32::MAX)` per the existing documented contract verified by `tests/g140_roguelike_core_qa_tests.rs`.
   - Left `RunRng::gen_range` panic contract on `upper_exclusive == 0` unchanged.
   - Left both unconditional `#[cfg(kani)]` harnesses in `map_dag_and_relic_synergy_bounds.rs` untouched.

## Tests Added

`crates/ef-roguelike-core/tests/g140_roguelike_core_audit_tests.rs` (5 tests):
- `plane_map_handles_tampered_planes_and_indices_without_panicking`
- `snapshot_validation_accepts_valid_and_rejects_tampered_states`
- `run_hp_state_respects_documented_i32_delta_clamp`
- `vote_tally_and_relic_inventory_stay_bounded`
- `display_labels_are_ascii_and_free_of_gated_tokens`

## Verification

- `cargo fmt -p ef-roguelike-core -- --check`: PASS
- `cargo clippy -j 2 -p ef-roguelike-core --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-roguelike-core --lib --tests --offline --locked`: 19 passed, 0 failed (`0` unit, `7` `divergent_run`, `5` `g140_roguelike_core_audit_tests`, `5` `g140_roguelike_core_qa_tests`, `2` `map_dag_and_relic_synergy_bounds_tests`)
- `python3 scripts/check_wall.py`: 3457 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
