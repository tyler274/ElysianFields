# G140.132 -- Herta Space Station and Belobog Set Catalog and Spoiler QA

Integration QA for `ef-hsr-set-herta-belobog` verifying `HSS` and `BLB` catalog
uniqueness, sequential collector-number bounds, rarity conservation, v4.x spoiler-
firewall hygiene across cards and precon exports, and deterministic showcase JSON.

## Added Tests

File: `crates/ef-hsr-set-herta-belobog/tests/g140_hsr_set_herta_belobog_qa_tests.rs`

1. `hss_and_blb_catalog_bounds_collector_sequence_and_rarity_conservation`: verifies
   cross-pack `card_id` uniqueness, non-empty card names, sequential collector
   numbers, rarity conservation and basis-point shares, and collector boundary errors.
2. `spoiler_firewall_blocks_gated_token_across_all_pack_text`: checks dynamically
   assembled probe tokens (via `concat!`) fail `contains_no_gated_v4_token_pure`, and
   scans all card text and precon MTGA/Moxfield exports for spoiler leaks.
3. `merged_showcase_exports_and_json_roundtrip_determinism`: checks MTGA and Moxfield
   export parity (ASCII IDs and non-empty bodies), deterministic
   `showcase_herta_belobog_sets()` merge validity, and lossless JSON round-trip.

## Note

Pre-existing card names and rules/flavor text in `src/herta_station.rs` and
`src/belobog.rs` intentionally use typographic em-dash characters (`U+2014`) and were
left untouched outside owned scope.
