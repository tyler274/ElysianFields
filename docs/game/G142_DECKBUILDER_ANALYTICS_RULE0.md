# G142.22: Deckbuilder Live Analytics & Rule-0 Instant Diff Preview

## Scope

Strictly additive pure-Rust enhancements with zero `Cargo.toml` or `Cargo.lock` edits:

1. **`crates/ef-mtg-deckbuilder`** (`src/filter.rs`, re-exported from `src/lib.rs`):
   - `ManaCurveBucket` and `build_mana_curve_buckets`: builds 8 mana-value buckets (`0..=6`, `7+`) with exact integer basis-point shares (`0..=10_000`) and deterministic lowest-bucket tie-breaking for the mode (`is_peak`).
   - `ColorIdentityPipsSummary` and `compute_color_identity_pips_summary`: reports ordered WUBRG pip totals, basis-point pip shares, union `active_color_mask` across recognized commander and mainboard cards (including lands), `colorless_nonland_cards`, `multicolor_nonland_cards`, `land_cards`, and `nonland_cards`.
   - `DeckAnalyticsPreview` and `compute_deck_analytics_preview`: wraps `compute_deck_analytics` with histogram buckets, `peak_mana_value_bucket`, `pips_summary`, `land_share_bps`, and `unknown_cards`.

2. **`crates/ef-format-ruleset-engine`** (`src/rule0_presets_and_diff.rs`, re-exported from `src/lib.rs`):
   - `Rule0InstantDiffPreview`, `diff_effective_rulesets`, and `preview_rule0_override_diff`: computes a non-mutating, order-independent delta between a base `FormatRuleset` and a proposed `LobbyRulesetOverride` (or between two `EffectiveRuleset` states).
   - Reuses `apply_ruleset_override`, `EffectiveRuleset::from_base`, `normalize_card_name`, and `evaluate_starter_floor_pure` to emit normalized `added_bans` / `removed_bans` / `added_restrictions` / `removed_restrictions`, policy deltas (starting life, decklist visibility, ante mode, forged variant policy), starter-deck floor impact, compatibility hash change flags, and a single-line ASCII `summary_line`.
   - Fails closed on invalid override inputs by propagating `RulesetError`.

## Regression Tests

- `crates/ef-mtg-deckbuilder/tests/g142_deckbuilder_analytics_qa.rs` (3 tests)
- `crates/ef-format-ruleset-engine/tests/g142_rule0_diff_preview_qa.rs` (3 tests)

## Verification Summary

- `cargo fmt -p ef-mtg-deckbuilder -p ef-format-ruleset-engine -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-deckbuilder -p ef-format-ruleset-engine --all-targets -- -D warnings`: PASS (0 warnings, 0.57s)
- `cargo test -j 2 --offline --locked -p ef-mtg-deckbuilder -p ef-format-ruleset-engine --lib --tests`: PASS (`94/94`: `ef-format-ruleset-engine` `58/58` [lib 0, `custom_banlist_and_color_identity_bounds_tests` 2, `g140_format_ruleset_engine_audit_tests` 4, `g140_format_ruleset_engine_qa_tests` 3, `g141_custom_lobby_ruleset_qa` 6, `g142_rule0_diff_preview_qa` 3, `purple_team_security_tests` 6, `rule0_conflict_and_parity_gate_tests` 2, `rule0_presets_and_diff_tests` 3, `ruleset_engine_tests` 29]; `ef-mtg-deckbuilder` `36/36` [lib 19, `canonical_rule0_validation_tests` 2, `commander_legality_and_admin_override_tests` 2, `g140_mtg_deckbuilder_audit_tests` 4, `g140_mtg_deckbuilder_qa_tests` 3, `g142_deckbuilder_analytics_qa` 3, `rule0_diagnostics_tests` 3])
- `python3 scripts/check_wall.py`: PASS (`3657 file(s) scanned, 0 violations`)
