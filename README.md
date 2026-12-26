# Elysian Fields

![Miss Pink Elf suite mark](assets/brand/miss-pink-elf.svg)

**Elysian Fields** is a pure-Rust, **Bevy `0.20.1`** / **`wgpu 30.0.2`** cross-genre game workspace combining a full-rules multiplayer **Magic: The Gathering** Commander engine (with Arena-class 3D tabletop UX), an interactive **Honkai: Star Rail** story campaign and staged 3D theater play, and a co-op / PvPvE roguelike endgame — verified with a 5-prover formal verification pipeline.

> The suite mark is the original Miss Pink Elf emblem in [`assets/brand/`](assets/brand/). User-facing web chrome uses the Love Elf accent. The legacy clinical product suite (**Curie Clinic**, **Curie Mobile**, Dei Recovery Finder, and Chrome MV3 extension) remains intact in the workspace as a **dormant minigame** outside the active game roadmap (clinical marks live in [`assets/desktop/`](assets/desktop/)).

## Status at a Glance (through Milestone G37)

| Metric | Value |
| --- | --- |
| Game crates | **87** (`76` headless pure-Rust + `11` Bevy ECS / renderer / app crates) |
| MCP tools (`ef-engine-mcp`) | **106** (declarative `clap 4.6` derive CLI in `ef-cli` & `ef-game-app`) |
| CI verification gates (`ef-cli ci verify`) | **85** |
| Headless vertical-slice pillars (`ef-game-app`) | **26** |
| Live RTX 4090 offscreen scenes (`ef-gpu-offscreen`) | **6** (Scenes 1–4 optical, Scene 5 1,024-entity GPU ECS compute + 48 B readback, Scene 6 512×512 hosiery/foil PSR) |
| Validated WGSL shaders (`naga 30.0.2`) | **18** (WGSL, SPIR-V 1.0, MSL 2.1) |
| Formal verification ratchets | **26** Kani harnesses · **44** Verus proof fns (`72` VCs) · **67** Lean `4.35.0` theorems · **43** `#![forbid(unsafe_code)]` crates + Miri + **12** Loom models (`7` async) |
| Clean-room policy | Strict clean-room wall enforced via `scripts/check_wall.py` |

## Architecture Highlights

- **Core Card Engine, Exact CR 616 DAG & Playable Modes**: Pure-Rust MTG rules simulation (CR 613 layers, exact bounded DP CR 616 replacement DAG, CR 727 recursive subgames, 112 tournament & Commander fixtures), 51-act / 416-card HSR story campaign, roguelike endgame, PvPvE betrayal mode, and unified 6-mode `InteractiveSession` (`ef-interactive-duel` + `ef-playable-shell` + checksummed `SaveProfileV1`).
- **Live 4-Player Networking & Offline Audio**: Framed `EFNT` 4-client + authoritative-server transport over `bevy_replicon 0.45.11` (`ef-net-transport`) with per-seat redaction, reconnect catch-up, and chaos soak; offline `hsr_by_brando` HOYO-MiX Boss Phase 1→2 stem crossfade, `-6.0 dB` dialogue ducking, fail-closed Commercial fallback to `Aha · Calibre narrator`, and deterministic `24 kHz` stereo RIFF/WAV synthesis (`ef-audio-playback-bridge`).
- **Live Bevy `0.20.1` + `wgpu 30.0.2` Rendering**: 6-scene RTX 4090 offscreen compute & optical harness, `ef-live-window-bridge` (AccessKit `0.24.1` HUD, 5-family input routing, `0 ms` skip), `ef-shader-lab` (`naga 30.0.2`), 2026 neural rendering frontier, virtualized meshlet geometry & sparse asset streaming, Solari `0.20` lighting/PSR & adaptive VRPT, and GPU-resident SoA ECS swarms (`ef-ecs-verifier`, `ef-gpu-ecs-swarms`).
- **5-Prover Formal Verification**: Kani `0.68.0` bounded model checking (`26` harnesses, zero `kani::assume`), Miri (`-Zmiri-tree-borrows -Zmiri-strict-provenance -Zmiri-deterministic-floats`, zero skips), Loom `0.7.3` (`12` models / `7` async), Verus `0.2026.12.13.c2ee748` (`6` modules / `44` proof fns / `72` VCs), Lean `4.35.0` (`3` files / `67` theorems, zero `sorry`/`axiom`), and monotonic proof/TCB ratchets.
- **Offline-First Declarative CLI & MCP Tooling**: `ef-cli` and `ef-game-app` use declarative `clap 4.6` derive macros exposing deterministic verification, interactive `--play-mode`, live RTX 4090 `--render-offscreen`, and `106` typed MCP tools.

