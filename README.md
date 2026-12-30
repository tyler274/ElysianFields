# Elysian Fields

![Elysian Fields Key Art](crates/ef-wasm-web-client/web/assets/art/p5_main_menu_hero_keyart.jpg)

**Elysian Fields** is a pure-Rust, clean-room, offline-first 3D tabletop card game combining **MTG/Commander** rules depth with **Honkai: Star Rail** characters, worlds, and story campaigns. Built natively on **Bevy `0.20.1` + `wgpu 30.0.2`** with an entity-component-system (ECS) rules engine, it ships from a single workspace across **Desktop** (Linux, macOS, Windows), **Browser WebAssembly** (`wasm32-unknown-unknown`), and **Android**.

---

## Gameplay & UX Highlights

- **3D Arena Tabletop & Kinetic Menus** — MTG Arena-inspired 3D battlefield UX paired with animated Persona 5 / Zenless Zone Zero–style kinetic menus (`bevy-kinetic-ui`).
- **Full Bevy ECS Rules Engine** — Complete Magic-style turn/stack/CR 613 layer engine inside Bevy ECS with **Smart Auto-Pass** (`auto_pass_no_moves`), Full Control toggle, **Mulligan/Keep Coach** (`ef-mulligan-keep-coach`), 13-format decklist importer, and a **28,000-card Commander corpus**.
- **Secure Multiplayer (`bevy_replicon` + Dedicated Pod Server)** — Server-authoritative networking with strict hidden-information separation, multi-room TCP/WebSocket pod hosting, Lobby Browser, and configurable **decklist visibility** per match.
- **Roguelike PvPvE, Lapidary Gemcraft & Politics** — Battle to extract raw materials and Faceting Designs, cut photorealistic **GemCad** and **Intaglio / reverse-intaglio** gemstones (`bevy-gemcut-core`) into stronger card variants, and play Commander **Politics** or optional **Ante** wagers with protected starter decks.
- **Dynamic Weather & 3D Ray-Traced Audio** — Real-time rain wetness shaders, lightning with speed-of-sound **distance-delayed thunder** (`343 m/s`), and clean-room 3D ray-traced acoustics with binaural HRTF DSP (`bevy-raytraced-audio`, `bevy-binaural-dsp`, `ef-raytraced-audio-bevy`).
- **AI Personas & Live Settings** — Probability-driven Commander bots, optional local LLM character banter & dynamic audio direction, and a **no-restart Settings menu** with live VRAM estimation.
- **Story & Replay Modes** — HSR Story campaign, Divergent Roguelike, 1v3 Trashy Raccoon Betrayal, deterministic Replay Match Theater with Fog-of-War scrubbing, and 16-game 4-player stress testing.

![Lapidary Intaglio Gemstone Showcase](crates/ef-wasm-web-client/web/assets/art/lapidary_intaglio_gem_showcase.jpg)

---

## Engine, Rendering & Physics Stack

| Layer | Crates & Technologies |
| --- | --- |
| **Core Engine** | Bevy `0.20.1`, `wgpu 30.0.2`, `bevy_replicon`, pure-Rust ECS rules (`ef-bevy-rules-ecs`, `ef-bevy-table-3d`, `ef-arena-bevy-gui`) |
| **Lighting & Shaders** | `bevy_solari` neural path tracing, standardized **WESL** shaders (`bevy-wesl-gemstone`, `bevy-wesl-hair`, `bevy-wesl-hosiery`, `bevy-wesl-wetness`) |
| **Physics & Characters** | `avian3d` extensions (`avian-avbd-cloth`, `avian-fluid-sim`), Cosserat hair (`bevy-any-hair`), Hoyo PMX/glTF asset tooling (`ef-hoyo-import`, `ef-hsr-character-materials`) |
| **Weather & Acoustics** | `bevy-weather-core`, `bevy-raytraced-audio`, `bevy-binaural-dsp`, `ef-raytraced-audio-bevy` |
| **UI & Delivery** | `bevy-kinetic-ui`, `bevy-gemcut-core`, `ef-wasm-web-client`, `ef-bevy-web-app`, `ef-mobile-touch-shell` |

---

## Quick Start — Play, Build & Deploy

### Native Desktop Client

```bash
# Launch the native Bevy desktop Arena Commander GUI (solo vs smart bots)
cargo run --offline -p ef-game-app --features native-window -- --gui

# Launch with a custom player name and starter or imported decklist
cargo run --offline -p ef-game-app --features native-window -- --gui --name Stelle --import-deck my_deck.txt
```

