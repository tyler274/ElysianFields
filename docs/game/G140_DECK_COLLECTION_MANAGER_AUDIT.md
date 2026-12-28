# G140.415 `ef-deck-collection-manager` Audit Report

## Scope
Audited all 11 modules in `crates/ef-deck-collection-manager/src/` with zero `Cargo.toml`/`Cargo.lock` edits, zero new duplicate hash helpers, and zero modifications to existing zero-escape Kani harnesses (`collection_wildcard_and_filter_bounds.rs`, `starter_vault_and_lapidary_stash.rs`).

## Findings & Fixes
1. **`src/types.rs` (`VaultDeck::{playable_card_count, total_card_count, land_count}`)**:
   - **Unsigned `u32` overflow**: Replaced unchecked `.sum()` and `+` with `.fold(0u32, |acc, c| acc.saturating_add(c.quantity))` and `.saturating_add`.
2. **`src/collection.rs`**:
   - **Unsigned `u32` overflow in `Collection::total_copies`**: Replaced unchecked `.sum()` with `.fold(0u32, |acc, e| acc.saturating_add(e.owned_qty))`.
   - **CRLF escaping in `csv_escape`**: Added `value.contains('\r')` so CSV shopping-list exports quote carriage returns.
3. **`src/manager.rs` (`DeckCollectionManager::from_json`)**:
   - **Deck overwrite on stale `next_deck_seq`**: Deserializing JSON with `next_deck_seq` behind an existing `deck-<n>` key previously caused the next `create_deck()` / `clone_deck()` call to silently overwrite that deck. **Fix**: advance `next_deck_seq` past the highest numeric `deck-<n>` ID present on restore.

## Clean Modules Verified
- `src/collection_wildcard_and_filter_bounds.rs`: Pure integer, zero floats, `#![forbid(unsafe_code)]`, 2 intact zero-escape Kani harnesses (left untouched).
- `src/starter_vault_and_lapidary_stash.rs`: Pure integer models, `#![forbid(unsafe_code)]`, append-only design registry, immutable starter vault, 2 intact zero-escape Kani harnesses (left untouched).
- `src/bracket.rs`, `src/digest.rs`, `src/goldfish.rs`, `src/lib.rs`, `src/provenance.rs`, `src/showcase.rs`: 100% pure ASCII, zero `unsafe`, zero `.unwrap()`/`.expect()`/`panic!`.

## Tests Added
- `crates/ef-deck-collection-manager/tests/g140_deck_collection_manager_audit_tests.rs` (3 tests covering saturating deck/collection counts, CSV CRLF escaping, and `from_json` `next_deck_seq` advancement).
