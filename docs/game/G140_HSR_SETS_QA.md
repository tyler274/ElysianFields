# G140.137: HSR Master Set Registry, Expansion Partition & Spoiler QA

Scope: headless pure-Rust QA coverage for `crates/ef-hsr-sets` verifying master
set sizes, `PlanarSetId` partition exclusivity, ASCII display normalization,
commercial narrator fallback guards, Penacony draft pod determinism, Book 1-4B
Spoiler Firewall gating, and deterministic audit digests.

## Covered Invariants

1. **Master Registry Sizes & Planar Partitioning** (`master_set_registry_sizes_uniqueness_and_planar_partition`)
   - Verifies exact counts across `herta_space_station_set`, `jarilo_vi_set`,
     `penacony_full_set`, `penacony_set2`, `xianzhou_luofu_set`, `amphoreus_set`,
     `all_planar_expansion_records`, and `all_hsr_card_records`.
   - Verifies `PlanarSetId::ALL` partitions `all_hsr_card_records()` with zero overlap
     and `full_catalog()` matches `audit_all_hsr_sets().unique_spec_ids`.

2. **ASCII Normalization, Bounds & Voice Fallback Guards** (`ascii_display_normalization_bounds_and_voice_fallback_guards`)
   - Verifies `ascii_safe_display_text` borrows pure ASCII and converts typographic
     glyphs and unknown codepoints cleanly.
   - Verifies WUBRG mask, P/T, and MV bounds at extreme integer values, and verifies
     `validate_card_voice_fallback` locks `HSR_SETS_COMMERCIAL_NARRATOR_UUID` for blank
     or cloned cues while flagging mismatched non-cloned overrides.

3. **Penacony Draft Determinism & Config Guards** (`penacony_draft_simulation_determinism_and_config_guards`)
   - Verifies identical seeds yield identical pod reports conserving seats, deck size,
     and leftover cards, and rejects zero-seat / zero-pack configurations.

4. **Master Audit, Spoiler Firewall & Stats Determinism** (`master_audit_spoiler_firewall_stats_and_digest_determinism`)
   - Verifies `audit_all_hsr_sets()` is clean, pure-ASCII JSON round-trippable, and
     produces identical 16-hex digests across runs.
   - Verifies dynamic probe gating at `HSR_SETS_SPOILER_BOOK_5A_INDEX - 1` vs unlock
     at `HSR_SETS_SPOILER_BOOK_5A_INDEX` (zero literal gated strings).
   - Verifies `planar_expansion_stats()` and `penacony_set_stats()` determinism.

## Verification Files

- `crates/ef-hsr-sets/tests/g140_hsr_sets_qa_tests.rs`
- `docs/game/G140_HSR_SETS_QA.md`
