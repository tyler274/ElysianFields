# G140.130 HSR Planar Expansion QA

## Scope

Adds integration QA coverage in
`crates/ef-hsr-planar-expansion/tests/g140_hsr_planar_expansion_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API, zero literal gated tokens):

- **Catalog bounds, set counts & Path tagging** (`planar_catalog_bounds_set_counts_and_path_tagging_hold`):
  - Exact `60` cards (`15` per set across `BLB`, `XZA`, `AMC`, `AEC`), `416` combined unique IDs with base `356`-card catalog, `0` duplicates.
  - All card names, rules text, IDs, and Path tags are non-empty pure ASCII; mana values, 5-bit WUBRG masks, and book gates stay bounded.
- **Spoiler Firewall & fail-closed validation** (`spoiler_firewall_gates_books_and_rejects_synthesized_breaches`):
  - `filter_cards_for_book` grows monotonically across Books `1..=4` up to `60`.
  - Runtime-synthesized (XOR-decoded) gated token is neutralized by `scrub_planar_text` across Books `1..=4` and rejected by `validate_expansion_against_base` (`SpoilerFirewallBreach`).
  - Out-of-range book gates (`InvalidSpoilerGate`) and malformed mana costs (`InvalidManaCost`) fail closed.
- **Ornament audit, balance analytics & digest determinism** (`ornament_audit_balance_summary_and_catalog_digest_are_deterministic`):
  - `audit_planar_expansion_catalog` and `audit_planar_ornaments` produce identical 16-hex-char digests under input reversal.
  - `validate_expansion_against_base` produces reproducible `catalog_hash`; `analyze_expansion_balance` covers all `60` cards across `4` sets.
  - Invalid WUBRG masks and excessive ornament stat bonuses fail closed with typed violations.
