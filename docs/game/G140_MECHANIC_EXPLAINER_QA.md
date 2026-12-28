# G140.147 Mechanic Explainer QA

## Scope

Adds integration QA coverage in
`crates/ef-mechanic-explainer/tests/g140_mechanic_explainer_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Lookup completeness, alias normalization & unknown fallback** (`keyword_lookup_completeness_alias_normalization_and_unknown_fallback`):
  - All catalog entries (`mechanic_count()`) have unique non-empty IDs, resolve identically by ID, display name, and trimmed uppercase query, and sanitize to pure ASCII across all `ExplainDepth` tiers.
  - Unknown keywords return `None` from `get`/`explain`, empty results from `search_mechanics`, and zero tooltips from `explain_card`.
- **Nested DAG, depth bounds & ASCII glossary** (`nested_explainer_dag_ascii_glossary_and_depth_bounds_hold`):
  - `is_dag_strictly_acyclic()` holds; all `NUM_COMMANDER_EXPLAINER_NODES` rule cards resolve by index and key with pure-ASCII titles and summaries; out-of-range index/key return `None`.
  - Tooltip recursion depth caps, CR citation number checks, ASCII truncation, and all rejection-code coach snapshots satisfy pure-ASCII bounds.
- **Deterministic catalog digest & search ranking** (`showcase_catalog_digest_and_search_ranking_are_deterministic`):
  - Repeated `showcase_mechanic_explainer()` calls produce identical non-zero `catalog_digest` values and lossless JSON round-trips.
  - Case-insensitive `search_mechanics` queries (`"flying"` vs `"FLYING"`) produce identical ranked results.
