# Card Assets and Card Search Filter Extended QA

## Scope

- Crates: `crates/ef-card-assets`, `crates/ef-card-search-filter`
- Added tests (zero runtime/Cargo edits):
  - `crates/ef-card-assets/tests/g141_card_assets_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)
  - `crates/ef-card-search-filter/tests/g141_card_search_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)

## Verified Invariants

### `ef-card-assets`
- `validate_and_scrub_manifest` enforces `Commercial` fail-closed voice fallback to `CANONICAL_FALLBACK_NARRATOR_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`), preserves preview voices under `NonCommercial`, and scrubs gated Book 1-4B spoiler tokens while permitting Book 5A post-reveal entries.
- `validate_optical_prompt_tags` rejects missing required tags for `EssexCrystal`; `sanitize_card_id` strips path traversal and query characters and emits pure ASCII.

### `ef-card-search-filter`
- `validate_query_bounds` rejects oversized queries, excessive parenthesis nesting depth, too many tokens, unbalanced parentheses, and unterminated quotes; `parse_query` rejects malformed syntax.
- `card_matches_commander_ci_checked` enforces 5-bit WUBRG subset soundness and rejects reserved bits (`0x20`).
- `search_cards` is deterministic across repeats, and `compute_sorted_result_digest_hex` is order-independent.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-card-assets -p ef-card-search-filter -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-card-assets -p ef-card-search-filter --all-targets -- -D warnings`: PASS (0 warnings, 0.43s)
- `cargo test -j 2 --offline --locked -p ef-card-assets -p ef-card-search-filter --lib --tests`: PASS (`77/77`: `ef-card-assets` `23/23` [3, 7, 2, 4, 3, 2, 2]; `ef-card-search-filter` `54/54` [0, 6, 2, 3, 3, 2, 2, 36])
- `python3 scripts/check_wall.py`: PASS (`3565` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=3`
