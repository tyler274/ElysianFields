# Elysian Fields Pre-Production Roadmap (`P1`–`P3`)

Authoritative pre-production execution plan bridging the completed **10-crate headless Rust foundation** (Wave `P1`) through **UX planners, headless ECS shell, and deterministic soak testing** (Wave `P2`) into the **pinned 3D vertical slice** (Wave `P3`) on `Bevy 0.20.1`, `avian3d 0.8`, and `bevy_replicon 0.45`.

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) · [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md) · [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md).

---

## 1. Wave Overview

| Wave | Name | Goal | Primary Deliverables | Gate Type |
| --- | --- | --- | --- | --- |
| **`P1`** | **Headless Foundation** *(complete)* | Prove full MTG + Commander, onboarding, politics, card AST, HSR mechanics, Stage3D, and endgame roguelike invariants with zero GPU or OS coupling | 10 pure-Rust headless crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets`) | Offline `fmt`, `clippy -D warnings`, unit/integration tests, zero `bevy_render`/`wgpu` deps |
| **`P2`** | **UX Planners, Shell & Soak** *(complete)* | Validate client ergonomics, ECS plugin wiring, accessibility parity, and long-run rules stability before full 3D rendering investment | `ef-arena-ux`, `ef-game-shell` (`Bevy 0.20.1` headless ECS shell), `ef-qa-soak` (1,000-game deterministic soak harness) | Zero-panic soak pass, snapshot determinism, headless ECS schedule & `AccessKit` smoke |
| **`P3`** | **3D Vertical Slice** *(headless vertical slice complete)* | Ship a cohesive native + `wasm32` (`/elysianfields`) playable slice covering onboarding, 4-player Commander, endgame roguelike loop, Stage3D, and dormant clinic isolation | `ef-tabletop-3d`, `ef-net-commander`, `ef-vfx-summon`, `ef-vrm-stage`, `ef-roguelike-ui`, `ef-game-app` (`--headless-vertical-slice` CLI) | Offline `fmt`, `clippy -D warnings`, 5-pillar vertical-slice report, fog-of-war & license checks |
| **`G11`** | **Path Tracing, Hair/Cloth/Hosiery & Formal Verification** *(in progress)* | Add physically-based rendering specs, deterministic 120 Hz secondary motion, hosiery/fishnet optics, and formal-verification workflows | `ef-cloth-hair-sim` (XPBD Cosserat hair, panel garment cloth, anisotropic hosiery WGSL), rendering & simulation specs, targeted verification workflows | Zero-NaN 120 Hz stability, monotonic Beer–Lambert optical laws, fail-closed arena budgets |

### Alignment with Workspace Phases (`G0`–`G10`)

- **Wave `P1`** completes the headless domain foundations mapped across `G0`, `G1`, `G6` core mechanics, and `G10` inside [`ARCHITECTURE.md`](./ARCHITECTURE.md).
- **Wave `P2`** establishes the deterministic UX solver, `Bevy 0.20.1` headless shell, and soak verification harness preceding `G2` and `G3`.
- **Wave `P3`** delivers the completed headless 5-pillar vertical slice inside `ef-game-app` uniting focused portions of `G2` (3D Duel Arena), `G3` (4-client replication), `G5` (Act 0 Stage3D runtime), and `G10` (Plane 1 endgame loop) ahead of full multi-planet content scale-out (`G4`, `G6`–`G9`).
- **Phase `G11`** layers real-time path tracing / neural rendering architecture specs, deterministic 120 Hz XPBD hair/cloth/hosiery simulation (`ef-cloth-hair-sim`), performance/memory profiling discipline, and formal-verification workflows on top of the verified `P1`–`P3` foundation.

---

## 2. Wave `P1`: Completed Headless Foundation (10 Crates)

Every Wave `P1` crate targets `edition = "2024"` with `[lints] workspace = true`, compiles identically on host, server, and `wasm32-unknown-unknown`, and depends exclusively on `serde`, `serde_json`, `thiserror`, and approved sibling headless crates—zero `bevy`, zero `bevy_render`, zero `wgpu`, zero windowing, zero audio backends, and zero OS I/O.

| # | Crate | Internal Workspace Dependencies | Core Responsibility |
| --- | --- | --- | --- |
| 1 | **`ef-mtg-cr`** | *(none)* | BOM/CRLF-tolerant parser and query index for `assets/rules/MagicCompRules-20261106.txt` (`RuleNumber`, sections `100`–`900`, glossary, `701`/`702` keywords) |
| 2 | **`ef-mtg-rules`** | `ef-mtg-cr` | Deterministic MTG + Commander kernel: typed IDs, `ColorIdentity`, mana pool/spending, CR 500–514 turn structure, APNAP priority, LIFO stack, CR 613 layers, CR 603 triggers, CR 704.5 SBAs, CR 903 Commander tax/damage, deterministic JSON snapshots |
| 3 | **`ef-mtg-tutorial`** | `ef-mtg-cr`, `ef-mtg-rules` | Live-switchable 4-tier `GuidanceLevel` (`HandHeld`, `ContextualHints`, `CoachOnDemand`, `Experienced`), 5-lesson Herta Space Station curriculum, CR-cited rejection cards, hesitation detector, `CheckpointStack` safe rewind |
| 4 | **`ef-stage3d-core`** | *(none)* | `Stage3dAct` v1.0 (`*.stage3d.json`) schema, strict validator (POSIX path safety, foreign keys, finite bounds, `DistributionProfile::Commercial` fail-closed voice gate, early-volume Spoiler Firewall), and deterministic ARKit-to-VRM `VrmExpressionPose` mapper |
| 5 | **`ef-story-duel`** | `ef-mtg-rules`, `ef-stage3d-core` | Single-player story encounter catalog, 4-player Commander pod orchestrator, deterministic bot AI, and `Stage3dAct` narrative cue bridges |
| 6 | **`ef-roguelike-core`** | `ef-mtg-rules` | 3-plane Divergent & Simulated Universe DAG, deterministic `RunRng`, 10 HSR Paths, Blessings, Dual-Path Equations, Weighted/Negative Curios, `Day`/`Night` Golden Blood's Boons, `ThresholdProtocol` (`0..=8`), co-op voting, `RunSaveFile` extraction |
| 7 | **`ef-currency-wars`** | `ef-mtg-rules` | Currency Wars economy ledger: base/interest/streak income, `ShopLockState`, XP leveling (`3..=10`), `1★ → 2★ → 3★` Star-Merge preserving gear, `2 / 4 / 6` Bonds, symmetric 2-component equipment synthesis, `InvestmentStrategy`, co-op transfers, Archenemy boss scaling |
| 8 | **`ef-mtg-politics`** | `ef-mtg-rules` | Multiplayer Commander politics (`Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`) and strict server-side hidden-information / Fog-of-War snapshot redaction |
| 9 | **`ef-mtg-cards`** | `ef-mtg-cr`, `ef-mtg-rules` | Typed `CardBlueprint` / Effect AST, offline MTGJSON v5 subset importer (zero network calls at runtime), and 16 evergreen Commander staple definitions |
| 10 | **`ef-hsr-sets`** | `ef-mtg-rules` | HSR extended MTG mechanics (Paths, Weakness Break, Ultimate Energy, Boss Phase Sagas) and initial playable planetary pools (`Herta Space Station` 16 cards, `Jarilo-VI` 16 cards, `Penacony` 5 cards) |

---

## 3. Wave `P2`: UX Planners, Headless ECS Shell & Soak Harness

Wave `P2` introduces three focused crates without pulling in GPU presentation dependencies into domain logic:

### 3.1 `ef-arena-ux` (Pure-Rust UX Planning Layer)

- **Headless guarantee:** Zero `bevy_render` / `wgpu` / windowing dependencies. Operates purely on redacted player views (`ef-mtg-politics` projections) and read-only copies of `ef-mtg-rules` state.
- **Core planners:**
  - **Auto-Tapper Solver (Preview + Override):** Computes deterministic land/mana-source tap plans preserving colored flexibility and open instant-speed mana where possible; accepts manual pre-tap locks and emits amber-gold highlight metadata.
  - **Priority-Stop & Full Control Planner:** Maps CR 500–514 turn segments into configurable per-seat stops (own/opponent steps) plus a **Full Control** override that holds priority across every APNAP window.
  - **Stack & Combat Preview Projections:** Emits LIFO resolution order badges (`1` resolves first), predicted damage/lethal/trample rollover breakdowns, multi-block damage-order ribbons, and target-tether endpoints.
  - **Bezier Targeting Arc Descriptors:** Computes normalized curve control points between board slots, hand fans, stack cards, and player avatars so native, `wasm32`, and tests share identical spatial semantics.

### 3.2 `ef-game-shell` (`Bevy 0.20.1` Headless ECS Shell)

- **Engine pin:** `bevy = { version = "0.20.1", default-features = false }` with minimal headless ECS/schedule/asset-event plugins only—no `RenderPlugin`, no `wgpu`, no audio device init, and no windowing plugin inside the shell crate itself.
- **Core modules:**
  - **Mode State Machine:** Exhaustive `ShellMode` enum (`ParlorCarHub`, `DuelArena`, `StageTheater`, `RoguelikeMap`, `CurrencyWarsShop`) with clean entry/exit resource lifecycle and zero stale duel state across transitions.
  - **Command / Snapshot Boundary:** Translates typed input intents into `GameCommand` queues routed either to an in-process authoritative host or a `bevy_replicon 0.45` client channel, applying only redacted view deltas to ECS presentation entities.
  - **Fixed-Timestep Simulation Schedule:** Separates deterministic fixed-tick logic (`FixedUpdate`) from frame-variable visual interpolation.
  - **Accessibility Tree Adapter:** Mirrors active hand slots, battlefield permanents, stack rail items, priority buttons, and stage captions into `AccessKit 0.24.1` semantic nodes with full keyboard navigation parity.

### 3.3 `ef-qa-soak` (1,000-Game Deterministic Soak Harness)

- **Execution model:** Runs purely headless and offline on the host toolchain (`cargo test` / CLI runner) with deterministic seed ranges so any failure reproduces identically from a single `(suite, seed)` pair.
- **Scenario mix across 1,000 games:**
  - `300` 2-player constructed duels using `ef-mtg-cards` staples and `ef-hsr-sets` planetary cards.
  - `300` 4-player Commander pods exercising `ef-story-duel` bots, CR 903 tax/combat lethality, and `ef-mtg-politics` (`Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`).
  - `150` Act 0 guided tutorial walkthroughs across all four `GuidanceLevel` tiers including intentional illegal-action attempts and `CheckpointStack` rewinds.
  - `250` Plane 1 Divergent Universe + Currency Wars hybrid runs covering `DomainKind` traversal, Star-Merge, `2 / 4 / 6` Bonds, equipment synthesis, Boss Phase Sagas, and mid-run save/restore.
- **Mandatory invariance assertions per game:**
  - Zero panics, zero integer overflows, and zero `NaN`/`Inf` numeric states.
  - Bounded turn count, stack depth, and CR 704.5 SBA / CR 603 trigger loop convergence.
  - Bit-exact deterministic `serde_json` snapshot round-trip (`to_snapshot_json` → `from_snapshot_json` yields identical subsequent command outcomes).
  - Zero hidden-information leaks: serialized opponent/spectator redacted views never contain opaque `Library` order, hidden `Hand` card IDs, or face-down permanent true definitions.
  - Zero illegal `Commercial` audio/voice leakage or early-volume Spoiler Firewall violations on any emitted `Stage3dAct` payload.

---

## 4. Wave `P3`: Pinned 3D Vertical Slice

Wave `P3` binds the headless core and `ef-game-shell` to the full 3D rendering, physics, audio, and replication stack on pinned versions:

- **Engine:** `Bevy 0.20.1` (`vulkan`/`metal`/`dx12` native; `webgpu`/`webgl2` `wasm32-unknown-unknown` under `/elysianfields`).
- **Physics & Secondary Motion:** `avian3d 0.8` running on `FixedUpdate` for card deal/hover/slam springs, grave/exile stacks, dice/tokens, and VRM hair/cloth spring-bones.
- **Multiplayer Replication:** `bevy_replicon 0.45` with server-authoritative entity replication, per-client visibility filtering, and typed client commands.
- **Accessibility:** `AccessKit 0.24.1` dual-control parity across mouse, touch, keyboard, and screen reader.

### Three Playable Vertical-Slice Pillars

| Pillar | Scope | Crates Exercised | Player-Facing Proof |
| --- | --- | --- | --- |
| **1. Act 0 Guided Tutorial** | Opening Stage3D curtain + Herta Space Station prologue duel using real CR rules | `ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-stage3d-core`, `ef-hsr-sets`, `ef-arena-ux`, `ef-game-shell` | Live mid-match `GuidanceLevel` switching, explainable CR rejection cards, safe `CheckpointStack` rewind, voiced beat sync via `audio_cue_id`, holographic Path bust fallback |
| **2. 4-Player Commander Skirmish** | Single-seat local bots + networked 4-client pod against an authoritative server | `ef-mtg-rules`, `ef-mtg-cards`, `ef-hsr-sets`, `ef-mtg-politics`, `ef-story-duel`, `ef-arena-ux`, `ef-game-shell`, `bevy_replicon 0.45` | Hidden-info redaction (`CardBack` slots), `Goad`/`Monarch`/`Initiative`/`Voting`/`Deals` HUD, auto-tapper preview + manual override, animated stack rail, Bezier targeting arcs, mid-match reconnect restore |
| **3. Plane 1 Divergent & Currency Wars Run** | Full Plane 1 branching DAG ending in a multi-phase Boss Phase Saga encounter | `ef-roguelike-core`, `ef-currency-wars`, `ef-hsr-sets`, `ef-mtg-rules`, `ef-arena-ux`, `ef-game-shell` | Node navigation & telegraphed boss intent, gold/interest/streak economy, lockable shop, `1★ → 2★ → 3★` Star-Merge preserving gear, `2 / 4 / 6` Bonds, 2-component equipment synthesis, boss phase audio stem transition, `RunSaveFile` resume |

---

## 5. Acyclic Crate Dependency DAG

All crate dependencies flow strictly downward. Cycles are forbidden, zero headless crates depend on `bevy_render` or `wgpu`, and the dormant clinical cartridge remains completely isolated.

```mermaid
flowchart TB
    subgraph P1["Wave P1 — Pure-Rust Headless Domain (zero bevy_render / wgpu)"]
        CR["ef-mtg-cr"]
        STAGE["ef-stage3d-core"]
        RULES["ef-mtg-rules"]
        TUTOR["ef-mtg-tutorial"]
        STORY["ef-story-duel"]
        ROGUE["ef-roguelike-core"]
        CW["ef-currency-wars"]
        POL["ef-mtg-politics"]
        CARDS["ef-mtg-cards"]
        HSR["ef-hsr-sets"]
    end

    subgraph P2["Wave P2 — UX Planners, Headless Shell & Soak"]
        UX["ef-arena-ux\n(zero bevy_render / wgpu)"]
        SHELL["ef-game-shell\n(Bevy 0.20.1 headless ECS)"]
        SOAK["ef-qa-soak\n(1,000-game deterministic runner)"]
    end

    subgraph P3["Wave P3 — Pinned 3D Vertical Slice (native + wasm32)"]
        SRV["ef-game-server\n(bevy_replicon 0.45 host)"]
        CLI["ef-game-client\n(Bevy 0.20.1 + avian3d 0.8 +\nbevy_replicon 0.45 + AccessKit 0.24.1)"]
    end

    subgraph Dormant["Dormant Cartridge Boundary"]
        CLINIC["ef-clinic-* / ef-mobile-*\n(zero edges to or from game crates)"]
    end

    CR --> RULES
    CR --> TUTOR
    CR --> CARDS
    RULES --> TUTOR
    RULES --> STORY
    RULES --> ROGUE
    RULES --> CW
    RULES --> POL
    RULES --> CARDS
    RULES --> HSR
    STAGE --> STORY

    RULES --> UX
    POL --> UX
    TUTOR --> UX
    HSR --> UX

    UX --> SHELL
    STORY --> SHELL
    ROGUE --> SHELL
    CW --> SHELL
    STAGE --> SHELL

    CARDS --> SOAK
    HSR --> SOAK
    POL --> SOAK
    STORY --> SOAK
    TUTOR --> SOAK
    ROGUE --> SOAK
    CW --> SOAK

    POL --> SRV
    CARDS --> SRV
    HSR --> SRV
    STORY --> SRV
    ROGUE --> SRV
    CW --> SRV
    STAGE --> SRV
    TUTOR --> SRV

    SHELL --> CLI
    SRV <-->|"Typed commands &\nredacted snapshots"| CLI
    Dormant -. "inactive feature gate only" .- CLI
