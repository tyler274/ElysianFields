# Match Controller Priority Pass Ring and Turn Clock Bounds

Pure-integer, zero-Bevy, `wasm32`-clean invariants for `crates/ef-match-controller/src/priority_pass_and_turn_clock_bounds.rs`.

## Invariants

- **Bounded seat ring**: `MIN_MATCH_SEATS` (`2`) through `MAX_MATCH_SEATS` (`8`), tracked via an 8-bit elimination mask. `next_active_seat_in_ring` skips eliminated seats deterministically and returns `None` if no surviving seat exists or seat count is out of bounds.
- **Consecutive-pass stack/step advance**: `priority_pass_advance_pure` enforces mutual exclusion between stack resolution and step advance, resets consecutive passes on resolution/advance/push, and keeps `next_consecutive_passes < alive_count`.
- **12-step canonical turn cycle**: `TurnStepKind` aligns 1:1 with `parse_step_key` (`ut`, `up`, `dr`, `m1`, `bc`, `da`, `db`, `cd`, `ec`, `m2`, `en`, `cl`), wrapping from `Cleanup` to `Untap` while advancing the active seat and 1-based turn number.
- **Bounded stack depth**: `push_stack_item` rejects pushes exceeding `MAX_STACK_DEPTH_BOUND` (`256`).
- **Exact turn clock conservation**: `SeatClockState` maintains `remaining_secs + elapsed_secs == initial_bank_secs + extension_granted_secs` across ticks and bounded extensions (`MAX_STEP_EXTENSION_SECS = 120`, bank clamped to `15..=3600`).
- **Fail-closed timeout handling**: reaching zero seconds records a strike, marks `timed_out = true`, auto-passes priority, rejects further ticks/extensions with `ClockExhausted`, and eliminates the seat at `MAX_TIMEOUT_STRIKES` (`3`).
- **Digest reuse**: `PriorityClockRing::digest_u64` delegates directly to `crate::replay::fnv1a_64`.

## Proof Harnesses

- `kani_priority_ring_rotation_and_pass_advance_bounds` (unconditional, zero assumption escapes)
- `kani_turn_clock_conservation_and_monotonic_bounds` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-match-controller -- --check`
- `cargo clippy --all-targets --offline --locked -j 2 -p ef-match-controller -- -D warnings`
- `cargo check --target wasm32-unknown-unknown --offline --locked -j 2 -p ef-match-controller`
- `cargo test --offline --locked -j 2 -p ef-match-controller`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
