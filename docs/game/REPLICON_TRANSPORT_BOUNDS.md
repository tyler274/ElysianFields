# Replicon Transport: Replication Window & Seat-Filter Bounds

Pure-integer guards for hidden-information seat-filter bitmasks, replication
window clamping, and per-tick packet rate-cap invariants in
`crates/ef-replicon-transport/src/replication_window_and_seat_filter_bounds.rs`.

## Components

- **Hidden-info seat-filter bitmasks (`seat_bit_pure`, `private_zone_allowed_recipients_pure`, `validate_seat_filter_mask_pure`)**:
  Covers a 4-seat Commander pod (`VALID_SEAT_MASK = 0b1111`). Restricts private
  zone recipients strictly to the owning seat bit and fails closed on invalid
  seat indices, reserved bits, or cross-seat recipient bits.
- **Replication window clamping (`clamp_replication_window_pure`)**:
  Enforces `MIN_REPLICATION_WINDOW..=MAX_REPLICATION_WINDOW` (`1..=256`,
  default `32`).
- **Per-tick packet rate caps (`clamp_tick_packet_rate_cap_pure`, `admit_tick_packets_bounded_pure`)**:
  Enforces `MIN_TICK_PACKET_RATE_CAP..=MAX_TICK_PACKET_RATE_CAP` (`1..=512`,
  default `64`) with exact admission conservation (`admitted + throttled == requested`).

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_seat_filter_zero_cross_seat_leak`
- `proof_replication_window_and_tick_rate_cap_bounds`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-replicon-transport -- --check`
- `cargo clippy -p ef-replicon-transport --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-replicon-transport --offline --locked -j 2`
- `cargo test -p ef-replicon-transport --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
