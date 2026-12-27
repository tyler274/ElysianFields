# Universal Decklist Import and Rule-0 Diagnostics

Pure-ASCII specification for the upgraded universal MTG decklist importer
(`ef-decklist-import`) and Rule-0 legality diagnostics (`ef-mtg-deckbuilder`).
Both crates remain `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
and free of new external dependencies.

## 1. Universal Decklist Formats (`ef-decklist-import`)

The `UniversalDeckFormat` enum exposes all 8 standard internet MTG formats
plus extended XML/CSV interchange formats:

| # | Format | Variant | Key Markers |
| --- | --- | --- | --- |
| 1 | Moxfield | `MoxfieldText`, `MoxfieldJson` | `COMMANDER:`, `DECK:`, `boards.{commanders,mainboard}.cards` |
| 2 | Archidekt | `ArchidektText`, `ArchidektJson`, `ArchidektCsv` | `[Commander{top}]`, `^Label,#hex^`, `cards[].card.oracleCard.name` |
| 3 | EDHREC | `EdhrecText` | `Commander`, `Creatures (N)`, `Artifacts (N)`, `Lands (N)` |
| 4 | MTGGoldfish | `MtggoldfishText` | `Commander`, `// Main Deck`, `<collector_number>`, `[SET]`, `(F)` / `(E)` |
| 5 | Scryfall | `ScryfallJson` | `entries.{commanders,mainboard,sideboard,outside}` |
| 6 | MTG Arena | `MtgaText` | `About`, `Commander`, `Companion`, `Deck`, `Sideboard`, `(SET) 123` |
| 7 | MTGO `.dek` | `MtgoDek` | `<Deck><Cards CatID="..." Quantity="..." Sideboard="..." Name="..."/></Deck>` |
| 8 | TappedOut | `TappedOutText` | `*CMDR*`, `SB:`, `[SET]`, `#category`, `*F*`/`*E*`/`*f-etch*`/`*f-pre*`/`*a*`/`*s*` |

Additional preserved formats: `MtgoText`, `CockatriceCod`, `CsvGeneric`.

### Compatibility and Public Entry Points

To avoid breaking exhaustive downstream matches on `DecklistFormat`, the
existing 13-variant `DecklistFormat` enum stays intact while `universal.rs`
adds:

- `detect_universal_format(input: &str) -> UniversalFormatDetection`
- `import_universal_decklist(input: &str, hint: Option<UniversalDeckFormat>) -> Result<UniversalImportResult, ImportError>`
- `export_universal_decklist(deck: &ImportedDecklist, target: UniversalDeckFormat) -> String`
- `parse_mtggoldfish_text(input: &str) -> Result<ImportedDecklist, ImportError>`
- `export_mtggoldfish_text(deck: &ImportedDecklist) -> String`

### Structured Line-Numbered Warnings

- Every text parser uses `diagnose_unparseable_line` to classify failures:
  zero quantity, negative quantity, u32 overflow, missing card name after
  quantity, or malformed line prefix.
- XML parsers (`MtgoDek`, `CockatriceCod`) use `blank_xml_comments_and_pi`
  plus `line_number_at_offset` to preserve exact 1-based line numbers across
  multi-line comments and processing instructions.
- Malformed, empty, truncated, or hostile inputs never panic.

## 2. Commander and Companion Slot Detection

`ef_decklist_import::slots` provides structured classification via:

- `detect_commander_slots(deck: &ImportedDecklist) -> CommanderSlotReport`
- `detect_commander_slots_with_oracle(deck, oracle_lookup) -> CommanderSlotReport`

Supported `CommanderSlotKind` archetypes:

- `Solo`
- `Partner`
- `PartnerWith { partner_name }` (verifies mutual pairing names when known)
- `ChooseABackground` paired with `Background`
- `DoctorsCompanion` paired with `TimeLordDoctor`
- `Companion` (from `Companion` section or `#Companion` tag; warns if > 1)
- `MultiSlotUnknown` (unclassified multi-commander pair)

Commander-family headers (`Partner`, `Partner with`, `Background`,
`Choose a Background`, `Doctor's Companion`, `Time Lord Doctor`, `Companion`)
preserve their role tag inside `entry.categories` so pairing checks work
without requiring network lookups.

## 3. Rule-0 Legality Diagnostics (`ef-mtg-deckbuilder`)

`ef_mtg_deckbuilder::rule0` layers full Rule-0 diagnostics on top of
`validate_deck_legality` via `validate_deck_with_rule0`. Policy enums mirror
the workspace ruleset engine 1:1 with `#[serde(rename_all = "snake_case")]`
and fail-closed defaults:

1. **Banlist Precedence (`BanlistPolicy`)**:
   - Start from `standard_banned_cards` unless `disable_banlist` is `true`.
   - Remove `unbanned_cards` (emits `Rule0UnbannedCardNotice` for cards in deck).
   - Re-apply `house_banned_cards` last with fail-closed precedence (emits
     `HouseBanOverridesUnban` warning on conflict and `HouseBannedCardViolation`
     error on deck inclusion).
   - `disable_banlist: true` emits `BanlistDisabledNotice` listing any deck
     cards suppressed from the base banlist.
2. **Decklist Visibility (`DecklistVisibility`)**:
   - `Closed` (default): private host validation; peers/spectators redacted.
   - `Open`: lobby notice stating validated decklists may be inspected by
     seated peers and allowed spectators.
3. **Ante Consent and Starter Protection (`AnteRulesetMode`)**:
   - `Disabled` (default): safe mode, no card escrow or transfer.
   - `EnabledUnanimousOnly`: warns that unanimous consent is required pre-start.
   - Setting `attempt_stake_starter_deck: true` for a starter deck or deck
     containing `soulbound_cards` emits `SoulboundStarterStakeBlocked` (Error).
4. **Forged Variant Policy (`ForgedVariantPolicy`)**:
   - `TournamentNormalized` (default): zeroes forged stat and ability-slot
     bonuses while preserving cosmetic shimmer tier and grade.
   - `ForgedEnabled`: retains full ascendancy bonuses for roguelike, PvPvE, or
     Rule-0 pods.
5. **Multi-Commander Color Identity Union**:
   - Validates `Partner`, `Partner with`, `Choose a Background` + `Background`,
     `Doctor's Companion` + `Time Lord Doctor`, and `MultiSlot` pairs.
   - Computes the exact color identity union across both commanders and emits
     `MultiCommanderColorIdentityUnion` listing any off-color mainboard cards.