```

### Boundary Enforcement Requirements

- Extend `ef-boundaries::is_headless_crate` as new Wave `P1`/`P2`/`P3` crates land so every game headless crate (`ef-mtg-*`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-hsr-sets`, `ef-arena-ux`, `ef-qa-soak`, `ef-game-server`) is automatically blocked from depending on `bevy_render`, `wgpu`, or windowing crates.
- Enforce zero game-to-clinic and zero clinic-to-game imports inside `ef-boundaries`.
- Keep all `P1` and `P2` crates compiling cleanly for both native host and `wasm32-unknown-unknown` (with `ef-qa-soak` host-only CLI execution).

---

## 6. Vertical-Slice Exit Criteria

Every criterion below must pass before promoting Wave `P3` out of pre-production into full campaign content production (`G4`–`G9`).

### 6.1 CI Gates & Workspace Budgets

| Check | Requirement | Target Budget |
| --- | --- | --- |
| Toolchain & lint hygiene | Pinned Rust `1.99.1`, `edition = "2024"`, `cargo fmt -- --check`, `cargo clippy --all-targets --offline -- -D warnings` | Zero warnings |
| Offline test suite | All 10 `P1` crates + `ef-arena-ux` + `ef-game-shell` + `ef-boundaries` green with `--offline` | `rust-native` <= `240s` |
| WebAssembly delivery | `wasm32-unknown-unknown` release build (`strip = "symbols"`, `lto = "thin"`) mounted under `/elysianfields` | `rust-wasm` <= `240s` |
| License & dependency audit | `cargo-deny` clean; zero forbidden copyleft or unapproved runtime network dependencies | `cargo-deny` <= `90s` |
| PR & deploy turnaround | Full PR feedback and client-only merge-to-live checks within workspace CI budgets | PR <= `360s`, client merge <= `240s`, full merge <= `480s` |