On NixOS, `winit` loads Wayland, `libxkbcommon`, and Vulkan libraries dynamically via `LD_LIBRARY_PATH`. Enable [`direnv`](https://direnv.net/) once (uses `.envrc` -> `use flake . --no-write-lock-file`), or launch through Nix directly:

```bash
# Option A: automatic shell activation with direnv + nix-direnv
direnv allow
cargo run --offline -p ef-game-app --features native-window -- --gui

# Option B: one-shot nix develop or Nix-wrapped app
nix develop --no-write-lock-file -c cargo run --offline -p ef-game-app --features native-window -- --gui
nix run .#ef-game-app-gui -- --gui
```

### 13-Format Decklist Import

```bash
# Auto-detect and validate Moxfield, Archidekt, MTGA, MTGO, EDHREC, TappedOut, Cockatrice, CSV, or JSON decklists
cargo run --offline -p ef-game-app -- --import-deck my_deck.txt --deck-format auto
```

### Dedicated Multiplayer Server

```bash
# Start the headless multi-room dedicated Commander TCP server
cargo run --offline -p ef-game-app -- --dedicated-server 0.0.0.0:7788

# Connect the native desktop client Lobby Browser to the dedicated server
cargo run --offline -p ef-game-app --features native-window -- --connect-server 127.0.0.1:7788

# Or host/join a single pod directly (or run the Replicon server)
cargo run --offline -p ef-game-app --features native-window -- --host-pod 0.0.0.0:7788 --seats 4 --bots 3
cargo run --offline -p ef-game-app --features native-window -- --connect 127.0.0.1:7788
cargo run --offline -p ef-game-app -- --serve-replicon 0.0.0.0:7789
```

### Browser WebAssembly Client

```bash
# Build the release wasm32-unknown-unknown browser bundle (or the Bevy web app bundle)
./scripts/build_wasm_web.sh
./scripts/build_bevy_wasm.sh

# Serve the WASM bundle with COOP/COEP/CSP headers and RFC 6455 /ws relay
cargo run --offline -p ef-game-app -- --serve-web 127.0.0.1:8080 --web-root crates/ef-wasm-web-client/web
```

### Android APK

```bash
# Build the Android APK package
./scripts/build_android_apk.sh
```

### Self-Hosting & Cloud Infrastructure

Containerized deployment assets live under [`deploy/`](deploy/) (`docker-compose.game.yml`, `Containerfile.game-gateway`, `Caddyfile`) and Infrastructure-as-Code modules live under `infra/opentofu/`. See [`deploy/README.md`](deploy/README.md) for hosting instructions.

---

## Workspace Architecture & Formal Verification

- **249 workspace members**: `230` `ef-*` crates · `12` reusable `bevy-*`/`avian-*` plugins · `7` shared/platform crates (`elysian-bevy-probe`, `elysian-smoke`, `m1-*`).
- **Proof Ratchet (`formal/proof-ratchet.json`)**: `712` live Kani harnesses (`708` floor) · `76` Verus `proof fn`s · `123` Lean 4 theorems · `0` proof escapes.
- **TCB Ratchet (`formal/tcb-ratchet.json`)**: `224` live `#![forbid(unsafe_code)]` game crates (`146` locked floor).
- **DRY Ratchet (`formal/dry-ratchet.json`)**: `0` merge candidates · `0` un-centralized direct external deps.
- **Headless Verification**:
  ```bash
  # Run the typed CLI CI verification gates and headless vertical slice
  cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json
  cargo run --offline -p ef-game-app -- --headless-vertical-slice
  ```

---

## Documentation & Engineering Links

- [`docs/game/DESKTOP_AND_WEB_PLAYTEST_GUIDE.md`](docs/game/DESKTOP_AND_WEB_PLAYTEST_GUIDE.md) — Desktop and browser playtesting walkthrough
- [`docs/game/ARCHITECTURE.md`](docs/game/ARCHITECTURE.md) — Workspace architecture and crate boundaries
- [`docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md) — Formal verification ratchets and release gates
- [`deploy/README.md`](deploy/README.md) — Container and gateway deployment guide
- [`AGENTS.md`](AGENTS.md) — Repository engineering rules and clean-room invariants

> This workspace also retains legacy clinical-suite crates from an earlier milestone while the active product is the **Elysian Fields** Bevy game.
