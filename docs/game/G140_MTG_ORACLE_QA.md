# G140.148: MTG Oracle Parsing, Mana Extraction & Color Identity QA

Scope: headless pure-Rust QA coverage for `crates/ef-mtg-oracle` verifying
bounded mana-cost parsing, oracle-text delimiter/bidi validation, parameterized
keyword extraction, trigger classification, Oracle-to-IR compilation determinism,
AtomicCards color-identity ingestion, and wild showcase catalog conservation.

## Covered Invariants

1. **Mana-Cost Parser Edge Cases & Malformed Rejection** (`mana_cost_parser_edge_cases_caps_and_malformed_rejection`)
   - Verifies empty/whitespace costs yield zero MV and lowercase tokens normalize cleanly.
   - Verifies hybrid (`MAX_HYBRID_PIPS`) and Phyrexian (`MAX_PHYREXIAN_PIPS`) caps,
     malformed pip tokens (`{}`, `{Z}`, `{W/W}`, `{C/P}`, `{1/W}`, `{WU}`), unbalanced /
     nested braces, JSON round-trip, and pure-ASCII error strings.

2. **Oracle Text Bounds, Bidi Guards & Parameterized Keywords** (`oracle_text_bounds_delimiters_bidi_and_parameterized_keywords`)
   - Verifies `MAX_ORACLE_BYTES` / `MAX_ORACLE_LINES` boundaries, forbidden control /
     bidi override (`U+202E`) rejection, and mismatched delimiter detection.
   - Verifies reminder text is stripped before extracting and sorting `Annihilator`,
     `Crew`, `Flying`, `Toxic`, and `Ward`, and rejects parameters above `MAX_KEYWORD_PARAM`.

3. **Trigger Classifier, IR Determinism & AtomicCards Ingestion** (`trigger_classifier_ir_compiler_and_atomic_json_ingestion`)
   - Verifies `classify_oracle_triggers_bounded` length ceiling and JSON round-trip.
   - Verifies `compile_oracle_text` determinism and clause conservation, malformed JSON
     rejection in `ingest_atomic_cards_json`, and W/U/B color-identity derivation.

4. **Wild Showcase Catalog Determinism & Coverage Conservation** (`wild_showcase_catalog_determinism_and_coverage_conservation`)
   - Verifies `wild_showcase_catalog()` returns 26 deterministic cards whose compiled
     oracle coverage satisfies `total_clauses == compiled_clauses + fallback_clauses`
     and finite `0.0..=100.0` percentages.

## Verification Files

- `crates/ef-mtg-oracle/tests/g140_mtg_oracle_qa_tests.rs`
- `docs/game/G140_MTG_ORACLE_QA.md`