### 6.2 Visual Regression Snapshots

Golden image captures execute on a deterministic reference viewport (`1280×720`, fixed camera rig, seeded lighting, disabled variable jitter) across native and `wasm32` backends:

1. **Duel Arena tabletop idle** — Card geometry, bevel specular, mana/Keyrune glyph legibility, and Path-tinted table mat.
2. **Auto-tapper hover preview** — Amber-gold proposed land highlights plus remaining open-mana pips.
3. **Animated stack rail + Bezier targeting arc** — Depth `>= 2` stack column with numbered LIFO badges (`1`, `2`) and volumetric tether.
4. **Act 0 tutorial card & CR rejection pill** — Clean typography, high-contrast focus ring, readable rule citation drawer.
5. **4-Player Commander pod layout** — Opaque opponent `CardBack` hand slots, Monarch/Initiative badges, Goad arrows, life/commander-damage pips.
6. **Holographic summon mid-dissolve** — Scanline Fresnel shader pass with Path sigil disc and clean fallback parallax-plate capture.
7. **Stage3D proscenium & subtitle bar** — VRM/bust framing, `VrmExpressionPose` neutral vs. expressive beat, crisp ReadAlong highlight.
8. **Plane 1 DAG map & Currency Wars shop bar** — Branching nodes, telegraphed boss intent icon, star-merged unit badges, and `2 / 4 / 6` Bond counters.

