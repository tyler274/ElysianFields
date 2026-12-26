# Multiplayer Arena GUI Clone (G51 & G52)

Architecture guide, crate contracts, screen/reducer specification, wire-to-ViewModel flow, and upcoming Bevy `0.20.1` desktop/web launch plan for the live 2–4 player MTG Arena–style Commander client.

The G51 foundation splits cleanly into three `#![forbid(unsafe_code)]` crates so rules enforcement, TCP transport, and GUI state compile and test independently in parallel:

- **Live Commander Session Controller** ([`ef-commander-live-session`](../../crates/ef-commander-live-session/src/lib.rs)) — authoritative 2–4 player rules-enforced Commander match engine built directly on [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs), with 4 legal 100-card decks, London Mulligan + free first Commander mulligan, `+2` Command Zone tax, APNAP priority, LIFO stack resolution, 21 lethal commander damage, strict per-seat `RedactedTableSnapshot` projection, and live AI bot seat driving.
- **Multi-Client `EFNT` TCP Transport** ([`ef-commander-tcp-net`](../../crates/ef-commander-tcp-net/src/lib.rs)) — real `std::net::{TcpListener, TcpStream}` multi-client framed pod server and non-blocking background-IO client with `PodCommandHandler`, per-seat reconnect tokens, FNV-1a checksum framing, fail-closed rejection on malformed/oversized frames, and per-seat redacted snapshot fan-out.
- **Headless MTG Arena GUI State & Reducer** ([`ef-arena-gui-state`](../../crates/ef-arena-gui-state/src/lib.rs)) — pure-Rust `wasm32`-clean ViewModel and deterministic interaction reducer covering all 5 screens (`MainMenu`, `MultiplayerLobby`, `MulliganModal`, `LiveTabletop`, `MatchSummary`), typed `GuiTableView`/`GuiCardView`/`GuiActionIntent` serde contracts, combat assignment maps, target selection mode, phase stop bar, 1,024-token stack badge expansion, toast queue expiry, and capped action log.

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)
- [MULTIPLAYER_POD_AUDIO_AND_REPLAY.md](MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)
- [BEVY_3D_TABLETOP_RUNTIME.md](BEVY_3D_TABLETOP_RUNTIME.md)
- [BEVY_LIVE_RENDERER_ARCHITECTURE.md](BEVY_LIVE_RENDERER_ARCHITECTURE.md)

---

## 1. End-to-End Architecture

```mermaid
flowchart LR
    subgraph G51_RULES["ef-commander-live-session (G51.1)"]
        DECKS["4 Legal 100-Card\nCommander Decks"]
        SESS["CommanderLiveSession\n(ef-mtg-rules::GameEngine)"]
        BOTS["Live Bot Seat Driver\n(step_bot_if_priority)"]
        SNAP["Per-Seat Redacted\nTable Snapshot"]
    end

    subgraph G51_NET["ef-commander-tcp-net (G51.2)"]
        TRAIT["PodCommandHandler\nTrait"]
        SRV["LiveTcpPodServer\n(EFNT + FNV-1a + Tokens)"]
        CLI["LiveTcpClient\n(Non-Blocking Poll)"]
    end

    subgraph G51_GUI["ef-arena-gui-state (G51.3)"]
        VIEW["view.rs\n(GuiTableView, GuiCardView,\nGuiActionIntent)"]
        REDUCER["state.rs\n(ArenaGuiState::apply)"]
        SHOW["showcase.rs\n(Deterministic Report)"]
    end

    subgraph G52["Upcoming G52 Launchable App"]
        BEVY["ef-arena-bevy-gui\n(Bevy 0.20.1 Desktop / Wasm)"]
    end

    DECKS --> SESS
    BOTS --> SESS
    SESS --> SNAP
    SNAP --> TRAIT
    TRAIT --> SRV
    SRV <-->|"TCP 127.0.0.1 / LAN"| CLI
    CLI -->|"snapshot JSON"| VIEW
    VIEW --> REDUCER
    REDUCER -->|"GuiActionIntent"| CLI
    REDUCER --> BEVY
    SHOW --> REDUCER
```

