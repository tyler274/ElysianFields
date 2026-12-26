# Commander Decklist Import Formats

`ef-decklist-import` is the pure-Rust, `wasm32-unknown-unknown`-clean, zero-`unsafe` auto-detecting MTG Commander decklist importer and deterministic round-trip exporter. It normalizes every major internet decklist format into a single canonical intermediate representation (`ImportedDecklist`) and deterministically exports back to any supported format.

## Canonical Intermediate Representation

- `ImportedDecklist`:
  - `source_format`: detected or caller-hinted `DecklistFormat`
  - `detected_confidence`: heuristic confidence score in `0..=100` (`100` when caller provides a hint)
  - `deck_name`: optional deck title parsed from metadata headers, JSON `name`, XML `<deckname>` / `<Deck Name="...">`, or `// NAME:`
  - `commanders`, `companions`, `mainboard`, `sideboard`, `maybeboard`: typed `Vec<DeckEntry>` zones
  - `warnings`: non-fatal `ImportWarning` entries for malformed lines or invalid quantities (preserving line numbers)
  - `digest`: deterministic 64-bit FNV-1a digest over normalized deck contents
- `DeckEntry`:
  - `quantity`, `raw_name`, `normalized_name`, `set_code`, `collector_number`, `foil`, `etched`, `categories`, `line_number`

## Supported Formats

| Format | `DecklistFormat` Variant | Key Detection Markers | Zones Supported |
| --- | --- | --- | --- |
| Moxfield `.txt` | `MoxfieldText` | `COMMANDER:`, `DECK:`, `SIDEBOARD:`, `MAYBEBOARD:`, `COMPANION:`, `*E*` | All 5 |
| Moxfield JSON | `MoxfieldJson` | `boards.{commanders,companions,mainboard,sideboard,maybeboard}.cards` | All 5 |
| Archidekt `.txt` | `ArchidektText` | `[Commander{top}]`, `[Sideboard]`, `[Maybeboard]`, `^Have,#37d67a^` | All 5 |
| Archidekt CSV | `ArchidektCsv` | `Quantity,Name,Edition,Collector Number,Categories,Foil` | All 5 |
| Archidekt JSON | `ArchidektJson` | `cards[].{quantity, categories, card.oracleCard.name}` | All 5 |
| MTG Arena `.txt` | `MtgaText` | `About`, `Commander`, `Companion`, `Deck`, `Sideboard`, `1 Name (SET) 123` | All 5 |
| MTGO `.dek` XML | `MtgoDek` | `<Deck><Cards CatID="..." Quantity="..." Sideboard="..." Name="..."/></Deck>` | Commander, Main, Side |
| MTGO `.txt` | `MtgoText` | Plain `N Card Name` lines separated by blank line | Main, Side (optional headers) |
| EDHREC `.txt` | `EdhrecText` | `Commander`, `Background`, `Partner`, category headers like `Creatures (28)` | Commander, Companion, Main, Side, Maybe |
| TappedOut / Apprentice / MWS | `TappedOutText` | `*CMDR*`, `SB:`, `//` comments, `[SET]`, `*F*` | All 5 |
| Cockatrice `.cod` XML | `CockatriceCod` | `<cockatrice_deck><zone name="main|side|commander"><card .../></zone></cockatrice_deck>` | All 5 (`tokens` skipped) |
| ManaBox / Deckbox / Scryfall CSV | `CsvGeneric` | Flexible headers (`Count`/`Quantity`, `Name`/`Card Name`, `Set code`/`Edition`, `Zone`/`Binder`) | All 5 |
| Scryfall Deck JSON | `ScryfallJson` | `entries.{commanders,mainboard,sideboard,outside}` | All 5 (`outside` -> maybeboard) |

## Card Name Normalization (`normalize_card_name`)

To match cards reliably across heterogeneous internet exports, `normalize_card_name`:

1. Strips UTF-8 BOM (`\u{feff}`), trims edges, and collapses repeated/non-breaking whitespace.
2. Converts curly/smart apostrophes and quotes (`’`, `‘`, `ʼ`, `“`, `”`) to ASCII equivalents.
3. Folds common accented Latin characters and ligatures (`û` -> `u`, `é` -> `e`, `â` -> `a`, `Æ` -> `AE`, `œ` -> `oe`, `ß` -> `ss`).
4. Normalizes double-faced, adventure, modal, and split card separators (`Front / Back`, `Front//Back`, `Front // Back`) to canonical `Front // Back`.

## Edge Cases Handled

- **Partner and Background commanders**: multiple entries under `Commander`, `Commanders`, `Partner`, or `Background` headers are preserved in `commanders`.
- **Foil and etched finishes**: recognizes `*F*`, `*f*`, `*E*`, `*e*`, `*FE*`, JSON `finish`/`isFoil`/`isEtched`/`modifier`, and CSV finish columns.
- **Collector numbers**: supports alphanumeric suffixes and list codes (for example `278a`, `190`, `C21-263`).
- **XML entities**: decodes `&amp;`, `&apos;`, `&quot;`, `&lt;`, `&gt;`, decimal `&#NNN;`, and hex `&#xHHH;` entities, and escapes on export.
- **RFC 4180 CSV**: handles quoted card names with commas (for example `"Atraxa, Praetors' Voice"`), escaped quotes (`""`), CRLF/LF newlines, and comma- or semicolon-delimited category lists.
- **Graceful warnings**: unparseable lines and zero/non-numeric quantities emit `ImportWarning` entries with source line numbers while importing all valid cards.
- **Empty and invalid inputs**: returns typed `ImportError` variants (`EmptyInput`, `JsonParse`, `XmlParse`, `CsvParse`, `NoCardsFound`).

## Public API Examples

### Auto-Detect and Import

```rust
use ef_decklist_import::{detect_format, import_decklist};

let raw = "\
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 *F* #Ramp
";

let detection = detect_format(raw);
assert!(detection.confidence >= 80);

let deck = import_decklist(raw, None)?;
assert_eq!(deck.commanders.len(), 1);
assert_eq!(deck.mainboard.len(), 1);
# Ok::<(), ef_decklist_import::ImportError>(())
```

### Cross-Format Deterministic Export

```rust
use ef_decklist_import::{DecklistFormat, export_decklist, import_decklist};

let deck = import_decklist("1 Sol Ring\n\n1 Swan Song\n", None)?;
let cod_xml = export_decklist(&deck, DecklistFormat::CockatriceCod);
let mox_json = export_decklist(&deck, DecklistFormat::MoxfieldJson);
assert!(!cod_xml.is_empty() && !mox_json.is_empty());
# Ok::<(), ef_decklist_import::ImportError>(())
```

### CLI / MCP Demo Summary

`showcase_import_report()` exercises representative Commander snippets across multiple formats and returns a `serde`-serializable `ShowcaseReport` confirming detection, card counts, digests, and round-trip integrity.

## Crate Layout

- `crates/ef-decklist-import/src/types.rs` — core IR types, enums, and `ImportError`
- `crates/ef-decklist-import/src/normalize.rs` — card name normalization, zone labels, and FNV-1a digest
- `crates/ef-decklist-import/src/detect.rs` — heuristic format auto-detector
- `crates/ef-decklist-import/src/xml.rs` — panic-free XML parser/escaper helpers
- `crates/ef-decklist-import/src/parsers/` — format-specific parsers and shared text/CSV helpers
- `crates/ef-decklist-import/src/export.rs` — deterministic exporters for all 13 formats
- `crates/ef-decklist-import/src/showcase.rs` — `showcase_import_report()` demo helper