Threshold: `<= 0.5%` per-pixel delta above perceptual threshold (`ΔE`) on matching GPU backend; `<= 2.0%` cross-backend delta between native and `wasm32`. Any intentional visual change requires updating and reviewing the golden baseline alongside the PR.

### 6.3 Soak Test Invariants (`ef-qa-soak`)

- `1,000 / 1,000` seeded games complete cleanly with zero panics, zero infinite loops, and zero unrecoverable errors.
- `100%` of sampled mid-game `serde_json` snapshot restores resume with identical final outcomes and event logs.
- `0` hidden-information leaks detected across all 4-player Commander pod view projections and spectator snapshots.
- `100%` of `ef-mtg-politics` edge cases verified (Goad attack redirection, Monarch transfer on combat damage/loss, Initiative room progression, tie-broken Voting, and expired/broken Deals).
- `100%` of Currency Wars gold-conservation, interest-cap, Star-Merge gear-preservation, and symmetric 2-component synthesis invariants verified.

### 6.4 Onboarding Usability Checks

- A first-time tester completes Act 0 Guided Tutorial from opening Stage3D beat through victory with `HandHeld` enabled without external documentation.
- Live mid-match switching across `HandHeld` → `ContextualHints` → `CoachOnDemand` → `Experienced` and back updates HUD cues on the next tick without dropping priority or mutating the replay log.
- Attempting an illegal play (second land drop, insufficient mana, summoning sickness, unpaid commander tax) displays a plain-language rejection card citing the exact `ef-mtg-cr` `RuleNumber` and a concrete next action.
- `CheckpointStack` rewind cleanly restores pre-misclick state in tutorial/story modes without leaving orphaned VFX, stack arrows, or audio loops.
- Full keyboard navigation and `AccessKit 0.24.1` semantic focus pass across hand, battlefield, stack rail, priority controls, and stage captions.

