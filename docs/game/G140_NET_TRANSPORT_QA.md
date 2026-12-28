# G140.159 Net Transport QA

## Scope

Adds integration QA coverage in
`crates/ef-net-transport/tests/g140_net_transport_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Framing bounds, header validation & error mapping** (`framing_bounds_header_validation_and_error_mapping`):
  - Verifies fixed 36-byte header (`FRAME_MAGIC`, `PROTOCOL_VERSION`), pod seat ID validation (`0..4` and `SERVER_SEAT_ID`), single-frame and multi-frame stream round-trips.
  - Confirms truncated headers, bad magic, unsupported protocol versions, corrupted payload checksums, and oversized `payload_len` (`> MAX_PAYLOAD_BYTES`, `u32::MAX`) fail closed with pure-ASCII errors.
- **Fault injection & replay-window guards** (`fault_injector_clean_mode_and_replay_window_guards_hold`):
  - Verifies `SplitMix64` determinism and `next_bps`/`next_usize` bounds.
  - Confirms `FaultConfig::clean()` delivers all frames in exact order with zero drops/duplicates/reorders.
  - Confirms `SeqReplayValidator` rejects zero, duplicate/replayed, and stale sequences. (Retry/backoff timers live in higher-level socket/client crates.)
- **Chaos soak & showcase digest determinism** (`showcase_chaos_soak_and_report_digest_are_deterministic_and_ascii`):
  - Repeated `run_chaos_soak_seed` and `run_net_transport_showcase()` runs match identically; `compute_report_digest` matches `report_digest`; showcase JSON is pure ASCII.
