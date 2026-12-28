# Commander Matchmaker Pod Segregation and Fairness

Pure-Rust, zero-`unsafe`, `wasm32`-clean matchmaking module in
`crates/ef-commander-matchmaker/src/ante_visibility_and_pod_fairness.rs`.

## Guarantees

1. **Strict 4-Player Segregation** (`PodSegregationKey`): Never mixes
   `PodAnteMode::AnteEnabled` with `NoAnte`, differing `PodVisibilityPolicy`
   modes (`Closed`, `CommandersOnly`, `Open`), or differing lobby-admin
   `override_digest` values.
2. **Bounded Queue and Starvation-Free Aging** (`SegregatedPodQueue`):
   Enforces `MAX_SEGREGATED_QUEUE_CAPACITY` (`256`), duplicate rejection,
   `1..=5` bracket validation, and saturating wait-tick aging prioritized
   longest-wait-first.
3. **Deterministic Pod Digests**: Checks bracket spread and seals every pod
   assignment using `ef_core::digest::fnv1a_64` with zero new local hash helpers.

## Verification

- `cargo fmt -p ef-commander-matchmaker -- --check`
- `cargo clippy -j 2 -p ef-commander-matchmaker --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-commander-matchmaker --offline --locked`
- `cargo test -j 2 -p ef-commander-matchmaker --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify key isolation,
saturating wait aging, and bounded bracket spread.
