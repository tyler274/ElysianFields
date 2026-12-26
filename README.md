# Elysian Fields

![Miss Pink Elf suite mark](assets/brand/miss-pink-elf.svg)

**Elysian Fields** is a pure-Rust, **Bevy `0.20.1`** / **`wgpu 30.0.2`** cross-genre game workspace combining a full-rules multiplayer **Magic: The Gathering** Commander engine (with Arena-class 3D tabletop UX), an interactive **Honkai: Star Rail** story campaign and staged 3D theater play, and a co-op / PvPvE roguelike endgame — verified with a 5-prover formal verification pipeline.

> The suite mark is the original Miss Pink Elf emblem in [`assets/brand/`](assets/brand/). User-facing web chrome uses the Love Elf accent. The legacy clinical product suite (**Curie Clinic**, **Curie Mobile**, Dei Recovery Finder, and Chrome MV3 extension) remains intact in the workspace as a **dormant minigame** outside the active game roadmap (clinical marks live in [`assets/desktop/`](assets/desktop/)).

## Status at a Glance (through Milestone G32)

| Metric | Value |
| --- | --- |
| Game crates | **77** (`67` headless pure-Rust + `10` Bevy ECS / renderer crates) |
| MCP tools (`ef-engine-mcp`) | **86** |
| CI verification gates (`ef-cli ci verify`) | **65** |
| Headless vertical-slice pillars (`ef-game-app`) | **21** |
| Validated WGSL shaders (`naga 30.0.2`) | **16** (WGSL, SPIR-V 1.0, MSL 2.1) |
| Formal verification ratchets | **17** Kani harnesses · **24** Verus proof fns · **17** Lean `4.35.0` theorems · **33** `#![forbid(unsafe_code)]` crates + Miri + Loom |
| Clean-room policy | Strict clean-room wall enforced via `scripts/check_wall.py` |

## Architecture Highlights

- **Core Card Engine & Story**: Pure-Rust MTG rules simulation (layers, stack, triggers, replacements, recursive subgames, multiplayer Commander), tutorialization, 416+ HSR planar expansion cards, roguelike endgame (Simulated/Divergent Universe style), and PvPvE betrayal mode.
- **Live Bevy `0.20.1` + `wgpu 30.0.2` Rendering**: Offscreen-verified `RenderGraph`, `ef-shader-lab` (`naga 30.0.2` multi-backend shader validation), 2026 neural rendering frontier (DVSM, DiffusionRenderer, LSS hair/fur, cooperative-vector hosiery/foil MLP), virtualized meshlet geometry & sparse asset streaming (`4 MiB` Desktop / `1.5 MiB` Mobile caps), and Bevy `0.20` Solari-aligned lighting & adaptive VRPT (`bevy_light` reuse, Dual-TLAS ping-pong, dielectric/hosiery/foil PSR, 2D CDF `EnvironmentMapLight` NEE).
- **5-Prover Formal Verification**: Kani `0.68.0` bounded model checking, Miri (`-Zmiri-tree-borrows -Zmiri-strict-provenance -Zmiri-deterministic-floats`, zero skips), Loom `0.7.3` async interleaving checks, Verus `0.2026.12.13.c2ee748` deductive proofs, Lean `4.35.0` formal certificates, and monotonic proof/TCB ratchets (`formal/proof-ratchet.json`, `formal/tcb-ratchet.json`).
- **Offline-First CLI & MCP Tooling**: `ef-cli` and `ef-engine-mcp` expose deterministic verification, asset/shader checks, and headless vertical-slice runs without network access.

## Quick Start

```bash
# Run all CI verification gates (65/65)
cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json

# Run the headless Bevy vertical slice (21/21 pillars)
cargo run --offline -p ef-game-app -- --headless-vertical-slice

# Run the live offscreen wgpu renderer check (requires GPU adapter)
cargo run --offline -p ef-game-app -- --render-offscreen

# Check clean-room wall and formal proof / TCB ratchets
python3 scripts/check_wall.py
python3 scripts/check_proof_ratchet.py
```

## Documentation

- Engineering rules: [`AGENTS.md`](AGENTS.md)
- Protocol & workspace book: [`book/src/`](book/src/)
- Game architecture & crate map: [`docs/game/ARCHITECTURE.md`](docs/game/ARCHITECTURE.md)
- Formal verification standards: [`docs/game/FORMAL_VERIFICATION_STANDARDS.md`](docs/game/FORMAL_VERIFICATION_STANDARDS.md)
- Live Bevy `0.20.1` renderer: [`docs/game/BEVY_LIVE_RENDERER_ARCHITECTURE.md`](docs/game/BEVY_LIVE_RENDERER_ARCHITECTURE.md)
- Neural rendering frontier: [`docs/game/NEURAL_RENDERING_FRONTIER_2026.md`](docs/game/NEURAL_RENDERING_FRONTIER_2026.md)
- Virtual geometry & streaming: [`docs/game/VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](docs/game/VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)
- Bevy `0.20` Solari lighting & PSR: [`docs/game/SOLARI_020_LIGHTING_AND_PSR.md`](docs/game/SOLARI_020_LIGHTING_AND_PSR.md)
- MTG engine & MCP reference: [`docs/game/UNIVERSAL_MTG_ENGINE_AND_MCP.md`](docs/game/UNIVERSAL_MTG_ENGINE_AND_MCP.md)
- Arena UX & rules parity: [`docs/game/ARENA_UX_AND_RULES_PARITY.md`](docs/game/ARENA_UX_AND_RULES_PARITY.md)
