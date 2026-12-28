# G140.154: `ef-commander-matchmaker` QA Verification

## Scope
Integration QA suite in `crates/ef-commander-matchmaker/tests/g140_commander_matchmaker_qa_tests.rs` exercising the public API of `ef-commander-matchmaker` with zero source edits and zero new dependencies.

## Verified Invariants
- **Bracket Matching Bounds, Elo Spread, and Pod Size Conservation**:
  - `QueueEntry::new` fails closed on blank player IDs and brackets outside `MIN_BRACKET..=MAX_BRACKET` (`1..=5`).
  - `MatchmakerConfig::allowed_elo_spread` expands monotonically with wait ticks; `compute_pod_bracket_spread_pure` computes exact `(min, max, spread)`.
  - Matching a 5-player queue with one bracket outlier seats exactly 4 matched players and leaves the outlier queued (`seated + remaining == enqueued`).
- **Queue Cancel/Aging and Segregated Pod Capacity Guards**:
  - `dequeue` cleanly removes queued entries and fails closed on duplicate cancellation without underflow; `advance_ticks` increments wait ticks deterministically.
  - `SegregatedPodQueue` strictly isolates Ante, visibility, and override-digest keys, enforces `MAX_SEGREGATED_QUEUE_CAPACITY` fail-closed, and saturates aging at `u64::MAX`.
- **Determinism, Pure ASCII, and JSON Round-Trip**:
  - Identical `MatchmakerQueue` setups yield identical `digest_fnv1a64()`, `digest_hex()`, pure-ASCII JSON round-trips, and identical matched pods.
  - `showcase_commander_matchmaker()` and `showcase_commander_matchmaker_json()` are byte-identical, pure ASCII, and round-trip cleanly.
