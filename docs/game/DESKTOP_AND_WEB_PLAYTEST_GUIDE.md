# Desktop & Web Playtest Guide

Concise offline launch and verification guide for the unified **Elysian Fields** G51–G75 stack: First-Class Desktop Bevy `0.20.1`, Dedicated 4-player Commander TCP/WS server, Browser WASM (`wasm32-unknown-unknown`), Smart Auto-Pass / Full Control, Mulligan/Keep Coach, and the 16-game stress corpus.

---

## 1. First-Class Desktop (`ef-game-app --features native-window`)

Launch the native Bevy `0.20.1` Arena Commander GUI offline against smart bots:

```bash
# Solo vs smart Commander bots
cargo run --offline -p ef-game-app --features native-window -- --gui

# Custom player name and external decklist (auto-detects 13 formats)
cargo run --offline -p ef-game-app --features native-window -- \
  --gui --name Stelle --import-deck my_deck.txt --deck-format auto
```

Supported deck formats (`--deck-format`): `auto`, Moxfield, Archidekt, MTGA, MTGO, EDHREC, TappedOut, Cockatrice, CSV, and JSON (see [`COMMANDER_DECKLIST_IMPORT_FORMATS.md`](./COMMANDER_DECKLIST_IMPORT_FORMATS.md)).

To run the headless 49-pillar vertical-slice verification without opening a window:

```bash
cargo run --offline -p ef-game-app -- --headless-vertical-slice
```

---

## 2. Dedicated 4-Player Commander TCP/WS Server

Start the headless multi-room dedicated Commander server:

```bash
cargo run --offline -p ef-game-app -- --dedicated-server 0.0.0.0:7788
```

Connect native desktop clients to the server lobby browser:

```bash
cargo run --offline -p ef-game-app --features native-window -- \
  --connect-server 127.0.0.1:7788
```

Or host/join a single EFNT pod directly:

```bash
# Host a 4-seat pod with 3 bots
cargo run --offline -p ef-game-app --features native-window -- \
  --host-pod 0.0.0.0:7788 --seats 4 --bots 3

# Join an existing pod
cargo run --offline -p ef-game-app --features native-window -- \
  --connect 127.0.0.1:7788
```

---

## 3. Browser WASM (`./scripts/build_wasm_web.sh` + COOP/COEP Server)

Build the offline release `wasm32-unknown-unknown` bundle into `crates/ef-wasm-web-client/web/pkg/ef_wasm_web_client.wasm`:

```bash
./scripts/build_wasm_web.sh
```

Serve the bundle locally with **COOP/COEP/CSP** headers and the RFC 6455 `/ws` relay to the dedicated server:

```bash
cargo run --offline -p ef-game-app -- \
  --serve-web 127.0.0.1:8080 \
  --web-root crates/ef-wasm-web-client/web
```

Open `http://127.0.0.1:8080` in a Chromium- or Firefox-based browser. The Web client and native Desktop client share the same server protocol, enabling live cross-play pods (Desktop TCP + Browser WS).

---

## 4. Smart Auto-Pass (`auto_pass_no_moves`) & Full Control

Both Desktop Bevy and Browser WASM expose identical priority controls backed by `ef-stack-trigger-ux` and the dedicated server's per-seat `SetAutoPassNoMoves` option:

- **Smart Auto-Pass (`auto_pass_no_moves`)**:
  - When **ON**, the server automatically passes priority when the seated player has zero legal actions/responses, keeping 4-player Commander pacing brisk without hiding decision points.
  - When **OFF**, every priority window pauses for manual `PassPriority` confirmation.
  - Determinism guarantee: `auto_pass_no_moves = true` and `false` produce identical `replay_digest`, turn/phase/active/priority state, and `.efreplay` final digests.
- **Full Control (`HoldFullControl` / `ToggleFullControl`)**:
  - Desktop GUI exposes the Full Control toggle via `ArenaButtonAction::G73ToggleFullControl` / `PriorityControlKind::HoldFullControl` (cycles `Off` -> `HoldStep` -> `Locked` in the stack inspector).
  - Browser WASM exposes `#act-autopass-toggle` (`Auto-Pass: ON/OFF`) and `#act-fullcontrol-toggle` (`Full Control: ON`) in the action bar, dispatching `ToggleFullControl` directly to the client controller.

---

## 5. Mulligan/Keep Coach & 16-Game Stress Corpus

Run the deterministic `ef-mulligan-keep-coach` unit/integration tests (opening-hand `0..=10_000` bps scoring across land count, color coverage, T1–T3 curve, ramp, interaction, Commander free mulligan context, and London bottom-card picker):

```bash
cargo test --offline -p ef-mulligan-keep-coach
```

Run the 16-game 4-player Commander stress corpus, `.efreplay` JSONL round-trip verification, spectator zero-leak redaction checks, and Smart Auto-Pass parity test:

```bash
cargo test --offline -p ef-commander-dedicated-server --test commander_stress_corpus
```

Related docs: [`ARCHITECTURE.md`](./ARCHITECTURE.md), [`COMMANDER_DECKLIST_IMPORT_FORMATS.md`](./COMMANDER_DECKLIST_IMPORT_FORMATS.md), [`DEDICATED_MULTIPLAYER_ARENA_UX.md`](./DEDICATED_MULTIPLAYER_ARENA_UX.md), [`CARD_RENDERING_AND_BROWSER_WASM.md`](./CARD_RENDERING_AND_BROWSER_WASM.md).