### 6.5 Commercial Fail-Closed Licensing & Spoiler Firewall Checks

- Running `ef-stage3d-core::validate_act` under `DistributionProfile::Commercial` fails closed on every `CastEntry` marked `non_commercial_only: true` and passes cleanly when swapped to the Apache-compatible `design_prompt` / narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).
- Non-commercial music stems carry explicit license metadata and swap cleanly or mute under `DistributionProfile::Commercial` with zero silent fallthrough.
- Early-volume Spoiler Firewall checks (`book-01`..`book-04b`, `n1-*`..`n4-*`, `nc*`) pass with zero restricted late-arc frame-narrator identity tokens in prose, subtitles, *Dramatis Personae*, Data Bank entries, or card flavor text.

---

## 7. Scope Guardrails (Deferred Beyond Wave `P3`)

To keep the vertical slice sharp and shippable, the following remain explicitly deferred to `G4`–`G9`:

- Full multi-planet card pools beyond vertical-slice starter slices (`Xianzhou Luofu`, full 250-card `Penacony` pod draft pool, `Amphoreus`, `Planarcadia`).
- Full 5-Act Stage3D cycles for Books 2–5B and Parlor Car deck-modification anomalies beyond the hub shell preview.
- Optional live webcam/OSC VTuber pose streaming (the `VrmExpressionPose` input seam is fixed in `P3`; live transport plugs in later).
- Production matchmaking, ranked queues, and cross-platform store packaging.

