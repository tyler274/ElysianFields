# G140 Diff GUI Audit

## Scope

Audited all source files under `crates/ef-diff-gui/src/`:
- `lib.rs`
- `a11y_audit.rs`
- `diff_pane_and_region_bounds.rs`
- `script_replay.rs`
- `snapshot.rs`
- `suite.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, or `diff_pane_and_region_bounds.rs` (and its two zero-escape Kani harnesses remain intact).

## Findings and Fixes

1. **False-negative diffing on mode/guidance changes and duplicate `node_id`s (`src/snapshot.rs`)**
   - `diff_gui_snapshots` ignored `active_mode` and `guidance_level` when comparing snapshots, and silently discarded duplicate `node_id` entries via `or_insert`.
   - Added `<tree>` field comparisons for `active_mode` and `guidance_level`, and keyed node maps by `(node_id, occurrence_index)` so duplicate nodes are reported as `Added` / `Removed` / `Changed`.

2. **Non-ASCII em-dash in tooltip formatting (`src/snapshot.rs`)**
   - Replaced the `U+2014` em-dash in `format_guidance_tooltip` with ASCII `-` so all `src/*.rs` files are strictly pure ASCII.

3. **Delimiter-injection hash collisions (`src/snapshot.rs`, `src/script_replay.rs`, `src/suite.rs`)**
   - Added `push_len_prefixed` in `snapshot.rs` and applied it across `compute_tree_hash`, `compute_trace_hash`, and `run_gui_diff_suite` hash payloads to prevent delimiter-injection collisions between distinct snapshots, traces, or scenarios.

4. **Non-finite `f32` drag delta & unbounded script action count (`src/script_replay.rs`)**
   - `run_gizmo_drag_undo_check` accepted `NaN` and `+/-Inf` deltas (where `snapped_x.abs() > 1e-6` evaluates `false` for `NaN`, bypassing the parity assertion). Added an upfront `delta.is_finite()` check returning `DiffGuiError::SceneParity`.
   - Added `MAX_SCRIPT_ACTIONS = 10_000` in `replay_gui_script` and switched `Vec::with_capacity` to `saturating_add(1)`.

5. **Zero-width/BiDi clinic-leak obfuscation and missing `role` check (`src/a11y_audit.rs`)**
   - Extended `audit_gui_snapshot_a11y` leak scanning to include `node.role` and stripped zero-width/BiDi formatting characters before matching `CLINIC_LEAK_TOKENS`.

6. **Saturating counters (`src/suite.rs`)**
   - Switched `count_consecutive_diffs`, `diff_entries_detected`, and `total_a11y_violations` accumulation to `saturating_add`.

## Regression Tests

Added `crates/ef-diff-gui/tests/g140_diff_gui_audit_tests.rs`:
- `diff_gui_snapshots_detects_mode_guidance_and_duplicate_node_ids`
- `compute_tree_hash_prevents_delimiter_injection`
- `replay_gui_script_rejects_non_finite_gizmo_delta_and_oversized_scripts`
- `a11y_audit_catches_zero_width_obfuscated_clinic_leak_and_role_field`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`) and in the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `.unwrap()`, zero `.expect()`, zero `panic!`, zero `unsafe`, zero Kani assumption escapes.
- No new duplicate hash helpers introduced (existing `snapshot::fnv1a_64` retained to avoid editing `Cargo.toml`).
