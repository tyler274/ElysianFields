# G140 Commander Dedicated Server QA

Integration QA suite `crates/ef-commander-dedicated-server/tests/g140_commander_dedicated_server_qa_tests.rs`
validates three pure in-process contracts through the public API of
`ef-commander-dedicated-server` (`#![forbid(unsafe_code)]`, pure ASCII, zero live socket binds):

1. **Cloud pod lifecycle config, capacity, reconnect grace, and handoff digest**:
   Verifies `CloudPodLifecycleConfig::validate()` rejecting zero/oversized limits, pod slot
   capacity and duplicate ID enforcement, non-monotonic tick rejection, inclusive reconnect
   grace boundaries and expiration, idle eviction sparing connected pods, forward-only
   `SIGTERM` drain, and deterministic 16-hex-char `handoff_digest_hex`.
2. **Admission gate banlist parity, `Closed` visibility redaction, and Ante consensus**:
   Verifies case- and order-independent `compute_admission_banlist_hash`, strict owner/host-only
   exposure under `DecklistVisibility::Closed`, unanimous-only Ante activation with zero
   starter/design risk, canary-free spectator snapshots, and fail-closed rejection of mismatched
   banlist hashes, duplicate seats, and out-of-range seats.
3. **Anti-replay sequence window and showcase determinism**:
   Verifies rejection of zero, duplicate, stale, and out-of-window jump packets around the
   64-slot sliding window, plus repeat equality and JSON round-tripping of
   `showcase_dedicated_server()`.
