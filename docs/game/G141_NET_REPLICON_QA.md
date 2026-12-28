# Network and Replicon Transport Extended QA

## Scope

- Crates: `crates/ef-net-transport`, `crates/ef-replicon-transport`
- Added tests (zero runtime/Cargo edits):
  - `crates/ef-net-transport/tests/g141_net_transport_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
  - `crates/ef-replicon-transport/tests/g141_replicon_transport_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

### `ef-net-transport`
- Frame codec rejects truncated headers, bad magic, unsupported protocol versions, out-of-range seats, oversized `payload_len` (`> MAX_PAYLOAD_BYTES`), and single-bit payload corruption.
- `validate_replay_window_seq` rejects zero, duplicate, and out-of-window sequences while accepting `u64::MAX` progression safely.
- `build_4seat_reconnect_bundle` projects owner hand/face-down state exclusively to the reconnecting seat and scrubs all library and opponent hidden zones.
- `FaultInjector` emits identical drop/duplicate/reorder decisions and stats for identical seeds.

### `ef-replicon-transport`
- Seat-filter bitmasks reject reserved bits (`InvalidSeatMask`), cross-seat recipients (`CrossSeatLeak`), and out-of-range seats (`InvalidSeatIndex`).
- Replication window and per-tick packet rate helpers clamp cleanly and conserve `admitted + throttled == requested` even at `u32::MAX`.
- Envelope framing rejects zero/oversized frame and seat limits, truncated buffers, and tampered control frames; `AuthTable` rejects missing or mismatched seat tokens.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-net-transport -p ef-replicon-transport -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-net-transport -p ef-replicon-transport --all-targets -- -D warnings`: PASS (0 warnings, 0.44s)
- `cargo test -j 2 --offline --locked -p ef-net-transport -p ef-replicon-transport --lib --tests`: PASS (`75/75`: `ef-net-transport` `39/39` [0, 0, 2, 3, 3, 3, 4, 24]; `ef-replicon-transport` `36/36` [0, 4, 3, 3, 9, 2, 15])
- `python3 scripts/check_wall.py`: PASS (`3549` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=3`
