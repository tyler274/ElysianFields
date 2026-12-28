# G143.9 HSR Cards, Card Factory, and Sets QA Report

Scope: targeted regression QA audit across `crates/ef-mtg-cards`, `crates/ef-mtg-card-factory`, and `crates/ef-hsr-sets`, with zero `Cargo.toml` / `Cargo.lock` edits and zero production code changes required (no defects uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-mtg-cards/tests/g143_mtg_cards_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `evergreen_staples_audit_and_order_independent_digest` -- verifies `audit_evergreen_staples_catalog()` passes with at least 5 basic lands and a 16-char hex digest, and `catalog_order_independent_digest` is invariant under reversed input ordering and matches registry lookups.
  - `wubrg_stat_and_mana_value_bounds_fail_closed` -- verifies 5-bit `WUBRG_MASK_MAX`, `MIN_BOUNDED_STAT..=MAX_BOUNDED_STAT`, `check_mana_value_consistency` (matching, mismatch, exceeding `MAX_BOUNDED_MANA_VALUE`), malformed MTGJSON rejection, and invalid mana symbol rejection.
  - `hybrid_phyrexian_x_and_empty_mana_costs_parse_consistently` -- verifies empty mana cost (`0`), `{X}{2}{W/U}{B/P}` (`4`), and unclosed brace rejection.

- `crates/ef-mtg-card-factory/tests/g143_card_factory_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests):
  - `stat_clamping_mana_conservation_and_unique_card_ids` -- verifies `clamp_creature_stat_pure` / `clamp_creature_stats_pure`, `sum_mana_value_checked_pure` exact sum and `u32::MAX` overflow returning `None`, `validate_mana_value_conservation_pure` cap check, and `validate_unique_card_ids` empty/duplicate rejection.
  - `showcase_batch_covers_all_twelve_bindings_deterministically` -- verifies `canonical_showcase_batch` covers all 12 `MechanicBindingKind` families with deterministic `report_hash`, `check_engine_binding_health()` reports all mechanics checks passing and `subgame_bridge_ready == true`, and `prioritize_outliers` card names are pure ASCII.

- `crates/ef-hsr-sets/tests/g143_hsr_sets_spoiler_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `hsr_sets_sizes_unique_ids_and_planar_expansion_partition` -- verifies exact set sizes for Herta Space Station, Jarilo-VI, Penacony Set 1 & Set 2, Xianzhou Luofu, Amphoreus, `all_planar_expansion_records`, and `all_hsr_card_records` with globally unique IDs and `planar_expansion_stats().total_cards == ALL_HSR_RECORDS_SIZE` (356).
  - `hsr_sets_color_identity_ascii_display_and_spoiler_firewall` -- verifies valid 5-bit WUBRG masks, pure-ASCII display output via `ascii_safe_display_text` across names, rules summaries, ultimates, and boss phases, plus clean deterministic `audit_all_hsr_sets()` (`duplicate_ids == 0`, `empty_metadata_hits == 0`, `invalid_ci_hits == 0`, `out_of_bounds_stat_hits == 0`, `spoiler_hits == 0`).
  - `penacony_draft_config_bounds_and_deterministic_pod_report` -- verifies `simulate_penacony_draft_with_config` rejects `seat_count == 0` and produces identical pod reports for identical seeds.

## Verification Results

- `cargo fmt -p ef-mtg-cards -p ef-mtg-card-factory -p ef-hsr-sets -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-cards -p ef-mtg-card-factory -p ef-hsr-sets --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-mtg-cards -p ef-mtg-card-factory -p ef-hsr-sets --lib --tests`:
  - `ef-hsr-sets`: **35 passed, 0 failed, 0 ignored** (`lib`: 0, `catalog_integrity_and_spoiler_audit_tests`: 2, `g140_hsr_sets_audit_tests`: 2, `g140_hsr_sets_qa_tests`: 4, `g141_hsr_sets_qa`: 4, `g143_hsr_sets_spoiler_qa`: 3, `hsr_sets`: 8, `penacony_full_set`: 5, `planar_expansion`: 7)
  - `ef-mtg-card-factory`: **13 passed, 0 failed, 0 ignored** (`lib`: 0, `card_factory_stat_and_mana_bounds_tests`: 2, `g140_mtg_card_factory_audit_tests`: 3, `g140_mtg_card_factory_qa_tests`: 3, `g141_card_factory_qa`: 3, `g143_card_factory_qa`: 2)
  - `ef-mtg-cards`: **19 passed, 0 failed, 0 ignored** (`lib`: 0, `card_compiler`: 8, `catalog_integrity_audit_tests`: 2, `g140_mtg_cards_audit_tests`: 3, `g140_mtg_cards_qa_tests`: 3, `g143_mtg_cards_qa`: 3)
  - Combined total: **67 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3717 file(s) scanned, 0 violations.`
