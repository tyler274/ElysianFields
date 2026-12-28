# G140 Arena Deckbuilder UI Filter, Curve, Banlist, and Rule-0 QA

Integration QA summary for `crates/ef-arena-deckbuilder-ui/tests/g140_arena_deckbuilder_ui_qa_tests.rs`.

## Verified Scenarios

1. **Collection filtering & sorting** (`color_mana_type_and_reset_filtering`):
   - Exercises colorless toggle, color pip toggle, inclusive mana-value range, type-line substring filter, commander-only filter, case-insensitive search, deterministic name sort, and `ResetFilters`.
2. **Mana-curve histogram conservation & odds bounds** (`mana_curve_histogram_conservation_and_odds_bounds`):
   - Verifies active deck analytics totals (`total_cards == 100`, nonland curve sum matches spell count).
   - Verifies pure-integer `build_mana_curve_and_odds` preserves `sum(buckets) == nonland_total` and `nonland_total + land_total == total_cards`, and bounds hypergeometric opening-hand odds within `0..=10_000` bps with `at_least_two_lands_bps >= at_least_three_lands_bps`.
3. **Banlist & Rule-0 lobby override legality** (`banlist_and_rule0_lobby_override_legality`):
   - Standard ban rejects `Sol Ring` (`StandardBanned`, `Red`); admin Rule-0 unban restores legality (`LobbyAdminUnbanned`, `Teal`).
   - Admin Rule-0 house ban rejects `Dream Cancel` (`LobbyAdminExtraBanned`, `Amber`); removing it restores legality and commits a JSON-roundtrippable `LobbyAdminCommand`.
   - Non-admin `LobbyRole::Player` cannot mutate Rule-0 house bans.
   - `explain_wubrg_violation` accurately reports off-identity pips (`R` outside `W/U`).
