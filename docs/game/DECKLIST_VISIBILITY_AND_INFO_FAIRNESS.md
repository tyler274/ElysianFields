# Decklist Visibility and Information Fairness

This document specifies the toggleable `DecklistVisibility` policy across Rule-0
ruleset enforcement, dedicated-server host validation and per-viewer wire
redaction, and bot/odds probability tracking.

## 1. Policy Model (`DecklistVisibility`)

Defined in `ef-format-ruleset-engine` (`src/overrides.rs`):

```rust
#[serde(rename_all = "snake_case")]
pub enum DecklistVisibility {
    Closed, // default
    Open,
}
```

- **`Closed` (default):** Peer decklists and custom deck names remain hidden
  from opponents and spectators. Only the authoritative server host (for
  validation and gameplay instantiation) and the owning seat may inspect a
  seat's full decklist.
- **`Open` (Rule-0 opt-in):** Validated decklists and custom deck names may be
  inspected by seated peers and allowed spectators (for example, tournament
  pods or teaching games).

### Rule-0 Override and Ruleset Hashing

- `LobbyRulesetOverride::decklist_visibility: Option<DecklistVisibility>` lets
  the Lobby Admin explicitly toggle visibility pre-start. Non-admin attempts
  fail closed with `RulesetError::UnauthorizedAdmin`.
- `EffectiveRuleset::decklist_visibility` defaults to
  `DecklistVisibility::Closed` (including when deserializing legacy JSON that
  omits the field).
- `EffectiveRuleset::allows_peer_decklist_inspection(&self) -> bool` returns
  `true` only when `DecklistVisibility::Open` is active.
- Switching from `Closed` to `Open` emits
  `Rule0DiffKind::DecklistVisibilityChanged` (`"Decklists: OPEN"`) and updates
  the deterministic 64-bit FNV-1a `effective_ruleset_hash`.

## 2. Host Validation vs. Peer Visibility

The dedicated server (`ef-commander-dedicated-server`) strictly separates
**authoritative validation** from **wire projection**:

- Regardless of whether `DecklistVisibility` is `Closed` or `Open`, the server
  host always retains each seat's submitted `DeckList` (or converted starter
  blueprint) and validates it against:
  - standardized format banlists and restricted lists,
  - custom Rule-0 house bans and unbans,
  - Commander color identity rules,
  - copy limits, and
  - minimum/maximum deck size.
- `RoomState::update_rule0_override` recomputes `deck_validated` for every
  occupied seat immediately when Rule-0 rules change, and `start_match` refuses
  to begin if any seat fails validation.
- `RoomState::host_validated_decklists(&self)` is a **server-side Rust API
  only**. It must never be serialized or broadcast to non-owning clients while
  `Closed` is active.

## 3. Wire Format and Per-Viewer Projection

### `RoomSeatView` Summary Fields

Each seat entry in `RoomLobbySnapshot` carries:

- `deck_validated: bool` -- authoritative host validation status (`#[serde(default)]`).
- `deck_card_count: usize` -- total active card count (`commander + companion + deck`,
  `#[serde(default)]`).
- `decklist_redacted: bool` -- `true` when decklist details are hidden from the
  recipient viewer (`#[serde(default = "default_true")]`, fail-closed).
- `custom_deck_name: Option<String>` -- omitted via `skip_serializing_if` when
  redacted.

Lobby broadcasts (`CreateRoom`, `JoinRoom`, `SpectateRoom`, `ReconnectRoom`,
`LobbyUpdated`) are projected per recipient connection via
`RoomState::lobby_snapshot_for_viewer(viewer_seat)`.

### On-Demand Decklist Inspection Messages

- Client request: `DedicatedClientMsg::RequestSeatDecklists` (control channel).
- Server response:
  ```rust
  DedicatedServerMsg::SeatDecklists {
      visibility: DecklistVisibility,
      entries: Vec<SeatDecklistView>,
  }
  ```
- `SeatDecklistView` fields:
  - `seat`, `player_name`, `deck_validated`, `deck_card_count`, `decklist_redacted`
  - `custom_deck_name` (omitted from JSON when `None`)
  - `visible_decklist` (omitted from JSON when `None`)

### Per-Viewer Matrix

| Viewer | `Closed` (default) | `Open` (Rule-0 opt-in) |
| --- | --- | --- |
| Owner (`viewer_seat == seat`) | `visible_decklist: Some(own_deck)`, `custom_deck_name: Some(...)`, `decklist_redacted: false` | `visible_decklist: Some(validated_deck)`, `custom_deck_name: Some(...)`, `decklist_redacted: false` |
| Non-owning seated player | `visible_decklist` omitted, `custom_deck_name` omitted, `decklist_redacted: true`, only `deck_validated` + `deck_card_count` | `visible_decklist: Some(validated_deck)`, `custom_deck_name: Some(...)`, `decklist_redacted: false` |
| Spectator (`allow_spectators = true`) | `visible_decklist` omitted, `custom_deck_name` omitted, `decklist_redacted: true`, only `deck_validated` + `deck_card_count` | `visible_decklist: Some(validated_deck)`, `custom_deck_name: Some(...)`, `decklist_redacted: false` |
| Spectator (`allow_spectators = false`) | Rejected fail-closed (`Error`) | Rejected fail-closed (`Error`) |

Spectators also remain blocked from mid-game `RequestReplay` exports to avoid
seed or decklist oracle leaks.

## 4. Bot and Odds Fairness (`ef-mtg-bot-ai`)

To avoid coupling `ef-mtg-bot-ai` to `ef-format-ruleset-engine`,
`DecklistVisibilityMode` mirrors `DecklistVisibility` 1:1 (`Closed` default vs
`Open`):

- `OpponentSeenTracker::new()` constructs a strictly `Closed`,
  public-zone-only tracker (`Battlefield`, `Graveyard`, `Exile`, `CommandZone`,
  `Stack`, `Revealed`). `Hand` and `Library` cannot be supplied at compile time.
- `OpponentSeenTracker::from_open_decklist(visibility, opponent, open_cards)`:
  - When `visibility == DecklistVisibilityMode::Closed`, `open_cards` is
    discarded completely; priors remain at default Commander values (`99`/`12`),
    and `remaining_unplayed_copies` / `open_remaining_decklist` return `None`.
  - When `visibility == DecklistVisibilityMode::Open`, registered copy totals
    are retained to compute exact remaining unplayed copies
    (`known_total - publicly_seen`), deduplicating `ObjectId` transitions across
    public zones and saturating at `0`.
  - Neither mode ever stores or exposes library draw order or hidden hand
    contents.
- Deserialized trackers enforce `visibility == DecklistVisibilityMode::Open` at
  read time, so a forged payload combining `visibility: "closed"` with
  populated `open_decklists` still fails closed.

## 5. UX Guidance

- **Singleplayer / casual pods:** Default to `Closed` for authentic fog-of-war
  deckbuilding surprise; display a green validation badge and card count
  (`100 cards, valid`) for opponents without revealing card names.
- **Tournament / coaching / open-decklist Rule-0 pods:** Lobby Admin toggles
  `Decklists: OPEN` before match start. Surface a clear lobby Rule-0 badge so
  every participant consents before locking in decks, and enable peer decklist
  inspection modals plus exact remaining-copy odds trackers in the overlay.
- **Replay confidentiality:** Clients should expose full `.efreplay` custom
  decklist inspection only after match completion (`RoomStatus::GameOver`) when
  a pod was played under `Closed` visibility.
