# Deck Collection Wildcard Conservation & Filter Bounds

Module: `crates/ef-deck-collection-manager/src/collection_wildcard_and_filter_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean guards for copy caps,
duplicate-protection vault progress, wildcard crafting conservation, and
bounded collection search filters.

## Guarantees

1. **Playset/Singleton Caps & Vault Progress**: `apply_copy_with_vault_pure`
   caps owned copies at `4` (constructed) or `1` (Commander singleton) and
   converts every excess duplicate directly into rarity-weighted vault progress.
2. **Wildcard Crafting Conservation**: `craft_with_wildcards` fails closed
   without mutating balances when wildcards are insufficient or when the copy
   cap would be exceeded.
3. **Deterministic Filter Bounds**: `validate_search_filter` and
   `filter_collection_records` enforce `0 <= min_mv <= max_mv <= 20`, 5-bit
   WUBRG masks (`0x00..=0x1F`), rarity equality, and printable ASCII set codes
   (`1..=8` chars), returning sorted unique card IDs.

## Formal Proof Harnesses

- `proof_wildcard_craft_conserves_balance_and_caps_playset` (zero escapes)
- `proof_filter_mv_and_ci_subset_sound` (zero escapes)
