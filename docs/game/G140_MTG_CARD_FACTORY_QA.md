# G140 MTG Card Factory QA

Scope: `crates/ef-mtg-card-factory` integration test `tests/g140_mtg_card_factory_qa_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **Mana, Stat & Card-ID Bounds**:
   - `sum_mana_value_checked_pure`, `validate_mana_value_conservation_pure`, and `validate_mana_pip_breakdown` enforce exact `MAX_TOTAL_MANA_VALUE` (100) and detect `u32` overflow across every pip bucket (`white`, `blue`, `black`, `red`, `green`, `colorless`, `generic`).
   - `clamp_creature_stat_pure`, `clamp_creature_stats_pure`, `validate_creature_stats_pure`, and `validate_creature_stats` enforce `MIN_CREATURE_STAT..=MAX_CREATURE_STAT` (`-20..=99`) with idempotent clamping.
   - `validate_unique_card_ids` handles empty batches, trims whitespace before deduplication, and rejects empty/whitespace-only or duplicate IDs.
2. **Batch Accounting, Engine Health & Outlier Worklist**:
   - Empty batches produce zeroed counts, vacuous `100.0` coverage percentages, and an empty outlier worklist without panicking.
   - `check_engine_binding_health` confirms mechanics parity checks pass and the CR 727 subgame bridge is ready.
   - Showcase batch counts satisfy `full + partial + outlier == total_cards`, percentages remain in `[0.0, 100.0]`, and `prioritize_outliers` returns tasks sorted by `(priority, card_name)` with non-empty `missing_mechanics`, `cr_refs`, and `suggested_crate`.
3. **Deterministic Hashing & Serialization**:
   - `compile_universal_card_batch_showcase` produces identical `report_hash`, `specs`, and `covered_mechanic_families` across runs.
   - Adding a card blueprint mutates `report_hash` and increments `total_cards`.
   - Serialized `UniversalCardBatchReport` JSON contains no host/temp paths and round-trips cleanly.
