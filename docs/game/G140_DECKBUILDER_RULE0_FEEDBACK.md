# G140 Deckbuilder Rule-0 Legality Feedback Polish

Scope: `crates/ef-arena-deckbuilder-ui` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Root Causes Found

1. **Rule-0 unban masked color-identity violations in collection grid**: `DeckbuilderState::evaluate_collection_card_badge` returned early with `CardLegalityBadge::Rule0Allowed` for standard-banned cards rescued by `disable_banlist()` or `is_unbanned()`, bypassing the commander color-identity check. Meanwhile `compute_legality_view` correctly upgraded off-color rescued cards to `CardLegalityBadge::ColorIdentityViolation`.
2. **Missing `max_mana_value` check in collection grid**: `evaluate_collection_card_badge` omitted the `ov.max_mana_value` check for nonland cards, so Tiny Leaders / custom MV-cap decks showed `LEGAL` in the collection grid and `BANNED` in deck legality diagnostics.

## Fix

- Updated `evaluate_collection_card_badge` in `crates/ef-arena-deckbuilder-ui/src/state.rs` to record `badge = CardLegalityBadge::Rule0Allowed` instead of returning early, then continue checking commander color identity, `ov.max_mana_value` for nonland cards, and restricted status so collection rows and active deck legality diagnostics stay in exact parity.
- Added `crates/ef-arena-deckbuilder-ui/tests/g140_rule0_legality_parity_tests.rs` covering format switching (`Commander` -> `TinyLeaders` -> `Sandbox`), Rule-0 unban/house-ban atomicity, off-color standard-banned unbans, MV cap updates, and the full 8-case `resolve_banlist_badge` precedence matrix.
