# Elysian Fields

Elysian Fields is the clean-room clinical product suite: **Curie Clinic** for physicians, **Curie Mobile** for patients, the public site and Dei Recovery Finder, and the Chrome MV3 connector extension.

![Miss Pink Elf suite mark](assets/brand/miss-pink-elf.svg)

The suite mark is the original Miss Pink Elf emblem in [`assets/brand/`](assets/brand/). User-facing web chrome uses the Love Elf accent. Curie Clinic and Curie Mobile keep their clinical marks in [`assets/desktop/`](assets/desktop/).

Engineering rules live in [`AGENTS.md`](AGENTS.md). Protocol and architecture documentation live in [`book/src/`](book/src/).

## Elysian Fields Game Engine (Unified G51–G75 on G50)

The pure-Rust clean-room MTG + Commander + HSR tabletop engine (`crates/ef-*`, Bevy `0.20.1` + `wgpu 30.0.2`, offline-by-default) stands at:

- **207 workspace members** (`200` `ef-*` crates · **180 game crates** · **133** `#![forbid(unsafe_code)]` game crates locked in `formal/tcb-ratchet.json`, **135** live with `ef-mulligan-keep-coach` and `ef-wasm-web-client`)
- **164 typed MCP tools** (`ef-engine-mcp` / `ef-cli`) and **137/137 CI verify gates**
- **49/49 headless vertical-slice pillars** (`ef-game-app --headless-vertical-slice`)
- **Formal Proof Ratchet VI (`FV6`)**: `38` Kani harnesses · `76` Verus `proof fn`s · `123` Lean 4 theorems · `15` Loom 0.7 models (`10` async), `0` proof escapes
- **Playable G51–G75 Stack**: First-Class Desktop Bevy `0.20.1` Arena GUI, Browser WASM (`wasm32-unknown-unknown`) + RFC 6455 `/ws` relay, multi-room Dedicated TCP/WS Commander server, Smart Auto-Pass (`auto_pass_no_moves`) + Full Control toggle, Deckbuilder & 13-format importer, deterministic SVG card renderer, HSR Story / Divergent Roguelike / 1v3 Trashy Raccoon Betrayal modes, **Mulligan/Keep Coach** (`ef-mulligan-keep-coach`), and 16-game 4p Commander stress corpus
- **RTX 4090 / CPU-fallback GPU Scenes 1–11** (including optical hosiery, XPBD cloth, LSS hair, path-traced tabletop, and volumetric holographic summon)
- **28,000-card Commander corpus** (`28,000/28,000` set-cover, `364/364` pairwise `t=2`, `23` layouts, `12` families)

### First-Class Desktop Play (`ef-game-app --features native-window --gui`)

```bash
# Launch the native Bevy desktop MTG Arena Commander GUI (solo vs smart bots)
cargo run --offline -p ef-game-app --features native-window -- --gui

# Launch with a custom player name and starter or imported deck
cargo run --offline -p ef-game-app --features native-window -- --gui --name Stelle --import-deck my_deck.txt
```

### 13-Format Decklist Import (`--import-deck`)

```bash
# Auto-detect and validate Moxfield, Archidekt, MTGA, MTGO, EDHREC, TappedOut, Cockatrice, CSV, or JSON decklists
cargo run --offline -p ef-game-app -- --import-deck my_deck.txt --deck-format auto
```

### Dedicated Multiplayer Server (`--dedicated-server` / `--connect-server`)

```bash
# Start the headless multi-room dedicated Commander TCP server
cargo run --offline -p ef-game-app -- --dedicated-server 0.0.0.0:7788

# Connect the native desktop client Lobby Browser to the dedicated server
cargo run --offline -p ef-game-app --features native-window -- --connect-server 127.0.0.1:7788

# Or host/join a single EFNT pod directly
cargo run --offline -p ef-game-app --features native-window -- --host-pod 0.0.0.0:7788 --seats 4 --bots 3
cargo run --offline -p ef-game-app --features native-window -- --connect 127.0.0.1:7788
```

### Browser WASM Play (`--serve-web` + `./scripts/build_wasm_web.sh`)

```bash
# Build the release wasm32-unknown-unknown browser bundle
./scripts/build_wasm_web.sh

# Serve the WASM bundle with COOP/COEP/CSP headers and RFC 6455 /ws relay
cargo run --offline -p ef-game-app -- --serve-web 127.0.0.1:8080 --web-root crates/ef-wasm-web-client/web
```

### Mulligan/Keep Coach & 16-Game Commander Stress Corpus (`G75`)

```bash
# Run the deterministic 16-game 4p Commander stress corpus and Smart Auto-Pass parity test
cargo test --offline -p ef-commander-dedicated-server --test commander_stress_corpus

# Run the opening-hand Mulligan/Keep Coach and London bottom-card picker tests
cargo test --offline -p ef-mulligan-keep-coach
```

### Parallel Worktree Swarm (`ef-worktree`)

```bash
# Inspect parallel worktree orchestrator capabilities and safety invariants
cargo run --offline -p ef-swarm-worktree -- showcase --json
```

See [`docs/game/DESKTOP_AND_WEB_PLAYTEST_GUIDE.md`](docs/game/DESKTOP_AND_WEB_PLAYTEST_GUIDE.md), [`docs/game/ARCHITECTURE.md`](docs/game/ARCHITECTURE.md), and [`docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md) for details.
