# G140 Decklist Import / Export Format Matrix

Integration test matrix in
`crates/ef-commander-deck-compiler/tests/g140_decklist_format_matrix_tests.rs`
exercising `ef-decklist-import`, `ef-format-ruleset-engine`, and
`ef-commander-deck-compiler` across the five primary Commander decklist format
families:

- **Moxfield**: `DecklistFormat::MoxfieldText`, `DecklistFormat::MoxfieldJson`
- **Archidekt**: `DecklistFormat::ArchidektText`, `DecklistFormat::ArchidektCsv`, `DecklistFormat::ArchidektJson`
- **MTGO**: `DecklistFormat::MtgoDek` (XML with `Commander="true"`), `DecklistFormat::MtgoText`
- **MTG Arena**: `DecklistFormat::MtgaText`
- **EDHREC**: `DecklistFormat::EdhrecText`

## Coverage Matrix

| Check | Formats Covered | Expected Result |
| --- | --- | --- |
| 100-card legal round-trip and digest stability | All 8 commander-preserving variants + 5-format ring | `total_cards() == 100`, `is_legal == true`, exact digest match |
| MTGO plain text flattening contract | `MtgoText` | 100 cards imported cleanly; header-assisted `Commander`/`Deck` sections preserve commander and digest |
| Deck size bounds (99 and 101 cards) | Canonical 5 (`MoxfieldText`, `ArchidektText`, `MtgoDek`, `MtgaText`, `EdhrecText`) | `DeckIssue::DeckSizeTooSmall` (99), `DeckIssue::DeckSizeTooLarge` (101) |
| Color identity rejection | Canonical 5 | Mono-red `Krenko, Mob Boss` rejects `Swords to Plowshares` (W), `Counterspell` (U), `Demonic Tutor` (B) |
| Banlist enforcement | Canonical 5 | Rejects `Mana Crypt`, `Dockside Extortionist`, `Jeweled Lotus` with `CardIssue::Banned` |
| Rule-0 Lobby Admin overrides | Canonical 5 | `unbanned_cards` unlocks banned cards; `house_banned_cards` overrides `disable_banlist`; `enforce_color_identity: Some(false)` relaxes off-color cards |
| Rule-0 authorization fail-closed | Canonical 5 | Non-admin seat rejected with `RulesetError::UnauthorizedAdmin` |
| Singleton copy limit | Canonical 5 | Duplicate `Arcane Signet` fails with `CardIssue::CopyLimitExceeded` |
| Maybeboard exclusion | `MoxfieldText`, `ArchidektText` | Banned cards in `Maybeboard` are excluded and do not trigger legality failures |
