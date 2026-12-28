# G140.156 QA: `ef-commander-tcp-net`

Clean-room integration QA suite verifying `EFNT` wire frame caps, malformed
frame rejection, uniform constant-time reconnect token error handling, and
deterministic serialization invariants.

## Test File

- `crates/ef-commander-tcp-net/tests/g140_commander_tcp_net_qa_tests.rs`

## Coverage

1. `wire_frame_caps_nesting_depth_and_malformed_rejection`: verifies exact
   `MAX_PAYLOAD_BYTES` acceptance and `max + 1` rejection, byte-by-byte partial
   streaming reads in `try_pop_frame` with trailing frame preservation, header
   error variants (`FrameTooShort`, `UnsupportedVersion`, `InvalidSeatId`,
   `InvalidChannelId`), bit-flip checksum detection in both header prefix and
   payload, `MAX_JSON_NESTING_DEPTH` ignoring quoted/escaped braces while
   rejecting over-nested JSON, `validate_display_text` control/zero-width/BiDi
   filtering, and `validate_frame_header_before_alloc` ceiling clamping.
2. `uniform_reconnect_token_rejection_and_header_seat_guard`: verifies over a
   live loopback `127.0.0.1:0` server that empty, oversized, same-length mutated,
   and unassigned-seat reconnect attempts all return the identical uniform
   error string (backed by `constant_time_eq` inside `server.rs`), header seat
   mismatches fail closed, and valid reconnect resumes with isolated state.
3. `deterministic_wire_serialization_checksum_and_keepalive_invariants`:
   verifies byte-identical encoding, FNV-1a checksum parity, and round-trip
   decoding across core `WireMessage` variants, pure-ASCII `ClientNetEvent` JSON
   round-trips, `KeepaliveConfig` validation bounds, and `ResumeCursorGuard`
   window edge acceptance and replay/stale/zero rejection.
