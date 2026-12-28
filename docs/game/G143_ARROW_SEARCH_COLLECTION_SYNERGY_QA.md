# Wave G143 Lethal Arrow Fix, Search, Collection, and Synergy QA (`DAB-3036`)

Targeted bug fix and QA audit across `ef-arena-table-ux`,
`ef-card-search-filter`, `ef-deck-collection-manager`, and
`ef-commander-synergy-graph` on branch
`feat/g143-arrow-search-collection-synergy` (base `d3d3ba4e`). Zero
`Cargo.toml`, `Cargo.lock`, or rules file edits were made.

## Bug Fixed

- `crates/ef-arena-table-ux/src/arrows_and_inspector.rs` (`build_arrow_set`):
  under `ArrowFilterMode::HoveredOrActiveOnly`, the predicate previously checked
  `arrow.is_highlighted || matches_hover || (hovered_id.is_none() && arrow.is_lethal)`,
  which silently hid unhighlighted lethal arrows whenever the player hovered
  another object. Simplified to
  `arrow.is_highlighted || arrow.is_lethal || matches_hover` so lethal threats
  always remain visible.
- Regression test: `crates/ef-arena-table-ux/tests/g143_lethal_arrow_hover_qa.rs`
  (`#![forbid(unsafe_code)]`, 1 test):
  `hovering_non_lethal_object_keeps_unhighlighted_lethal_arrow_visible`.

## New QA Test Suites

1. `crates/ef-card-search-filter/tests/g143_search_filter_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `query_bounds_reject_overflow_unbalanced_parens_and_unterminated_quotes`:
     validates `MAX_QUERY_BYTES`, `MAX_QUERY_TOKENS`,
     `MAX_QUERY_NESTING_DEPTH`, unbalanced paren errors, unterminated quote
     rejection, and escaped-quote acceptance.
   - `wubrg_ci_masks_and_sorted_result_digests_are_sound_and_deterministic`:
     checks `is_valid_ci_mask`, `parse_wubrg_ci_mask`,
     `card_matches_commander_ci_checked(commander_mask, card_mask)`,
     `parse_arena_query` non-ASCII rejection, order-independent sorted digest
     equality, and deterministic `search_cards`.

2. `crates/ef-deck-collection-manager/tests/g143_collection_vault_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `duplicate_protection_and_wildcard_crafting_conserve_balances`: verifies
     constructed (`4`) and Commander singleton (`1`) duplicate overflow to vault
     progress, `InsufficientWildcards` / `PlaysetCapExceeded` fail-closed
     crafting, and zero mutation on rejected craft.
   - `vault_persistence_roundtrip_digest_and_starter_provenance_lock`: checks
     `to_json`/`from_json` digest preservation, malformed JSON rejection,
     `SoulboundStarter` immunity, and the 1-deck starter floor check in
     `can_stake_or_trade`.

3. `crates/ef-commander-synergy-graph/tests/g143_synergy_graph_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `graph_limits_saturated_bps_and_weight_validators`: verifies
     `MAX_SYNERGY_NODES`, `MAX_SYNERGY_EDGES`, `MAX_SYNERGY_TRAVERSAL_STEPS`,
     weight validators, and saturated `0..=10_000` BPS combo scoring.
   - `bounded_graph_detects_cycles_duplicates_unknown_endpoints_and_step_caps`:
     covers 3-node cycle detection, duplicate node/edge, self-loop, unknown
     endpoint, out-of-bounds weight, step budget enforcement,
     insertion-order-independent `ordered_nodes` / `canonical_digest`, and
     deterministic `showcase_commander_synergy_graph()` verification.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-arena-table-ux -p ef-card-search-filter -p ef-deck-collection-manager -p ef-commander-synergy-graph -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-arena-table-ux -p ef-card-search-filter -p ef-deck-collection-manager -p ef-commander-synergy-graph --all-targets -- -D warnings`: pass (`0` warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-table-ux -p ef-card-search-filter -p ef-deck-collection-manager -p ef-commander-synergy-graph --lib --tests`: pass (`176/176` total, `0` failed, `0` ignored)
  - `ef-arena-table-ux`: `33/33` (lib `0`, `ascii_snapshot_tests` `2`, `bevy_plugin_tests` `0`, `complex_board_clarity_ux_tests` `3`, `g140_arena_table_ux_audit_tests` `2`, `g140_arena_table_ux_qa_tests` `3`, `g142_card_hover_explainer_qa` `4`, `g143_lethal_arrow_hover_qa` `1`, `table_ux_tests` `18`)
  - `ef-card-search-filter`: `56/56` (lib `0`, `arena_query_parser_and_filter_bounds_tests` `6`, `commander_lapidary_facets_tests` `2`, `g140_card_search_filter_audit_tests` `3`, `g140_card_search_filter_qa_tests` `3`, `g141_card_search_qa` `2`, `g143_search_filter_qa` `2`, `query_bounds_and_ci_soundness_tests` `2`, `search_filter` `36`)
  - `ef-commander-synergy-graph`: `39/39` (lib `0`, `bounds_and_cycle_audit_tests` `3`, `g140_commander_synergy_graph_audit_tests` `2`, `g140_commander_synergy_graph_qa_tests` `4`, `g143_synergy_graph_qa` `2`, `synergy_tests` `28`)
  - `ef-deck-collection-manager`: `48/48` (lib `0`, `collection_wildcard_and_filter_bounds_tests` `2`, `g140_deck_collection_manager_audit_tests` `3`, `g140_deck_collection_manager_qa_tests` `3`, `g141_deck_collection_qa` `3`, `g143_collection_vault_qa` `2`, `integration` `30`, `provenance_floor_tests` `2`, `starter_vault_and_lapidary_stash_tests` `3`)
- `python3 scripts/check_wall.py`: pass (`3714 file(s) scanned, 0 violations`)
