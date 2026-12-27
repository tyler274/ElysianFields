# MTG Card Factory Stat and Mana Bounds

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-mtg-card-factory/src/card_factory_stat_and_mana_bounds.rs`.

## Invariants

- **Mana-value conservation**: `sum_mana_value_checked_pure` sums all 7 pip buckets (`W`, `U`, `B`, `R`, `G`, `C`, generic) with checked `u32` addition. `validate_mana_value_conservation_pure` enforces exact equality with `expected_mv` and `expected_mv <= MAX_TOTAL_MANA_VALUE` (`100`).
- **Creature stat clamping**: `clamp_creature_stats_pure` clamps power and toughness idempotently into `[-20, 99]`. `validate_creature_stats` fails closed outside bounds.
- **Deterministic card-ID uniqueness**: `validate_unique_card_ids` uses `BTreeSet` to reject empty/whitespace-only IDs and duplicates fail-closed.

## Proof Harnesses

- `kani_mana_value_sum_conservation_and_cap` (unconditional, zero assumption escapes)
- `kani_creature_stats_clamp_and_idempotence` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-mtg-card-factory -- --check`
- `cargo clippy -j 2 -p ef-mtg-card-factory --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mtg-card-factory --offline --locked`
- `cargo test -j 2 -p ef-mtg-card-factory --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
