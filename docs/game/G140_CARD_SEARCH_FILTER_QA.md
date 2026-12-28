# G140 Card Search/Filter Query Parser and Predicate QA

Integration QA suite added at
`crates/ef-card-search-filter/tests/g140_card_search_filter_qa_tests.rs`
exercising `ef-card-search-filter` public APIs under default features and
`wasm32`.

## Verified Invariants

1. **Query Parser Structural & Arena Clause Bounds**:
   - Exercises `validate_query_bounds` fail-closed errors (`QueryTooLong`,
     `NestingTooDeep`, `UnbalancedParenClose`, `UnbalancedParenOpen`,
     `UnterminatedQuote`, `TooManyTokens`).
   - Checks `check_arena_query_caps_pure` and `parse_arena_query` rejection of
     excessive mana values (`> 99`), unsupported formats, and non-ASCII input.
2. **5-Bit WUBRG Color-Identity Soundness & Predicate Filtering**:
   - Validates `parse_wubrg_ci_mask`, `card_matches_commander_ci_checked`
     rejection of reserved bits outside `0..=0x1F`, `check_ci_and_mv_pure`,
     `evaluate_arena_query` sorted matching IDs, and `search_cards` filtering.
3. **Order-Independent Result Digests & Showcase Determinism**:
   - Confirms `compute_sorted_result_digest_hex` is invariant to ordering and
     duplicates, and verifies `showcase_card_search_filter()` / JSON output are
     deterministic and pure ASCII.
