# G140 MTG Deckbuilder Audit

Scope: `crates/ef-mtg-deckbuilder/src/`

## Findings and Hardening Changes

1. **Saturating multiset accounting in `sideboard.rs`**:
   - Replaced unchecked `+= entry.quantity as usize` in `pool_multiset` and `.sum()` in `remove_copies` with `saturating_add` to prevent overflow panics/wrapping on 32-bit `wasm32` targets when card quantities approach `u32::MAX`.

2. **Saturating analytics arithmetic in `filter.rs`**:
   - Replaced unchecked `+= qty`, `pip_count as usize * qty`, and `u64::from(card.mana_value) * qty as u64` inside `compute_deck_analytics` with `saturating_add` / `saturating_mul`.

3. **Deduplicated `UnknownCard` diagnostics in `decklist.rs`**:
   - Added `seen_unknown` tracking inside `check_copy_limits` (matching `check_known_cards`) so the same unknown card across multiple entries or sections is emitted once instead of duplicated.

4. **Saturating violation counter in `canonical_rule0_validation.rs`**:
   - Switched `ci_violation_count += 1` to `saturating_add(1)`.

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/ef-mtg-deckbuilder/src/`.
- Default `DecklistVisibility` is `Closed` (fail-closed) and `validate_canonical_rule0` redacts both `visible_card_names` and `visible_violation_names` for `Opponent` and `Spectator`.
- Banlist precedence (`house_banned > disable_banlist/unbanned > standard_banned`) and `validate_admin_override_config` printable-ASCII / bounds validation verified clean.

## Regression Tests

- `crates/ef-mtg-deckbuilder/tests/g140_mtg_deckbuilder_audit_tests.rs`:
  - `sideboard_swap_handles_extreme_quantities_without_overflow_panic`
  - `deck_analytics_saturates_extreme_quantities_and_stays_finite`
  - `validate_deck_legality_deduplicates_unknown_cards_across_sections`
  - `canonical_rule0_closed_visibility_redacts_violations_for_opponent_and_spectator`
