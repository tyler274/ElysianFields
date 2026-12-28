# G140 QA Report: `ef-net-commander`

## Scope
Added offline QA integration tests in `crates/ef-net-commander/tests/g140_net_commander_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering wire-frame sequence atomicity, reconnect token validation, live seat fog-of-war leak checks (including PvPvE viewer mismatches and self-library leaks), protocol helper labels, authorization reassignment, and headless Bevy plugin idempotency. Zero `src/` or `Cargo.toml`/`Cargo.lock` edits.

## Test Coverage
1. `wire_sequence_bounds_atomicity_and_token_errors`
   - Verifies `NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT == 2` and `last_seq` out-of-range rejection.
   - Confirms failed frame-size validation (`0` and `MAX_COMMANDER_WIRE_FRAME_BYTES + 1`) does not advance sequence watermarks.
   - Checks `u64::MAX` sequence acceptance followed by replay and `0` wrap-around rejection.
   - Verifies `WireSequenceTracker` and `WireFrameBoundsError` serde JSON round-trips.
   - Rejects invalid expected token length and empty reconnect token slices.
2. `live_seat_snapshots_pass_leak_audit_and_reject_pvpve_mismatch`
   - Exercises the `is_zone_visibility_safe` truth table.
   - Audits all 4 live seat snapshots for determinism and zero cross-seat leaks before and after covert-to-overt betrayal transitions.
   - Confirms tampered PvPvE viewer returns `ViewerMismatch` and self-library exposure returns `LibraryLeak`.
3. `protocol_labels_seat_errors_coop_flag_and_headless_app_idempotency`
   - Verifies `CommanderNetCommand::seat()` and `kind_label()` across all 4 variants.
   - Confirms `BetrayalLobbyRule::PureCoOpOnly` maps to `BetrayalModeFlag::PureCoOp` and rejects betrayal commands with `PvPvERejected`.
   - Verifies registered client pointing to an absent engine seat fails closed with `UnknownSeat`, and client reassignment immediately enforces the new seat binding.
   - Confirms `build_headless_net_app` maintains exactly one `PublicTableEntity` across repeated updates.

## Observations
- No bugs requiring `src/` changes were found.
