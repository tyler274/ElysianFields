# G140 Arena Playable Slice Audit

## Scope

Audited all 6 source files under `crates/ef-arena-playable-slice/src/`:

- `lib.rs`, `session.rs`, `swarm_clarity.rs`, `schedule_audit.rs`, `bevy_plugin.rs`, `slice_turn_and_legal_action_bounds.rs`
- Checked OOM/allocation caps, integer overflow/saturation, `.unwrap()`/`.expect()`/`panic!`, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani proof integrity.
- Did not add any duplicate hash helpers (reused existing `crate::fnv1a_update`).

## Findings and Fixes

1. **Unbounded `token_count` allocation cap and `id_base` arithmetic** (`session.rs`):
   - Added `MAX_PLAYABLE_FRAME_TOKENS` (`10_000`) and rejected `token_count > MAX_PLAYABLE_FRAME_TOKENS` in `build_playable_table_frame` with `PlayableSliceError::InvalidConfig`, preventing OOM panics from callers such as `RunPlayableSliceEvent`.
   - Switched `id_base` and derived object/stack/arrow ID offsets to `saturating_mul` / `saturating_add` so `match_index = u32::MAX` cannot overflow.
   - Switched `steps_completed` increment in `run_tutorial_walkthrough` to `saturating_add`.
2. **Removed non-test `.expect()` in public API** (`lib.rs`):
   - In `run_playable_arena_slice_showcase_json`, replaced `.expect(...)` with `.map_err(serde::ser::Error::custom)?` to keep the public signature intact while failing cleanly without panicking.
   - Re-exported `MAX_PLAYABLE_FRAME_TOKENS` from `lib.rs`.
3. **Saturating diagnostic counters** (`schedule_audit.rs`, `swarm_clarity.rs`):
   - Switched `spawn_systems_run`, `observer_systems_run`, `spawned_this_frame`, and `cpu_overhead_bps` increments to `saturating_add`.
4. **Verified clean**:
   - `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, zero `.unwrap()`/`panic!`/`unsafe` in production paths, and both zero-escape `#[cfg(kani)]` harnesses in `slice_turn_and_legal_action_bounds.rs` remain intact.

## Verification

Added `crates/ef-arena-playable-slice/tests/g140_arena_playable_slice_audit_tests.rs` (3 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-arena-playable-slice -- --check`
- `cargo clippy -j 2 -p ef-arena-playable-slice --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-playable-slice --lib --test g140_arena_playable_slice_audit_tests --test g140_arena_playable_slice_qa_tests --test slice_turn_and_legal_action_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
