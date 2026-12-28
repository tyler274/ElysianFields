# Herta Space Station & Belobog Set Bounds

Module: `ef_hsr_set_herta_belobog::set_collector_number_and_rarity_bounds`

## Invariants

1. **Sequential collector numbers (`1..=set_size`)**:
   - `parse_collector_number_pure` parses non-empty ASCII decimal collector numbers (`"001"` -> `1`) and rejects empty strings, non-digit bytes, zero, and `u32` overflow.
   - `validate_collector_number_in_bounds_pure` enforces `1 <= set_size <= MAX_SET_COLLECTOR_SIZE` (`1_024`) and `1 <= number <= set_size`.
   - `validate_sequential_collector_numbers` and `validate_sequential_collector_strings` enforce exact completeness (`len == set_size`), uniqueness, and strictly sequential ordering `1..=set_size`.
2. **Rarity distribution conservation**:
   - `RarityDistribution` tracks `ef_hsr_sets::CardRarity::{Common, Uncommon, Rare, Mythic}` with checked `u32` arithmetic.
   - `validate_conservation_pure` guarantees `common + uncommon + rare + mythic == expected_total` with zero overflow.
   - `rarity_share_bps_pure` computes integer basis-point shares (`0..=10_000`) with zero division by zero and zero floating-point math.
3. **Spoiler firewall hygiene**:
   - `contains_no_gated_v4_token_pure` performs a zero-allocation ASCII case-insensitive scan without embedding the literal gated v4.x narrator token in source.

## Verification

- Integration tests cover synthetic edge cases and live `herta_space_station_pack()` and `belobog_jarilo_pack()` card sets.
- `SET_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify collector bounds/stepping and rarity conservation/basis-point clamping.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