---

## 8. Phase `G11`: Path Tracing, Hair/Cloth/Hosiery & Formal Verification

Following completion of the `P1`–`P3` headless vertical slice in `ef-game-app`, Phase `G11` targets next-generation fidelity, deterministic secondary motion, and rigorous correctness verification:

1. **Path Tracing & Neural Rendering** — Hybrid raster/path-traced lighting budgets, denoising/upscaling seams, and asset authoring guardrails documented separately from the headless simulation crates so native GPU upgrades never contaminate `wasm32` or rules builds.
2. **120 Hz Hair, Cloth & Hosiery Simulation (`ef-cloth-hair-sim`)** — Pure-Rust deterministic XPBD Cosserat hair strands, pinned panel garment cloth with capsule SDF non-penetration, strain-coupled Beer–Lambert sheer/opaque hosiery optics, band-limited analytical diamond/hex fishnet coverage, and fail-closed `SimulationArenaBudget` caps paired with a standalone WGSL shader.
3. **Performance & Memory Profiling** — Frame-time budgets, zero-allocation hot simulation ticks, and explicit arena caps verified on native and headless runners.
4. **Formal Verification & Safety Proofs** — Targeted bounded model checking, property testing, and UB/aliasing verification for core MTG invariants, fog-of-war redaction, currency conservation, and fixed-timestep physics stability.
