# G140.424: `ef-arena-gui-e2e` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-arena-gui-e2e/src/` for panics, integer overflow/underflow, narrowing casts, unbounded read buffers, config validation, redaction integrity, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`projection.rs` (`project_table_view`, `project_match_summary`, `project_local_player`, `project_card_view`)**:
   - Guarded empty `snapshot.seats` in `project_table_view` via `empty_table_view(snapshot)` instead of indexing `snapshot.seats[0]`.
   - Switched `cmd_dealt` summation in `project_match_summary` from unchecked `.sum::<u16>()` to `.fold(0u16, u16::saturating_add)` and clamped `rank` with `u8::try_from`.
   - Switched `available_mana` addition in `project_local_player` to `.saturating_add(...)`.
   - Switched `card.plus_one_counters as i32` in `project_card_view` to `i32::try_from(...).unwrap_or(i32::MAX)`.
2. **`harness.rs` (`start_with_setup`, `disconnect_and_reconnect_seat`, `send_rogue_raw_bytes`)**:
   - Rejected zero `max_payload_bytes` and zero `timeout` in `LoopbackPodHarness::start_with_setup` with `E2eError::InvalidConfig`.
   - Bounded rogue-socket read accumulation in `send_rogue_raw_bytes` to `max_payload_bytes * 2 + 256` bytes.
   - Replaced 2 raw `U+2014` em dashes in comments with ASCII `-`.
3. **`adapter.rs` (`player_to_wire_seat`)**:
   - Clamped `player.0.saturating_sub(1)` to `u8::MAX` before casting to `u8`.
4. **`showcase.rs` (`run_arena_gui_e2e_showcase_json`)**:
   - Replaced `.expect(...)` with `.unwrap_or_else(|_| "{}".to_owned())`.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
- All 8 `src/*.rs` files are now 100% pure ASCII with zero raw Unicode dashes.
- Both zero-escape `#[cfg(kani)]` harnesses in `e2e_step_and_assertion_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-arena-gui-e2e/tests/g140_arena_gui_e2e_audit_tests.rs` (4 tests):
- `project_table_view_handles_empty_seats_without_panic`
- `player_to_wire_seat_saturates_large_ids`
- `harness_rejects_zero_payload_cap_and_zero_timeout`
- `project_match_summary_saturates_commander_damage_sum`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-arena-gui-e2e -- --check`
- `cargo clippy -j 2 -p ef-arena-gui-e2e --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-gui-e2e --lib --test g140_arena_gui_e2e_audit_tests --test g140_arena_gui_e2e_qa_tests --test complex_board_e2e_qa_tests --test e2e_step_and_assertion_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
