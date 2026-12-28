# G140.518 Audit Report: `ef-sideboard-bo3-ux`

## Scope

Deep code, logic, security, and clean-room audit of `crates/ef-sideboard-bo3-ux`:
- All 11 source files under `src/` inspected (`lib.rs`, `error.rs`, `digest.rs`,
  `types.rs`, `companion.rs`, `legality.rs`, `controller.rs`, `showcase.rs`,
  `bevy_plugin.rs`, `bo3_match_timer_and_swap_audit.rs`,
  `tournament_clock_and_wishboard.rs`).
- All 4 existing zero-escape Kani harnesses left intact.
- Pure-Rust, `#![forbid(unsafe_code)]`, default features only.

## Findings and Fixes

1. **HIGH - Duplicate `cards_in` copy fabrication in `validate_and_apply_guide`**
   (`src/tournament_clock_and_wishboard.rs`):
   - Previously validated each `guide.cards_in` entry against the unmodified
     `pool.sideboard` map without tracking already-consumed copies. Duplicate
     entries referencing the same sideboard card could each pass the check,
     clamping `next.sideboard` to `0` while adding extra copies to
     `next.mainboard` and violating deck-size conservation in release builds.
   - Fix: track remaining original sideboard copies in a cloned
     `remaining_orig_side` map and decrement it per `cards_in` entry. Also
     switched `+= entry.qty` to `saturating_add(entry.qty)` for both `cards_out`
     and `cards_in`.

2. **MEDIUM - Unchecked non-basic singleton violation in `execute_wish_swap`**
   (`src/tournament_clock_and_wishboard.rs`):
   - Moving `out_card` from `main_99` into `next_wish` did not check whether a
     non-basic copy already existed in `next_wish`, allowing a swap to violate
     the singleton invariant checked by `CommanderWishboard::validate`.
   - Fix: reject non-basic `out_card` resulting in quantity `> 1` in
     `next_wish` with `TournamentClockError::WishboardNotSingleton` after
     decrementing `in_card` (preserving basic-land and self-swap behavior).
     Also switched `+= 1` increments to `saturating_add(1)`.

3. **LOW - Checked/saturating `u32` aggregation**
   (`src/types.rs`, `src/controller.rs`):
   - Switched `DeckPool::mainboard_count` and `DeckPool::sideboard_count` from
     `.sum()` to `.fold(0u32, u32::saturating_add)`.
   - Switched `DeckPool::combined_multiset` and `controller::apply_move` from
     `+=` to `saturating_add`.

## Non-Blocking Observations

- `Bo3SideboardController::seat` and `seat_mut` use `.expect(...)` based on the
  invariant established by `Bo3SideboardController::new`; tampered JSON input
  omitting a seat could trigger a panic without changing the public API.
- `showcase.rs` uses `.expect(...)` strictly inside its deterministic showcase
  builder.
- `Bo3SideboardController::from_json` and `companion::parse_mana_symbols` have
  no explicit input-size cap; acceptable for local trusted payloads.

## Verification

- Regression tests added in `tests/g140_sideboard_bo3_ux_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
