# Net Commander: Wire-Frame, FoW Redaction & Reconnect Token Bounds

Hard bounds for authoritative multiplayer Commander network frames, per-seat
fog-of-war snapshot verification, and constant-time reconnect token comparison
in `crates/ef-net-commander/src/wire_frame_fow_and_reconnect_token_bounds.rs`.

## Components

- **Wire-frame cap & monotonic sequence (`validate_wire_frame_pure`, `WireSequenceTracker`)**:
  Enforces `1..=65_536` byte payload bounds (`MAX_COMMANDER_WIRE_FRAME_BYTES`) and
  strictly increasing per-seat sequence numbers (`next_seq > prev_seq`) across a
  4-seat pod (`MAX_POD_SEATS = 4`).
- **Fog-of-war snapshot verifier (`is_zone_visibility_safe`, `verify_snapshot_zero_cross_seat_leak`)**:
  Confirms consistent `viewer` IDs across wrapper, `mtg_view`, and optional
  `pvpve_view`; rejects any public opponent hand (`CrossSeatHandLeak`) or any
  public library (`LibraryLeak`, CR 401.2).
- **Constant-time reconnect token comparison (`constant_time_token_eq_32_pure`, `constant_time_token_eq_pure`, `verify_reconnect_token`)**:
  Branchless XOR-accumulator comparison over fixed 32-byte tokens (`RECONNECT_TOKEN_LEN = 32`)
  with strict length enforcement and zero early exit on byte mismatch.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_wire_frame_cap_and_strict_monotonic_seq`
- `proof_constant_time_token_eq_exact`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-net-commander -- --check`
- `cargo clippy -p ef-net-commander --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-net-commander --offline --locked -j 2`
- `cargo test -p ef-net-commander --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
