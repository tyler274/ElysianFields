# Multi-Format Commander and Tournament Corpus Harness

Pure-ASCII specification for `crates/ef-mtg-corpus-verifier` and its thin
declarative CLI binary `ef-corpus-cli`. The crate is `#![forbid(unsafe_code)]`,
zero-Bevy, `wasm32`-clean for `--lib`, and strictly offline with zero new
external dependencies.

## 1. Purpose and Scope

`ef-mtg-corpus-verifier` provides an offline, deterministic corpus coverage
harness exercising:

- `ef-decklist-import`: universal format detection, import parsing, finish
  markers, split/DFC/Saga names, and Commander/Companion slot classification.
- `ef-mtg-deckbuilder`: `validate_deck_with_rule0` diagnostics for banlist
  precedence, multi-commander color identity unions, `DecklistVisibility`,
  `AnteRulesetMode`, and `ForgedVariantPolicy`.
- `ef-format-ruleset-engine`: built-in format rulesets (`Commander`,
  `Standard`, `Modern`, `Pauper`), deck size limits, copy caps, rarity gates,
  and deterministic ruleset hashing.
- `ef-mtg-rules`: core color identity and commander legality domain types.

## 2. Built-In Corpus Fixtures

### Positive Fixtures (13)

Commander (10 distinct archetypes, exact 100 playable cards each):

| Fixture ID | Archetype | Importer Format | Notes |
| --- | --- | --- | --- |
| `cmd-spellslinger` | `spellslinger` | `mtga_text` | Niv-Mizzet, Parun; includes split card `Fire // Ice` |
| `cmd-tokens-gowide` | `tokens_go_wide` | `moxfield_text` | Rhys the Redeemed; `*F*` and `*E*` markers |
| `cmd-aristocrats` | `aristocrats` | `archidekt_text` | Alesha; DFC Saga, category brackets, caret tags |
| `cmd-voltron` | `voltron` | `mtggoldfish_text` | Bruenor + `Zirda, the Dawnwaker` companion |
| `cmd-stax-control` | `stax_control` | `edhrec_text` | Grand Arbiter; EDHREC counted category headers |
| `cmd-ramp-landfall` | `ramp_landfall` | `tappedout_text` | Aesi; `*CMDR*`, `#tag`, MDFC land |
| `cmd-partner-pairing` | `partner_pairing` | `moxfield_text` | Kraum + Silas Renn (Grixis color identity union) |
| `cmd-choose-a-background` | `choose_a_background` | `archidekt_text` | Jaheira + Agent of the Iron Throne (Golgari union) |
| `cmd-doctors-companion` | `doctors_companion` | `mtggoldfish_text` | The Tenth Doctor + Rose Tyler (Jeskai union) |
| `cmd-graveyard-combo` | `graveyard_combo` | `mtgo_text` | Meren; includes Saga `The Eldest Reborn` |

Constructed 60-card tournament formats (60 mainboard + 15 sideboard):

| Fixture ID | Format | Importer Format | Notes |
| --- | --- | --- | --- |
| `std-boros-midrange` | `standard` | `mtga_text` | 4-of constructed legality, 15-card sideboard |
| `mod-jund-midrange` | `modern` | `mtggoldfish_text` | Modern staples, foil marker, 15-card sideboard |
| `pau-mono-blue-delver` | `pauper` | `mtgo_text` | Commons-only with DFC Delver of Secrets |

### Negative Fail-Closed Fixtures (10)

Verify typed diagnostics and fail-closed rejection:

- `neg-empty-input`: `ImportError::EmptyInput`
- `neg-cmd-banned-card`: `StandardBanlistViolation` and `CardIssue::Banned`
- `neg-cmd-house-ban-override`: `HouseBanOverridesUnban` warning plus `HouseBannedCardViolation` error
- `neg-cmd-color-identity`: `CardIssue::ColorIdentityViolation`
- `neg-cmd-incompatible-pair`: `IncompatiblePair` and `IncompatibleMultiCommanders`
- `neg-cmd-wrong-size`: `DeckIssue::DeckSizeTooSmall`
- `neg-cmd-duplicate-singleton`: `CardIssue::CopyLimitExceeded`
- `neg-pauper-rare-card`: `CardIssue::RarityDisallowed`
- `neg-starter-ante-stake`: `SoulboundStarterStakeBlocked`
- `neg-std-banned-card`: Standard banlist gate (`Fable of the Mirror-Breaker`)

## 3. Coverage Matrix and Digests

`CoverageMatrix` records:

- `unique_cards` and `unique_card_count`
- `formats_covered` and `importer_formats_covered`
- `archetypes_covered`
- `mechanic_buckets` (solo/partner/background/doctor pairings, DFC/split/Saga,
  foil, etched, sideboard, companion, color identity union, banlist violations,
  house ban override, banlist disabled, Pauper rarity gate, starter ante block)
- Deterministic `fnv1a_digest` (64-bit FNV-1a) and pure-Rust FIPS 180-4
  `sha256_digest` (64-character lowercase hex).

## 4. Permutation Matrix and Hidden-Zone Invariants

`PermutationMatrix` runs:

- 4 cyclic seat rotations of a 4-player Commander pod across
  `(DecklistVisibility::{Closed, Open}, BanlistPolicyKind::{StrictStandard, UnbanWithHouseOverride, BanlistDisabledWithHouseBan})`
  (24 pod rotation permutations).
- Pairwise format matchups across representative positive decks and the same
  6 policy combinations (60 matchup permutations).
- `RedactedDeckView::check_no_leak()` verifying that `DecklistVisibility::Closed`
  redacts deck names, mainboard cards, sideboard cards, and companion entries,
  and that `library_order_hidden` stays `true` under both visibility modes.

## 5. CLI Usage (`ef-corpus-cli`)

```sh
ef-corpus-cli list [--format commander|standard|modern|pauper] [--json]
ef-corpus-cli verify [--format commander|standard|modern|pauper] [--json]
ef-corpus-cli coverage [--format commander|standard|modern|pauper] [--json]
ef-corpus-cli permutations [--format commander|standard|modern|pauper] [--json]
```

Invalid `--format` flags and invariant failures exit with a non-zero status
code.
