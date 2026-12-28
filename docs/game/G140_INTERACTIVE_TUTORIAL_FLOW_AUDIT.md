# G140 Audit: `ef-interactive-tutorial-flow`

- **Crate**: `crates/ef-interactive-tutorial-flow`
- **Branch**: `feat/g140-interactive-tutorial-flow-audit`
- **Scope**: `src/` hardening + pure-ASCII cleanup + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Unbounded `undo_stack` growth (`src/engine.rs`)**:
   - `push_undo_checkpoint` appended a full `BoardSnapshot` clone on every mistake pause or step advance with no upper bound.
   - Added `pub const MAX_UNDO_STACK_LEN: usize = 64;` and drained oldest entries once the cap is reached so repeated mistake clicks remain bounded in memory.

2. **Non-saturating arithmetic (`src/engine.rs`)**:
   - Replaced raw subtraction/addition on `opponent_life` / `player_life` in `apply_board_mutation` with `saturating_sub` / `saturating_add`.
   - Replaced `(power - bt).max(0)` in `compute_lethal_preview` with `power.saturating_sub(bt).max(0)` to prevent signed `i32` overflow on extreme stat values.

3. **Non-finite `f32` guards (`src/bevy_plugin.rs`, gated behind `bevy-plugin` feature)**:
   - `TutorialSpotlightAnchor::new` previously used `radius.max(0.05)`, which propagates `NaN` and `INFINITY`. Sanitized `world_pos` (falling back to `Vec3::ZERO`) and clamped finite `radius` to `[0.05, 100.0]` (falling back to `0.05` when non-finite).
   - `process_tutorial_events` now resets non-finite `pulse_phase_rad` to `0.0` before advancing with `.rem_euclid(std::f32::consts::TAU)`.
   - `draw_tutorial_spotlight_gizmos` skips anchors with non-finite `world_pos` or `radius` and checks computed `radius` / `arrow_start` finiteness before issuing gizmo calls.

4. **Non-ASCII characters in `src/engine.rs` (11 lines) and `src/chapters.rs` (9 lines)**:
   - Replaced all `U+2014` em dashes in coach/mistake strings and `U+2500` box-drawing comment separators with pure ASCII `-` / ` - `.

5. **Clean-room & static checks**:
   - Confirmed `#![forbid(unsafe_code)]` at crate root (`src/lib.rs`).
   - Confirmed zero `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!` / `unreachable!` in `src/`.
   - Verified `src/commander_onboarding_lessons.rs` remains untouched with zero assumption-escape primitives.
   - Kept existing `Fnv64` helper untouched so DRY ratchet counts remain flat.

## Verification

- Added `crates/ef-interactive-tutorial-flow/tests/g140_interactive_tutorial_flow_audit_tests.rs` covering:
  - Bounded `undo_stack` eviction at `MAX_UNDO_STACK_LEN` under repeated mistakes and clean pop to `TutorialError::NothingToUndo`.
  - Pure-ASCII and spoiler-firewall checks across all 5 chapter specs, titles, subtitles, completion messages, step prompts, hints, CR refs, and opponent follow-up events (gated token synthesized via XOR at runtime).
  - Pure-ASCII mistake recovery explanations and undo message checks, plus non-target `InspectCombatPreview` with unknown IDs.
  - `from_save` clamping when `active_step_index == usize::MAX`.
- Note: `src/bevy_plugin.rs` is gated behind the optional `bevy-plugin` feature and was audited statically; default-feature gates were executed offline.

Exact gate results recorded in final verification run:
- `cargo fmt -p ef-interactive-tutorial-flow -- --check`: PASS
- `cargo clippy -j 2 -p ef-interactive-tutorial-flow --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-interactive-tutorial-flow --lib --tests --offline --locked`: PASS
- `python3 scripts/check_wall.py`: PASS
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS
