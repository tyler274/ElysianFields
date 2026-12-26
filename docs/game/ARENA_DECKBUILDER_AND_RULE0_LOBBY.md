# Arena Deckbuilder & Rule-0 Lobby Architecture

Architecture, crate contracts, legality diagnostics, Lobby Admin Rule-0 override workflow, and upcoming Bevy `0.20.1` desktop/web integration plan for deck construction and customizable pod rules.

## 1. Crate Decomposition

The deckbuilder and custom ruleset stack separates backend ruleset evaluation from headless UI state so both compile and test independently (`#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean UI crate):

- **Format Ruleset Engine** ([`ef-format-ruleset-engine`](../../crates/ef-format-ruleset-engine/src/lib.rs)) — authoritative backend format catalog and Rule-0 override evaluator. Evaluates banlists, restricted lists, deck sizes, copy limits, color identity policies, and command-zone rules for lobby validation and match startup.
- **Arena Deckbuilder UI ViewModel** ([`ef-arena-deckbuilder-ui`](../../crates/ef-arena-deckbuilder-ui/src/lib.rs)) — pure-Rust headless MTG Arena–style decklist builder ViewModel, deterministic reducer, integer-only analytics, clickable legality diagnostics, MTGA import/export, saved deck JSON store, and Lobby Admin Rule-0 editor panel. Depends only on [`ef-mtg-deckbuilder`](../../crates/ef-mtg-deckbuilder/src/lib.rs), [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs), `serde`, `serde_json`, and `thiserror`—never on `ef-format-ruleset-engine` or Bevy.
- **Multi-Client TCP Lobby & Match Transport** ([`ef-commander-tcp-net`](../../crates/ef-commander-tcp-net/src/lib.rs)) — framed TCP pod server and non-blocking client ready to carry serialized `LobbyAdminCommand` payloads and format updates.
- **Headless Arena GUI State** ([`ef-arena-gui-state`](../../crates/ef-arena-gui-state/src/lib.rs)) — companion ViewModel for lobby, mulligan, 4-player tabletop, combat, and stack interactions.

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [MULTIPLAYER_ARENA_GUI_CLONE.md](MULTIPLAYER_ARENA_GUI_CLONE.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)
- [BEVY_LIVE_RENDERER_ARCHITECTURE.md](BEVY_LIVE_RENDERER_ARCHITECTURE.md)

```mermaid
flowchart LR
    subgraph UI["ef-arena-deckbuilder-ui (Headless / wasm32)"]
        CAT["Collection Browser\nFilters + Sort"]
        DECK["Active Deck Pane\nCommander / Partner / Main / Side"]
        ANALYTICS["Integer Analytics\nCurve, Pips, Types, avg_mv_x100"]
        DIAG["Clickable Diagnostics\nRed / Amber / Teal Badges"]
        RULE0["Rule0EditorState\nRole-Gated Admin Panel"]
        STORE["SavedDeckStore\nJSON + FNV-1a Digest"]
    end

    subgraph WIRE["Lobby Transport (ef-commander-tcp-net)"]
        CMD["LobbyAdminCommand::\nApplyRulesetOverride"]
    end

    subgraph BACKEND["ef-format-ruleset-engine"]
        RULES["Authoritative Format &\nRule-0 Validation"]
    end

    subgraph SHELL["Upcoming Bevy 0.20.1 Mount"]
        BEVY["Deckbuilder Screen &\nLobby Admin Drawer"]
    end

    CAT --> DECK
    DECK --> ANALYTICS
    DECK --> DIAG
    DIAG -->|"ClickDiagnosticIssue"| CAT
    RULE0 -->|"Live Revalidation"| DIAG
    RULE0 -->|"Admin Commit"| CMD
    CMD --> RULES
    RULES -->|"SyncFormatAnnotations"| DIAG
    DECK --> STORE
    UI <--> BEVY
```

---

## 2. `ef-arena-deckbuilder-ui` Module Layout

| Module | Responsibility |
| --- | --- |
| [`src/lib.rs`](../../crates/ef-arena-deckbuilder-ui/src/lib.rs) | `#![forbid(unsafe_code)]` crate root and public re-exports. |
| [`src/error.rs`](../../crates/ef-arena-deckbuilder-ui/src/error.rs) | Typed `DeckbuilderUiError` wrapping JSON, parse, and saved-deck store failures. |
| [`src/digest.rs`](../../crates/ef-arena-deckbuilder-ui/src/digest.rs) | Deterministic 64-bit FNV-1a digest helpers (`fnv1a_64`, `json_digest`). |
| [`src/format.rs`](../../crates/ef-arena-deckbuilder-ui/src/format.rs) | `FormatId` (13 formats), `FormatDefaults`, `FormatStructure`, and offline `FormatBanlistAnnotations`. |
| [`src/rule0.rs`](../../crates/ef-arena-deckbuilder-ui/src/rule0.rs) | `LobbyRole`, typed Rule-0 policy enums, `Rule0Toggle`, `Rule0Preset`, `Rule0OverridePayload`, `Rule0EditorState`, and `LobbyAdminCommand`. |
| [`src/view.rs`](../../crates/ef-arena-deckbuilder-ui/src/view.rs) | `CollectionFilter`, `ColorPipFilter`, `CollectionSort`, `LegalityFilter`, `CardLegalityBadge`, `BadgeTone`, `LegalitySummaryView`, `DeckAnalyticsView`, `ActiveDeckView`, `DeckCountIndicator`, and `SavedDeckStore`. |
| [`src/state.rs`](../../crates/ef-arena-deckbuilder-ui/src/state.rs) | `DeckbuilderState::apply(DeckbuilderInput) -> Vec<DeckbuilderAction>` reducer, deterministic filtering/sorting, integer analytics, live legality diagnostics, and MTGA import/export wiring. |
| [`src/showcase.rs`](../../crates/ef-arena-deckbuilder-ui/src/showcase.rs) | `sample_deckbuilder_catalog()`, `run_arena_deckbuilder_ui_showcase()`, and `run_arena_deckbuilder_ui_showcase_json()`. |

---

## 3. Deckbuilder Feature Contract

### 3.1 Format Selector

`FormatId` supports 13 kebab-case format slugs with baseline deck sizes, copy limits, starting life, commander rules, and mana-value caps:

`commander`, `standard`, `modern`, `legacy`, `vintage`, `pauper`, `pioneer`, `oathbreaker`, `brawl`, `tiny-leaders`, `pauper-commander`, `hsr-planar-commander`, and `sandbox`.

Switching formats via `DeckbuilderInput::SelectFormat` refreshes offline `FormatBanlistAnnotations`, resets the Rule-0 editor draft to that format's defaults, and immediately re-evaluates legality and the `current/target` count indicator.

### 3.2 Collection Browser

`DeckbuilderState::collection_rows()` evaluates live filters deterministically:

- **Search**: case-insensitive substring match against card `name` and `oracle_text`.
- **Color Identity Pips**: toggleable `W`, `U`, `B`, `R`, `G`, and `C` (colorless) pills with `ColorMatchMode::{Any, SubsetOf, Exact}`.
- **Mana Value Range**: inclusive `min_mv` / `max_mv` bounds.
- **Type Line**: case-insensitive substring filter.
- **Legality Status**: `All`, `LegalOnly`, `BannedOrIllegal`, or `Rule0Unbanned`.
- **Commander-Eligible Toggle**: dynamically incorporates `allow_planeswalker_commander` and `allow_any_creature_commander` overrides.
- **Deterministic Sorting**: `ManaValue`, `Name`, `Rarity`, or `Color`, each with deterministic tie-breakers across the remaining fields.

### 3.3 Active Deck Pane & Integer Analytics

- Dedicated **Commander** and optional **Partner** slots alongside grouped **Mainboard** and **Sideboard** sections.
- Supports `+` / `-` copy buttons (`IncrementCard`, `DecrementCard`), click/drag additions (`AddCard`), full removal (`RemoveCard`), and cross-section moves (`MoveCard`).
- `DeckCountIndicator` produces human-readable targets such as `100/100`, `45/60`, or `60/60+`.
- `DeckAnalyticsView` uses pure integer arithmetic (no floating-point fields) for native/Wasm determinism:
  - `mana_curve: [u32; 8]` (`0..=7+` nonland cards).
  - `color_pips: ColorPipCounts` (`W`/`U`/`B`/`R`/`G` pip totals).
  - `type_counts: CardTypeCounts` (`land`, `creature`, `instant`, `sorcery`, `artifact`, `enchantment`, `planeswalker`, `other`).
  - `avg_mv_x100: u32` (half-up rounded fixed-point mean; formatted via `format_avg_mv()` as e.g. `"3.83"`).

### 3.4 Clickable Legality Diagnostics

Each card and diagnostic row carries a typed `CardLegalityBadge` and `BadgeTone`:

| Badge | Tone | Meaning |
| --- | --- | --- |
| `Legal` | Green | Legal under active format and Rule-0 rules. |
| `Banned` | Red | Banned on the format's banlist (or above `max_mana_value`). |
| `HouseBanned` | Red | Explicitly house-banned by the Lobby Admin. |
| `ColorIdentityViolation` | Red | Outside the combined commander color identity. |
| `Restricted` | Amber | Restricted to 1 copy (or copy/deck size cap warning). |
| `Rule0Allowed` | Teal | Rescued from a ban by `disable_banlist` or `unbanned_cards`. |

Dispatching `DeckbuilderInput::ClickDiagnosticIssue { issue_id }` jumps straight to the offending card (populating `filter.search_text`, `focused_card`, and `active_section`) or switches the active legality filter pill / Commander slot view.

### 3.5 MTGA Import/Export & Saved Deck JSON Store

- Plain-text import and export delegate directly to `ef_mtg_deckbuilder::{parse_decklist, export_decklist}`. Malformed lines emit `DeckbuilderAction::ImportFailed` with line number and leave the active deck untouched.
- `SavedDeckStore` stores named decks in a `BTreeMap<String, SavedDeckRecord>` keyed by deterministic slug IDs, supporting save, save-as, load, rename, duplicate, delete, pretty JSON export/import, and 64-bit FNV-1a integrity digests.

---

## 4. Lobby Admin Rule-0 Workflow

`Rule0EditorState` enforces strict role gating via `LobbyRole`:

- When `role == LobbyRole::Player`, every Rule-0 mutation and commit attempt emits `DeckbuilderAction::RejectedNonAdmin` without modifying state.
- When `role == LobbyRole::Admin`, the panel unlocks:
  - **Policy toggles**: `disable_banlist`, `enforce_color_identity`, `hybrid_counts_as_either_color`, `allow_planeswalker_commander`, `allow_any_creature_commander`, and `free_commander_tax`.
  - **Card lists**: `unbanned_cards`, `house_banned_cards` (mutually exclusive with unbans), and `house_restricted_cards`.
  - **Numeric limits**: `copy_limit`, `min_deck_size`, `max_deck_size`, `starting_life`, and `max_mana_value`.
  - **One-click presets**: `Standard Commander`, `No-Banlist Chaos`, `No Color-Identity Chaos`, `Tiny Leaders`, and `Reset to Format Default`.
- Clicking **Apply to Lobby** dispatches `DeckbuilderInput::CommitRule0Override`, incrementing `committed_revision` and emitting:

```json
{
  "command": "apply_ruleset_override",
  "lobby_id": "pod-alpha",
  "format": "commander",
  "override_payload": {
    "banlist_policy": "enforced",
    "color_identity_policy": "enforced",
    "hybrid_mana_policy": "both_colors",
    "planeswalker_commander_policy": "restricted",
    "creature_commander_policy": "legendary_only",
    "commander_tax_policy": "standard_plus_two",
    "unbanned_cards": ["mana crypt"],
    "house_banned_cards": [],
    "house_restricted_cards": [],
    "copy_limit": 1,
    "min_deck_size": 100,
    "max_deck_size": 100,
    "starting_life": 40
  },
  "override_digest": 0
}
```

The backend lobby host validates that the sender holds admin privileges, applies the override via `ef-format-ruleset-engine`, broadcasts updated `FormatBanlistAnnotations` and deck legality status to every seat, and locks the ruleset once the match launches.

---

## 5. Bevy `0.20.1` Mount Plan

The upcoming Bevy `0.20.1` GUI shell mounts `DeckbuilderState` as a pure-Rust resource alongside `ArenaGuiState`:

1. **Navigation**: Add a **Deckbuilder** tab on the `MainMenu` and `MultiplayerLobby` screens sharing the local `SavedDeckStore` JSON persistence path.
2. **Event Pumping**: UI widgets emit `DeckbuilderInput` values into `DeckbuilderState::apply`; emitted `DeckbuilderAction::EmitLobbyCommand` values serialize straight into the non-blocking `ef-commander-tcp-net` client outbound queue.
3. **Diagnostic Affordances**: Render `LegalitySummaryView::issues` as clickable rows colored by `BadgeTone` (`Red`, `Amber`, `Teal`) so players can fix off-color, banned, or over-limit cards in a single click.
4. **Role-Gated Drawer**: Show the Rule-0 editor drawer in read-only mode for `LobbyRole::Player` seats and enable toggle/list/preset controls plus **Apply to Lobby** for `LobbyRole::Admin`.
5. **Dual-Target Verification**: Because `ef-arena-deckbuilder-ui` forbids `unsafe` and performs zero platform I/O or floating-point analytics, the same ViewModel drives native desktop and `wasm32-unknown-unknown` builds identically.
