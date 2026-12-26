# Dedicated Multiplayer Arena Client UX Architecture

Architecture, module boundaries, interaction contracts, and integration design for the pure-Rust MTG Arena multiplayer client UX layer (`ef-arena-client-ux`) powering dedicated room browsing, targeting overlays, stack/priority controls, card inspection, redacted zone drawers, combat ordering, phase stops, and CR 903.9a command-zone decisions.

## 1. Crate Decomposition & Zero-Glue Integration

`ef-arena-client-ux` compiles cleanly with `#![forbid(unsafe_code)]` and `wasm32-unknown-unknown`, depending only on [`ef-arena-gui-state`](../../crates/ef-arena-gui-state/src/lib.rs), `serde`, `serde_json`, and `thiserror`. It drops directly into [`ef-arena-bevy-gui`](../../crates/ef-arena-bevy-gui/src/lib.rs) alongside the existing live session and transport crates:

- **Headless Client UX ViewModel** ([`ef-arena-client-ux`](../../crates/ef-arena-client-ux/src/lib.rs)) — owns `ArenaClientUxState` and its deterministic `apply(ClientUxInput) -> Vec<ClientUxAction>` reducer across all multiplayer overlays and modals.
- **Core Screen & Table State** ([`ef-arena-gui-state`](../../crates/ef-arena-gui-state/src/lib.rs)) — supplies `GuiTableView`, `GuiCardView`, `StackItemView`, `PhaseStop`, `CardZone`, and `ToastSeverity` reused directly without translation layers.
- **Tabletop HUD Primitives** ([`ef-tabletop-hud-ux`](../../crates/ef-tabletop-hud-ux/src/lib.rs)) — complementary HUD helper crate for token grouping, auto-tapper previews, and beginner hints.
- **Bevy 0.20.1 Client Shell** ([`ef-arena-bevy-gui`](../../crates/ef-arena-bevy-gui/src/lib.rs)) — renders overlays from `ArenaClientUxState`, registers anchor viewport coordinates, and forwards emitted `ClientUxAction` intents.
- **Live Match Session & TCP Framing** ([`ef-commander-live-session`](../../crates/ef-commander-live-session/src/lib.rs), [`ef-commander-tcp-net`](../../crates/ef-commander-tcp-net/src/lib.rs)) — authoritative match state, `EFNT` framed networking, and redacted snapshots.

Related docs:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [MULTIPLAYER_ARENA_GUI_CLONE.md](MULTIPLAYER_ARENA_GUI_CLONE.md)
- [ARENA_DECKBUILDER_AND_RULE0_LOBBY.md](ARENA_DECKBUILDER_AND_RULE0_LOBBY.md)

```mermaid
flowchart LR
    subgraph SERVER["Dedicated Multiplayer Server"]
        LOBBY["Room Directory & Admin Authority"]
        MATCH["Authoritative Match & Redaction"]
    end

    subgraph TRANSPORT["Framed TCP Layer"]
        NET["ef-commander-tcp-net (EFNT)"]
    end

    subgraph CLIENT["Bevy 0.20.1 Client (ef-arena-bevy-gui)"]
        GUI["ef-arena-gui-state\nGuiTableView"]
        UX["ef-arena-client-ux\nArenaClientUxState"]
    end

    LOBBY --> NET
    MATCH --> NET
    NET -->|"RoomSummaryView / Snapshots"| UX
    NET -->|"Redacted Table State"| GUI
    GUI -->|"sync_from_table_view()"| UX
    UX -->|"ClientUxAction Intents"| NET
```

## 2. Module Layout

