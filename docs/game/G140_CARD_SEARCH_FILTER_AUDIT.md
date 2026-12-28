# G140 Card Search Filter Audit

Hardening audit for `crates/ef-card-search-filter/src/`:

## Findings & Fixes
1. **Unbounded parser recursion DoS (`parser.rs`)**: Added `MAX_PARSER_RECURSION_DEPTH = 64` and a depth counter in `Parser` (`enter_nested` / `leave_nested`) guarding nested `(...)` and unary `-` while still allowing sequential non-nested negations beyond 64. Returns `QuerySyntaxErrorKind::UnexpectedToken { token: "<max depth exceeded>" }` (non-breaking).
2. **Pure-ASCII source hygiene (`types.rs`)**: Replaced raw `U+2014` em-dash and `U+2013` en-dash literals in `parse_type_line_parts` with `\u{2014}` and `\u{2013}` escapes so all 13 files in `src/` are 100% pure ASCII with identical runtime behavior.
3. **Accurate unsupported operator diagnostics (`arena_query_parser_and_filter_bounds.rs`)**: Included `<=` in `op_tag` for any `has_le` clause (e.g., `c<=r` now reports `c<=` instead of `c`).
4. **Regression tests (`tests/g140_card_search_filter_audit_tests.rs`)**: 3 tests covering deep-paren / deep-negation stack safety, sequential negations, exact max depth, em/en-dash type lines, mid-character UTF-8 `safe_snippet` clamping, accurate `c<=` error tagging, and non-ASCII rejection.
