# G140 MTG Deckbuilder Legality, Color Identity, and Rule-0 QA

Integration QA suite added at
`crates/ef-mtg-deckbuilder/tests/g140_mtg_deckbuilder_qa_tests.rs` exercising
`ef-mtg-deckbuilder` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Deck Size, Singleton & Color Identity Rules**:
   - Verifies `Standard60` minimum mainboard and maximum sideboard checks via
     `validate_deck_legality`, `COMMANDER_EXACT_TOTAL == 100`, and 5-bit WUBRG
     color-identity partner unions (`partner_ci_union`, `is_card_ci_legal`).
2. **Banlist Precedence & Rule-0 Admin Override Bounds**:
   - Confirms `is_card_effectively_banned_pure` enforces
     `house-ban > disable_standard / unban > standard-ban`.
   - Verifies `check_override_bounds_pure` and `validate_admin_override_config`
     reject out-of-range deck sizes (`< 40` or `> 250`), invalid copy limits
     (`0` or `> 10`), and non-ASCII house-rule tags.
3. **Closed-Decklist Redaction, Starter Safety & Deterministic Digests**:
   - Confirms `DecklistVisibility::Closed` grants read access only to `Owner`
     and `HostValidator`, redacting card IDs and issue lists from `Opponent` and
     `Spectator` viewers with zero canary leakage.
   - Verifies `validate_canonical_rule0` protects starter decks from Ante loss
     and produces identical FNV-1a digests across runs.
