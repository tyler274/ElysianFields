# Decklist Visibility GUI Parity

This note documents the GUI wiring of toggleable `DecklistVisibility`
(`Closed` default vs `Open`) across Singleplayer Play Modes, Multiplayer Lobby
Rule-0 controls, and the collapsible `[Odds]` side-rail in `ef-arena-bevy-gui`.

## Singleplayer Play Modes

- Default state is `DecklistVisibility::Closed` on both
  `ArenaGuiSessionResource` and `OddsPersonaHudResource`.
- The Main Menu launch row exposes a `Solo Decklists: CLOSED` /
  `Solo Decklists: OPEN` toggle pill (`ArenaButtonAction::ToggleDecklistVisibility`).
- Starting a solo match under `Closed` leaves `solo_bot_decklists` empty.
- Switching to `Open` populates per-bot `OpenDecklistCard` lists from the
  canonical `CommanderDeckBlueprint` entries (total copy counts only; no draw
  order or hand contents). Switching back to `Closed` immediately clears all
  cached bot decklists and open trackers.

## Multiplayer Lobby Rule-0 Controls

- `spawn_lobby_rule0_panel` displays the active `Decklists: CLOSED` or
  `Decklists: OPEN` badge in the summary line and renders active
  `Rule0DiffKind::DecklistVisibilityChanged` summaries from `EffectiveRuleset`.
- Lobby Admins can toggle `Decklists: CLOSED` / `Decklists: OPEN` inside the
  Rule-0 editor (`Rule0TogglePolicy("decklist_visibility")`) or directly in the
  active dedicated room bar (`LobbyToggleDecklistVisibility`), dispatching
  `DedicatedClientMsg::UpdateRule0Override` with `decklist_visibility: Some(...)`.
- `spawn_active_dedicated_room_panel` masks redacted peer seats as
  `hidden decklist` while still surfacing authoritative server validation
  status and total card count (`100 cards, valid` / `invalid`).
- Non-admin override attempts are rejected fail-closed by the server.

## `[Odds]` Side-Rail (`odds_persona_hud.rs`)

- **Closed (default):** Displays `Decklists: HIDDEN (Public Zones Only)` and
  renders only publicly observed zone entries. Unplayed opponent card names are
  excluded from both the rendered ECS text nodes and backing view models.
- **Open:** Displays `Decklists: OPEN` and renders validated opponent card
  breakdowns with remaining unplayed copy counts derived from
  `OpponentSeenTracker::from_open_decklist`. Public zone transitions keyed by
  `ObjectId` deduplicate automatically without double-counting, and neither
  mode exposes library draw order or hand contents.

## Client-Side Fail-Closed Redaction

- Both `ArenaGuiSessionResource::apply_seat_decklists` and
  `OddsPersonaHudResource::sync_seat_decklists` strip `custom_deck_name` and
  `visible_decklist` on any non-owning entry when `visibility == Closed`, even
  if a malformed payload carries unredacted data.
- Re-receiving `DedicatedServerMsg::LobbyUpdated` with `Closed` immediately
  purges previously cached open opponent decklists and trackers.

## Verification

- `crates/ef-arena-gui-e2e/tests/g101_decklist_visibility_gui_e2e.rs` verifies:
  1. Singleplayer `Closed -> Open -> Closed` toggling against live ECS `Text`
     nodes, `OpponentSeenTracker`, and backing `OddsOverlayViewModel`.
  2. Loopback `DedicatedCommanderServer` Rule-0 toggling, custom house-ban
     enforcement under `Closed`, non-admin rejection, and `Open` `[Odds]` rail
     remaining-copy breakdown.
  3. Client-side fail-closed stripping of forged `Closed` `SeatDecklistView`
     and `OpenDecklistCard` payloads.
