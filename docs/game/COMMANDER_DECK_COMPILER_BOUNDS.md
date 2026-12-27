# Commander Deck Compiler: Partner CI & Basic Land Bounds

Module: `crates/ef-commander-deck-compiler/src/partner_ci_and_basic_land_bounds.rs`
Tests: `crates/ef-commander-deck-compiler/tests/partner_ci_and_basic_land_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guards
reusing `ef_format_ruleset_engine` 5-bit WUBRG helpers and
`crate::types::PartnerKind` (zero new local hash helpers).

## Invariants

1. **Partner 5-Bit WUBRG CI Union**:
   - `partner_ci_union_pure` computes a commutative, bounded (`0x00..=0x1F`),
     monotonic union across 1 or 2 commanders.
2. **100-Card Compilation Conservation**:
   - `commander_count in {1, 2}` and
     `commander_count + basic_land_count + non_basic_count == 100`.
3. **Basic Land Unlimited Exception vs Non-Basic Singleton**:
   - Basic lands permit unlimited copies; all non-basic cards permit at most
     `1` copy.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`PARTNER_CI_BASIC_KANI_HARNESS_COUNT == 2`):

1. `verify_partner_ci_union_and_subset_monotonic`
2. `verify_copy_cap_and_100_card_conservation`
