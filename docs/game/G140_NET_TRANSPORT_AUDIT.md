# G140 Net Transport Audit

Hardening audit for `crates/ef-net-transport/src/`:

## Findings & Fixes
1. **Unbounded out-of-order buffer DoS (`fault.rs`)**: Added `MAX_REORDER_BUFFER_LEN = 1_024` in `ReorderReceiver::ingest_packet` so speculative future frames beyond the cap are rejected (`invalid_frames_rejected` incremented) while `seq == next_expected_seq` is always accepted so stalled streams can drain and recover.
2. **Unchecked `FOUR_SEATS[viewer_seat]` panic (`pod.rs`)**: Replaced direct indexing in `verify_pvpve_frame_redaction` with `FOUR_SEATS.get(viewer_seat)` returning `Err(TransportError::InvalidSeatId { .. })`.
3. **Verified invariants**: Zero non-ASCII bytes across all `src/*.rs`, fail-closed `EFNT` magic/version/seat/length/checksum validation in `codec.rs`, `FaultInjector` deterministic clean/moderate/harsh profiles, and intact zero-escape Kani harnesses in `commander_reconnect_privacy.rs`.
4. **Regression tests (`tests/g140_net_transport_audit_tests.rs`)**: 3 tests covering `ReorderReceiver` cap & drain recovery, codec bad-magic / oversized / truncated-stream rejection, clean `FaultInjector`, `SeqReplayValidator`, and out-of-range `viewer_seat` handling in `verify_pvpve_frame_redaction`.