## Quick Start

```bash
# Run all CI verification gates (85/85)
cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json

# Run the headless Bevy vertical slice (26/26 pillars)
cargo run --offline -p ef-game-app -- --headless-vertical-slice

# Play an interactive scripted session in any of the 6 modes
cargo run --offline -p ef-game-app -- --play-mode tutorial
cargo run --offline -p ef-game-app -- --play-mode commander

# Run the live 6-scene offscreen wgpu compute & optical harness (requires GPU adapter)
cargo run --offline -p ef-game-app -- --render-offscreen

# Check clean-room wall and formal proof / TCB ratchets
python3 scripts/check_wall.py
python3 scripts/check_proof_ratchet.py
```

## Documentation

- Engineering rules: [`AGENTS.md`](AGENTS.md)
- Protocol & workspace book: [`book/src/`](book/src/)
- Game architecture & crate map: [`docs/game/ARCHITECTURE.md`](docs/game/ARCHITECTURE.md)
- Formal Ratchet VI & live release gate: [`docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md)
- Interactive playable build & launch guide: [`docs/game/INTERACTIVE_PLAYABLE_BUILD.md`](docs/game/INTERACTIVE_PLAYABLE_BUILD.md)
- Declarative `clap 4.6` CLI & playable shell: [`docs/game/CLAP_CLI_AND_PLAYABLE_SHELL.md`](docs/game/CLAP_CLI_AND_PLAYABLE_SHELL.md)
- Formal ECS & GPU swarms: [`docs/game/FORMAL_ECS_AND_GPU_SWARMS.md`](docs/game/FORMAL_ECS_AND_GPU_SWARMS.md)
- Full rules parity & playable campaign: [`docs/game/PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](docs/game/PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)
- Formal verification standards: [`docs/game/FORMAL_VERIFICATION_STANDARDS.md`](docs/game/FORMAL_VERIFICATION_STANDARDS.md)
- Live Bevy `0.20.1` renderer: [`docs/game/BEVY_LIVE_RENDERER_ARCHITECTURE.md`](docs/game/BEVY_LIVE_RENDERER_ARCHITECTURE.md)
- Neural rendering frontier: [`docs/game/NEURAL_RENDERING_FRONTIER_2026.md`](docs/game/NEURAL_RENDERING_FRONTIER_2026.md)
- Virtual geometry & streaming: [`docs/game/VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](docs/game/VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)
- Bevy `0.20` Solari lighting & PSR: [`docs/game/SOLARI_020_LIGHTING_AND_PSR.md`](docs/game/SOLARI_020_LIGHTING_AND_PSR.md)
- MTG engine & MCP reference: [`docs/game/UNIVERSAL_MTG_ENGINE_AND_MCP.md`](docs/game/UNIVERSAL_MTG_ENGINE_AND_MCP.md)
- Arena UX & rules parity: [`docs/game/ARENA_UX_AND_RULES_PARITY.md`](docs/game/ARENA_UX_AND_RULES_PARITY.md)

## Elysian Fields Game Engine (Post-G50 Snapshot)

The pure-Rust clean-room MTG + Commander + HSR tabletop engine (`crates/ef-*`, Bevy `0.20.1` + `wgpu 30.0.2`, offline-by-default) stands at:

- **123 game crates** (`109` headless + `14` ECS/renderer/GPU/app)
- **158 typed MCP tools** (`ef-engine-mcp` / `ef-cli`) and **137/137 CI verify gates**
- **39/39 headless vertical-slice pillars** (`ef-game-app --headless-vertical-slice`)
- **Formal Proof Ratchet VI (`FV6`)**: `38` Kani harnesses · `76` Verus `proof fn`s · `123` Lean 4 theorems · `15` Loom 0.7 models (`10` async), `0` proof escapes
- **RTX 4090 / CPU-fallback GPU Scenes 1–11** (including optical hosiery, XPBD cloth, LSS hair, path-traced tabletop, and volumetric holographic summon)
- **28,000-card Commander corpus** (`28,000/28,000` set-cover, `364/364` pairwise `t=2`, `23` layouts, `12` families)

See [`docs/game/ARCHITECTURE.md`](docs/game/ARCHITECTURE.md) and [`docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md) for details.