---

## 2. Crate Responsibilities

### 2.1 `ef-commander-live-session` (G51.1)

- Hosts authoritative `2..=4` seat Commander matches on top of `ef-mtg-rules::GameEngine`.
- Ships 4 balanced, validated 100-card Commander decks (Astral Express, Belobog, Xianzhou, Penacony themes).
- Enforces London Mulligan with free first Commander mulligan, land drop limits, mana payment, `+2` Command Zone tax, APNAP priority, LIFO stack resolution, multi-opponent combat, 21 lethal commander damage, poison/0-life SBAs, and legal concession.
- Guarantees zero cross-seat leakage via per-seat `RedactedTableSnapshot` (opponent hands and library orders expose counts only).
- Emits human-readable `CommandRejectReason` messages suitable for Arena-style error toasts.

### 2.2 `ef-commander-tcp-net` (G51.2)

- Decouples real networking behind the generic `PodCommandHandler` trait so server/client tests compile independently of rules crates.
- Binds real `std::net::TcpListener` (supporting `127.0.0.1:0` ephemeral loopback ports) for up to 4 seats.
- Frames messages with `EFNT` headers, length bounds, and FNV-1a checksums; fails closed on invalid magic, bad checksum, oversized payload, or mismatched reconnect token.
- Provides non-blocking `LiveTcpClient::poll_event()` suited directly for Bevy `0.20.1` `Update` systems, plus clean `shutdown()`/`Drop` thread cleanup.

### 2.3 `ef-arena-gui-state` (G51.3)

Pure-Rust, zero-unsafe, `wasm32-unknown-unknown`-clean headless ViewModel with zero dependencies on networking or Bevy crates:

| Module | Purpose |
| --- | --- |
| [`src/lib.rs`](../../crates/ef-arena-gui-state/src/lib.rs) | `#![forbid(unsafe_code)]` crate entry point and re-exports. |
| [`src/error.rs`](../../crates/ef-arena-gui-state/src/error.rs) | Typed `ArenaGuiError` wrapper (`thiserror`). |
| [`src/view.rs`](../../crates/ef-arena-gui-state/src/view.rs) | Serde-ready `ArenaScreen`, `DeckChoice`, `LobbyView`, `GuiCardView`, `StackItemView`, `PhaseStop`, `OpponentPanelView`, `LocalPlayerView`, `TokenClusterView`, `GuiTableView`, `MulliganView`, `MatchSummaryView`, and tagged `GuiActionIntent`. |
| [`src/state.rs`](../../crates/ef-arena-gui-state/src/state.rs) | `ArenaGuiState::apply(ArenaUiInput) -> Vec<ArenaUiAction>` interaction reducer, contextual `Space` primary action resolver, target selection mode, combat assignment maps, auto-tapper preview, 1,024-token cluster expansion, expiring toast queue, capped action log, and deterministic FNV-1a digest. |
| [`src/showcase.rs`](../../crates/ef-arena-gui-state/src/showcase.rs) | `run_arena_gui_state_showcase()` and `run_arena_gui_state_showcase_json()` exercising all 5 screens and invariants offline. |

---

## 3. Screen & Interaction State Machine

```mermaid
stateDiagram-v2
    [*] --> MainMenu
    MainMenu --> MultiplayerLobby: Play Solo vs 3 Bots / Host Pod / SyncLobby
    MultiplayerLobby --> MulliganModal: SyncMulligan (Host Starts Match)
    MulliganModal --> LiveTabletop: ApplyTableSnapshot (All Keep)
    LiveTabletop --> MatchSummary: ShowMatchSummary (Win / Concede)
    MatchSummary --> MultiplayerLobby: ClickRematch
    MatchSummary --> MainMenu: ClickReturnToMenu
    MultiplayerLobby --> MainMenu: ClickReturnToMenu
```

### 3.1 MTG Arena Interaction Parity Checklist

