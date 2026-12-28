# G140 Replicon 4-Seat Transport Security and Rate-Limit QA

Integration test suite in
`crates/ef-replicon-transport/tests/g140_replicon_4p_security_qa_tests.rs`
covering hidden-information isolation, authentication anti-spoofing, and
bounded packet rate admission for a 4-seat Commander pod.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `four_seat_bitmask_projection_matrix_blocks_all_cross_seat_and_reserved_leaks` | All `(owner, mask)` pairs (`0..=5 x 0..=255`) | Filtered mask never grants opponent or reserved bits; invalid masks and out-of-range seats fail closed |
| `four_seat_loopback_ws_projection_isolates_private_zones_and_blocks_spoofing` | `AuthTable` + `LoopbackWsServerTransport` (4 peers) | Each seat receives strictly its own private-zone secret even under `0xFF` broadcast request; unknown/duplicate tokens, `PodFull`, spoofed sender seats, and post-close sends fail closed |
| `four_seat_tick_rate_admission_conservation_and_window_bounds` | `admit_tick_packets_bounded_pure` + window/cap clamps | Monotonic clamping; `admitted + throttled == requested`, `sent + admitted == next_sent`, `next_sent <= cap`, `u32::MAX` saturation safety |
| `framing_bounds_fail_closed_for_four_seat_pod` | `framing` validators and encoder/decoder | Zero seat / zero frame size rejected; oversized payload rejected; out-of-bounds `replicon_channel` rejected |
