# G140 Audit Report: `ef-story-duel`

## Scope

- Crate: `crates/ef-story-duel`
- Branch: `feat/g140-story-duel-audit`
- Source files inspected in full:
  - `crates/ef-story-duel/src/lib.rs`
  - `crates/ef-story-duel/src/bot.rs`
  - `crates/ef-story-duel/src/catalog.rs`
  - `crates/ef-story-duel/src/encounter.rs`
  - `crates/ef-story-duel/src/encounter_script_and_checkpoint_bounds.rs`
  - `crates/ef-story-duel/src/pod.rs`
- Added regression test:
  - `crates/ef-story-duel/tests/g140_story_duel_audit_tests.rs`

## Findings and Remediations

1. **HIGH - Missing crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`)**
   - Previously only `encounter_script_and_checkpoint_bounds.rs` enforced `#![forbid(unsafe_code)]`.
   - **Fix**: Added `#![forbid(unsafe_code)]` at crate root (`src/lib.rs`).

2. **HIGH - Missing duplicate seat validation (`src/pod.rs`)**
   - `validate_spec_preflight` did not reject duplicate `PlayerId` entries in `spec.seats`, allowing the `personas` map to silently overwrite earlier seat configurations before reaching turn-order setup.
   - **Fix**: Added `PodError::DuplicateSeatId { seat_id }` and rejected duplicate `seat_id` entries up front in `validate_spec_preflight`.

3. **MEDIUM - Unbounded `max_turns` simulation limit (`src/pod.rs`, `src/lib.rs`)**
   - Callers could pass `u32::MAX` to `run_pod_turn_loop`, causing extreme CPU spin in a single call.
   - **Fix**: Added and re-exported `MAX_SIMULATION_TURNS = 10_000` and `PodError::MaxTurnsExceeded { requested, max_allowed }`, failing closed in `validate_spec_preflight`.

4. **MEDIUM - Cross-volume spoiler-firewall projection blind spot (`src/encounter.rs`)**
   - When a cue hook declared a different `volume_id` from `self.stage3d_volume_id`, `validate_spoiler_firewall` built a `hook_act` with empty `cast` and `scenes`, skipping seat name, commander name, and deck archetype checks under the hook's volume.
   - **Fix**: Unified both projection paths into `build_firewall_projection_for_hooks` so cross-volume early hooks still validate full `cast` and `scenes` metadata alongside that hook's beat and sound event.

5. **MEDIUM - Non-ASCII punctuation across source files (`src/catalog.rs`, `src/encounter.rs`, `src/pod.rs`)**
   - Replaced all 7 em dashes (`U+2014`) in `catalog.rs`, 1 em dash in `encounter.rs`, and 1 en dash (`U+2013`) in `pod.rs` with ASCII `-` so all 6 `src/*.rs` files are pure ASCII.

## Baseline & Formal Invariants

- All 6 source files remain zero-float (except fixed `0.0` stereo pan metadata field passed to `Stage3dAct`), zero `unsafe`, zero production `unwrap`/`expect`/`panic!`, and deterministic (`BTreeMap`/`BTreeSet` only, zero randomness or clocks).
- Both zero-escape `#[cfg(kani)]` harnesses in `src/encounter_script_and_checkpoint_bounds.rs` remain intact.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-story-duel -- --check`
- `cargo clippy -j 2 -p ef-story-duel --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-story-duel --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
