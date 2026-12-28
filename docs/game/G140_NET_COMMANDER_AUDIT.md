# G140.476 `ef-net-commander` Audit Report

- **Branch**: `feat/g140-net-commander-audit` (base `63b503a0`)
- **Crate**: `crates/ef-net-commander` (`#![forbid(unsafe_code)]`, 5 source modules)
- **Scope**: `crates/ef-net-commander/src/`, `crates/ef-net-commander/tests/g140_net_commander_audit_tests.rs`, `docs/game/G140_NET_COMMANDER_AUDIT.md`

## Findings & Fixes

1. **Cross-seat covert allegiance leak gap in `verify_snapshot_zero_cross_seat_leak`** (`src/wire_frame_fow_and_reconnect_token_bounds.rs`)
   - Previously checked `pvpve.viewer != snapshot.viewer` and MTG hand/library redaction, but did not inspect `pvpve.seats` for `RedactedAllegianceView::SelfCovertRaccoon` belonging to another seat.
   - Added `WireFrameBoundsError::CrossSeatCovertLeak { viewer, leaked_seat }` and fail-closed validation rejecting any `SelfCovertRaccoon` entry where `seat != snapshot.viewer`.
2. **Unbounded audit and error logs on `AuthoritativeServerState`** (`src/server.rs`, `src/lib.rs`)
   - `command_log` and `last_errors` previously appended unconditionally on every accepted or rejected command (including repeated unauthenticated/unauthorized spam), creating an unbounded heap-growth DoS vector.
   - Added `MAX_COMMAND_LOG_ENTRIES = 4_096` and `MAX_ERROR_LOG_ENTRIES = 1_024` (re-exported from `lib.rs`) and `push_bounded` eviction so both logs drop oldest entries cleanly and even trim pre-oversized vectors back to cap without panicking.
3. **Non-ASCII punctuation in `crates/ef-net-commander/src/protocol.rs`** (`src/protocol.rs:86`)
   - Replaced `U+2013` en-dash in the `step_or_phase` doc comment (`CR 500-514`) so all files under `crates/ef-net-commander/` are 100% pure ASCII.
4. **Regression tests added** (`tests/g140_net_commander_audit_tests.rs`)
   - `bounded_error_and_command_logs_drop_oldest_entries_at_cap`: verifies cap enforcement, FIFO eviction, and trimming of pre-oversized logs.
   - `fow_verifier_rejects_cross_seat_covert_allegiance_leak`: verifies self-view allowed, loyalist-view allowed, tampered cross-seat `SelfCovertRaccoon` rejected with `CrossSeatCovertLeak`, and serde round-trip.
   - `all_command_variants_reject_cross_seat_spoofing_without_state_mutation`: confirms all four `CommanderNetCommand` variants fail closed on seat mismatch without mutating `politics_votes`, `command_log`, or public table state.
   - `wire_frame_and_token_edge_boundaries_fail_closed`: checks frame-size cap +/-1, `next_seq = 0`, `usize::MAX` seat index, single-bit flips at bytes 0 and 31, and length +/-1 token rejections.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs`; zero `unsafe` blocks, zero `.unwrap()`/`.expect()`/`panic!` in `src/`.
- Both zero-escape `#[cfg(kani)]` harnesses intact (`proof_wire_frame_cap_and_strict_monotonic_seq`, `proof_constant_time_token_eq_exact`; `NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT == 2`; zero proof assumption escapes).
- `WireSequenceTracker` guards `seat_idx >= MAX_POD_SEATS` before indexing and only advances watermark after validation succeeds.
- `plugin.rs` `spawn_public_table_state` is idempotent and `sync_public_table_state` avoids redundant writes.
- No `Cargo.toml`/`Cargo.lock` edits, no spoiler tokens, no `/home/` or `/tmp/` literal paths, no AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-net-commander -- --check`: PASS
- `cargo clippy -j 2 -p ef-net-commander --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-net-commander --lib --tests --offline --locked`: PASS (`18/18` passed: `0` unit, `4` `g140_net_commander_audit_tests`, `3` `g140_net_commander_qa_tests`, `8` `net_commander`, `3` `wire_frame_fow_and_reconnect_token_bounds_tests`)
- `python3 scripts/check_wall.py`: PASS (`3420` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