| Module | Primary Types | Responsibility |
| --- | --- | --- |
| [`src/lobby_browser.rs`](../../crates/ef-arena-client-ux/src/lobby_browser.rs) | `LobbyBrowserState`, `RoomSummaryView`, `LobbyFilter`, `PasswordPromptModal`, `CreateRoomForm` | Multi-room search/format/open-seats/spectatable/public filters, password prompt flow with retry feedback, validated room creation form, and refresh/join/spectate actions. |
| [`src/targeting.rs`](../../crates/ef-arena-client-ux/src/targeting.rs) | `TargetingOverlay`, `TargetingArrowDescriptor`, `TargetAnchor`, `TargetingConstraints`, `UiPoint` | Fixed-point (`i32` milli-unit) anchor coordinates, deterministic quadratic Bezier arrow geometry, legal-target highlighting, hover previews, min/max and duplicate target rules. |
| [`src/stack_priority.rs`](../../crates/ef-arena-client-ux/src/stack_priority.rs) | `StackInspectorState`, `StackCardView`, `StackTargetLink`, `PriorityYieldMode`, `FullControlHold` | Ordered LIFO stack cards with distinct per-seat colors (`Azure`, `Amber`, `Violet`, `Emerald`), outgoing target links, `Respond`, `Resolve Top`, `F2`, `F6`, and `Ctrl` Hold Full Control controls. |
| [`src/inspector.rs`](../../crates/ef-arena-client-ux/src/inspector.rs) | `CardInspectorPanel`, `InspectableCardView`, `CardFaceView`, `ManaPip`, `CommanderDamageSummary` | Zoomed hover/pinned card inspector (`100%..=250%`), parsed mana/hybrid/Phyrexian/color-identity pips, keywords, CR rulings tips, commander damage dealt/taken, and DFC flip-face preview. |
| [`src/zone_drawer.rs`](../../crates/ef-arena-client-ux/src/zone_drawer.rs) | `ZoneDrawerState`, `DrawerZoneKind`, `CardTypeTab`, `ZoneCardEntry`, `ZoneSortOrder` | Graveyard, Exile, Command Zone, and tutor-only own Library drawer with strict redaction checks, text search, card-type tabs, sorting, and click-to-target integration. |
| [`src/combat_modal.rs`](../../crates/ef-arena-client-ux/src/combat_modal.rs) | `BlockerOrderModal`, `AttackerDamageProfile`, `BlockerOrderEntry`, `CombatDamagePreview` | Multi-blocker damage order reordering, CR 510.1c/d lethal math, deathtouch (`1` lethal per CR 702.2c), indestructible trample spillover (CR 702.19b), manual override validation. |
| [`src/phase_and_cz.rs`](../../crates/ef-arena-client-ux/src/phase_and_cz.rs) | `PhaseStopsBar`, `TurnOwnership`, `CommandZonePromptModal`, `PendingCommandZonePrompt` | Dual-track 9-step phase stop bar (`OwnTurn` vs `OpponentTurn`) and FIFO CR 903.9a command-zone choice modal supporting simultaneous partner commanders. |
| [`src/state.rs`](../../crates/ef-arena-client-ux/src/state.rs) | `ArenaClientUxState`, `ClientUxInput`, `ClientUxAction`, `ClientUxToast` | Unified deterministic reducer, `sync_from_table_view()`, layered `Escape` dismissal order, toast expiry clock, and FNV-1a state digest. |
| [`src/showcase.rs`](../../crates/ef-arena-client-ux/src/showcase.rs) | `ArenaClientUxShowcaseReport`, `showcase_arena_client_ux` | Self-contained deterministic showcase report (struct & JSON) for CLI and MCP smoke verification. |

## 3. Hidden-Information & Redaction Contracts

1. **Spectator & Client Zone Isolation**: `ZoneDrawerState::set_zone_cards` and `open_zone` reject `DrawerZoneKind::LibraryTutor` for any seat other than `local_seat`, and reject `local_seat` library inspection unless `tutor_search_active` is explicitly enabled by the server. Ending a tutor search immediately purges cached library entries.
2. **Lobby Privacy**: Password-protected rooms never emit a direct `JoinRoom` intent from row click; instead `PasswordPromptModal` intercepts input and surfaces server rejection errors cleanly across retry attempts.
3. **Priority Precedence**: Engaging `Hold Full Control (Ctrl)` cancels active `F2`/`F6` auto-pass modes so players never skip an intended response window. Emptying the stack clears `F2`, and advancing to a new turn clears `F6` and single-step full control while preserving `Locked` full control.

## 4. Combat, Targeting, and CR 903.9a UX Flows

- **Bezier Targeting Arrows**: `UiPoint` uses signed milli-units (`0..=1000` normalized screen space) to guarantee deterministic `Eq`/`Hash` serialization across desktop and `wasm32`. The Bevy renderer converts coordinates via `UiPoint::to_unit_f32()` and draws quadratic Bezier strokes with upward arc lift.
- **Zone-to-Target Bridging**: Clicking a card inside an open `ZoneDrawerState` while `TargetingOverlay::active` is `true` routes directly into `ClientUxInput::ClickTarget(TargetAnchor::ZoneCard { .. })` instead of merely pinning the inspector.
- **Multi-Blocker Lethal + Trample Preview**: Reordering blockers clears stale manual damage overrides and immediately recomputes lethal damage per CR 510.1c/d, including `1` lethal damage with deathtouch and trample spillover past indestructible blockers once lethal damage is assigned.
- **Partner Command-Zone Queue**: Simultaneous moves (such as a board wipe sending two partner commanders to the graveyard or exile) enqueue cleanly in `CommandZonePromptModal`, allowing independent `Return to Command Zone (+N Tax)` vs `Leave in Graveyard/Exile` choices per commander.

## 5. Escape Key Dismissal Precedence

Pressing `Escape` dismisses exactly one transient layer per keypress in top-down focus order:

1. Active `TargetingOverlay` selection
2. `PasswordPromptModal`
3. `CreateRoomForm` modal
4. Open `ZoneDrawerState`
5. Pinned card inside `CardInspectorPanel`
