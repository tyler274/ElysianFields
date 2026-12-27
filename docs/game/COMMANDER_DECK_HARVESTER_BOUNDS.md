# Commander Deck Harvester Bounds

Offline-safe batch quota clamping, deterministic duplicate deck-key rejection,
rate-limit token-bucket conservation, and exact disposition accounting for
`ef-commander-deck-harvester`.

## Invariants

- **Batch quota clamp**: `clamp_batch_quota_pure` clamps requested quotas to
  `[MIN_HARVESTER_BATCH_QUOTA (1), MAX_HARVESTER_BATCH_QUOTA (1024)]`.
- **Rate-limit bucket conservation**: `RateLimitBucket` (`capacity` clamped to
  `1..=1024`) guarantees `available <= capacity`, exact refill conservation
  (`eff_available + added == next_available`), and exact consume conservation
  (`next_available + 1 == eff_available` on consume, `0` when empty).
- **Deterministic deduplication**: `canonical_deck_key` normalizes
  `(HarvestSource, source_id)` pairs to lowercase ASCII and rejects empty,
  whitespace, control, non-ASCII, colon, or backslash keys.
  `HarvesterBatchGuard` stores accepted keys in a `BTreeSet`.
- **Exact accounting**: Every submitted candidate produces exactly one
  disposition (`Accepted`, `Duplicate`, `RejectedQuota`, `RejectedRateLimit`,
  or `RejectedInvalidKey`), conserving
  `accepted + duplicate + total_rejected == submitted`. Counter overflow fails
  closed with `HarvesterBoundsError::CounterOverflow`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`HARVESTER_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_quota_clamp_and_rate_bucket_conservation`
- `kani_harvester_accounting_and_quota_invariants`
