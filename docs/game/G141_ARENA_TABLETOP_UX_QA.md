# Arena Tabletop UX Extended QA

## Scope

- Crates: `crates/ef-turn-phase-cinema-ux`, `crates/ef-targeting-arrow-ux`, `crates/ef-stack-trigger-ux`
- Added tests (zero runtime/Cargo edits):
  - `crates/ef-turn-phase-cinema-ux/tests/g141_arena_tabletop_ux_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
  - `crates/ef-targeting-arrow-ux/tests/g141_arena_tabletop_ux_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
  - `crates/ef-stack-trigger-ux/tests/g141_arena_tabletop_ux_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

- **`ef-turn-phase-cinema-ux`**: 12-step CR 500 FSM cycles cleanly and deterministically with digest parity; extra-turn queue caps at `MAX_EXTRA_TURN_QUEUE`; transition duration caps at `MAX_STANDARD_TRANSITION_MS` and collapses to `REDUCED_MOTION_TRANSITION_MS` (`0 ms`) when `reduced_motion == true`; showcase output is deterministic and pure ASCII.
- **`ef-targeting-arrow-ux`**: pure-integer viewport bounds reject inverted rectangles and clamp `i32::MIN`/`i32::MAX` safely; Bezier control points and segment counts clamp cleanly; `ActiveArrowPoolState` enforces `MAX_ACTIVE_ARROWS` and underflow guards; showcase output and digest are deterministic.
- **`ef-stack-trigger-ux`**: split-second gate blocks non-mana pushes; APNAP trigger ordering pushes active seat first so non-active seats resolve first under LIFO; `BoundedLifoStack` enforces `MAX_STACK_DEPTH`; `CostConfig` with `i32::MIN` cost reduction saturates cleanly to `0` generic mana while retaining commander tax; showcase output is deterministic and pure ASCII.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-turn-phase-cinema-ux -p ef-targeting-arrow-ux -p ef-stack-trigger-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-turn-phase-cinema-ux -p ef-targeting-arrow-ux -p ef-stack-trigger-ux --all-targets -- -D warnings`: PASS (0 warnings, 2.11s)
- `cargo test -j 2 --offline --locked -p ef-turn-phase-cinema-ux -p ef-targeting-arrow-ux -p ef-stack-trigger-ux --lib --tests`: PASS (`140/140`: `ef-stack-trigger-ux` `58/58` [0, 0, 3, 3, 3, 4, 2, 43]; `ef-targeting-arrow-ux` `41/41` [28, 0, 2, 5, 3, 3]; `ef-turn-phase-cinema-ux` `41/41` [0, 0, 27, 3, 3, 3, 3, 2])
- `python3 scripts/check_wall.py`: PASS (`3526` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=4`