- **Main Menu**: Play Solo vs 3 Bots, Host Multiplayer Pod, Join Pod (validated `host:port` address, non-empty player name, 4-deck picker).
- **Multiplayer Lobby**: Seats `0..=3`, host crown / privilege checks, ready toggle, 4-deck picker, add/remove AI bot seats, host-only `Start Match` requiring `>= 2` ready seats.
- **Mulligan Modal**: 7-card preview hand, free first Commander mulligan indicator (`bottom_required == 0` on first mulligan), strict London Mulligan bottom-N card selection validation before `Keep Hand`.
- **Live Tabletop**:
  - 3 redacted opponent pod panels (life, poison, commander tax, commander damage taken per seat, hand/library/graveyard/exile counts, public battlefield/commanders).
  - Local player zone with fanned playable hand (legality glow via `LegalityStatus`), untapped/tapped lands, mana summary, land drops remaining, and Command Zone cast badge displaying `+N Tax`.
  - Floating LIFO Stack viewer (`index 0` top-of-stack).
  - Hover and pinned Card Inspector panel (pinned overrides hover; `Esc` clears pin when not targeting).
  - Clickable 9-stop phase stop bar: `UPK`, `DRW`, `M1`, `CMB`, `ATK`, `BLK`, `DMG`, `M2`, `END`.
  - Contextual `Space` / bottom-right primary action (`Pass Priority`, `Resolve`, `Confirm Attackers (N)`, `Skip Attackers`, `Confirm Blockers (N)`, `No Blocks`, `Keep Hand`, `Start Match`).
  - Target selection mode with legal-target membership checks and clean cancel via `Esc` or right-click.
  - Staged `attacker_assignments` (`creature -> opponent seat`, rejecting eliminated seats and illegal attackers) and `blocker_assignments` (`blocker -> attacker`).
  - Auto-tapper toggle with deterministic untapped land ID preview.
  - Collapsible 1,024-token cluster badges (`TokenClusterView`) expanding cleanly into 1,024 individual badge views and collapsing back to a single summary badge.
  - Expiring error toast queue (`MAX_TOASTS = 8`) driven by deterministic UI tick advancement (`AdvanceTicks`), plus scrolling action log capped at `MAX_ACTION_LOG_ENTRIES = 200`.
  - Legal `Concede` action gated to `LiveTabletop`.
- **Match Summary**: Winner banner, victory reason, ranked final standings, `Rematch`, and `Return to Menu`.

---

## 4. Planned G52 Integration (`ef-arena-bevy-gui`)

In G52, a launchable Bevy `0.20.1` application (`ef-arena-bevy-gui`) will bind these three G51 crates together without changing their core contracts:

1. **Menu & Hosting**: Translates `GuiActionIntent::StartSoloMatch` into an in-process `CommanderLiveSession` + bot driver, `HostPod` into `LiveTcpPodServer<SessionAdapter>`, and `JoinPod` into `LiveTcpClient`.
2. **Non-Blocking Net Pump**: A Bevy `Update` system drains `LiveTcpClient::poll_event()` each frame, converts `RedactedTableSnapshot` into `GuiTableView`, and feeds `ArenaUiInput::ApplyTableSnapshot`.
3. **Input Dispatch**: Pointer clicks, card hover/pin, right-click/`Esc`, and `Space` emit `ArenaUiInput` events into `ArenaGuiState::apply`, forwarding `ArenaUiAction::EmitIntent` to `LiveTcpClient` or local session and `PlaySfxCue` to the audio director.
4. **Presentation Targets**: Native desktop (`vulkan`/`metal`/`dx12`) and `wasm32` browser target sharing the identical headless `ArenaGuiState` ViewModel and deterministic FNV-1a replay digest.

---

## 5. Offline Verification Commands

```bash
# Headless GUI ViewModel & reducer
cargo fmt -p ef-arena-gui-state -- --check
cargo clippy --offline -p ef-arena-gui-state --all-targets -- -D warnings
cargo clippy --offline -p ef-arena-gui-state --target wasm32-unknown-unknown -- -D warnings
cargo test --offline -p ef-arena-gui-state

# Companion G51 crates
cargo test --offline -p ef-commander-live-session
cargo test --offline -p ef-commander-tcp-net
```
