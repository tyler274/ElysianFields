# G140 Audit: `ef-scene-studio`

## Scope

Audited all 9 source files under `crates/ef-scene-studio/src/` (2,797 lines) on branch
`feat/g140-scene-studio-audit` (off `25318374`):

- `lib.rs` (115 lines)
- `gizmo.rs` (272 lines)
- `history.rs` (458 lines)
- `hot_reload.rs` (148 lines)
- `inspector.rs` (245 lines)
- `plugin.rs` (76 lines)
- `scene_doc.rs` (379 lines)
- `scripting.rs` (903 lines)
- `studio_timeline_and_preset_bounds.rs` (201 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Stack-safe iterative DFS in `inspect_scene_hierarchy` (`src/inspector.rs`)**
   - Replaced recursive `visit_dfs` with an explicit stack preserving exact lexicographical DFS order while preventing call-stack overflow on deep parent chains.
   - Guarded `visited`/`doc.nodes` access via `.get(...)` and switched `depth + 1` to `depth.saturating_add(1)`.
2. **Transactional flag commit on `StepBudgetExceeded` (`src/scripting.rs`)**
   - `evaluate_script_event` previously mutated `state.flags` in place during `SetFlag` nodes even when a later node triggered `StepBudgetExceeded`, leaving `state.flags` out of sync with `state.emitted_actions`.
   - Buffered flag mutations in `working_flags` and committed `state.flags = working_flags` only after evaluation completes within budget.
   - Switched `data_input_sources`, `in_degree`, and `steps` increments to `saturating_add(1)`.
3. **Saturating counter hygiene (`src/history.rs`, `src/plugin.rs`)**
   - Switched `limit = doc.nodes.len() + 1` and `visited += 1` in `creates_parent_cycle` and `runtime.processed_events += 1` in `process_pending_script_events` to `saturating_add(1)`.
4. **Pure-ASCII doc-comment cleanup (`src/scene_doc.rs`)**
   - Replaced `U+00B1` with ASCII `+/-` on line 38 so all 9 `src/*.rs` files are strictly pure ASCII.
   - Verified crate-root `#![forbid(unsafe_code)]`, zero production `.unwrap()`/`.expect()`/`panic!`, and both `#[cfg(kani)]` harnesses intact.
   - Left existing `scene_doc.rs::fnv1a_64` untouched to preserve DRY ratchet baseline.

## Regression Tests Added

- `crates/ef-scene-studio/tests/g140_scene_studio_audit_tests.rs` (2 tests, `#![forbid(unsafe_code)]`):
  - `inspect_scene_hierarchy_handles_deep_chain_without_stack_overflow`
  - `script_step_budget_overflow_does_not_partially_commit_flags`

## Offline Verification

- `cargo fmt -p ef-scene-studio -- --check`: PASS
- `cargo clippy -j 2 -p ef-scene-studio --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 5.02s)
- `cargo test -j 2 -p ef-scene-studio --lib --tests --offline --locked`: PASS (23/23: lib 0, `editor_workflow` 6, `g140_scene_studio_audit_tests` 2, `g140_scene_studio_qa_tests` 3, `scene_studio` 10, `studio_timeline_and_preset_bounds_tests` 2)
- `python3 scripts/check_wall.py`: PASS (3460 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 10 files pure ASCII, zero forbidden tokens`.
