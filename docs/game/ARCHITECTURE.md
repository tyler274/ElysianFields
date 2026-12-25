# Elysian Fields Game Architecture

Authoritative architecture specification for the **Elysian Fields** clean-room collectible card game, 3D duel arena, animated stage-play theater, and meta-campaign hub inside the Elysian Realm Rust workspace.

---

## 1. Architectural Principles

1. **Core P0 product pillar.** Full MTG + Commander rules simulation, enjoyable single-player story encounters, multiplayer 4-player Commander pods, and gentle, live-switchable new-player tutorialization form one unified P0 pillar (see [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md)). Onboarding executes directly on the real rules engine rather than a simplified substitute.
2. **Single authoritative domain state.** Rules evaluation, adaptive tutorial guidance, multiplayer politics and hidden-information redaction, typed card blueprints, HSR planar mechanics, story/pod orchestration, endgame roguelike & economy progression, campaign progression, and stage-play interchange schemas live in pure-Rust headless crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets`). Clients render projections and submit typed commands; clients never hold a second authoritative game store.
3. **Headless core purity.** Domain and server crates never depend on `bevy_render`, `wgpu`, windowing, audio backends, or browser APIs. Workspace architecture tests in `ef-boundaries` enforce this boundary continuously.
4. **Compile-time invariants.** Card zones, phases, steps, colors, mana costs, loss conditions, guidance tiers, distribution profiles, and stage zones are modeled as exhaustive Rust enums and newtypes with `#[lints] workspace = true` (`edition = "2024"`, Rust toolchain pinned by `rust-toolchain.toml`). Boolean flag soup, raw stringly-typed IDs, and wildcard fallback arms are prohibited.
5. **Dual-target delivery.** The client targets native desktop (Linux, macOS, Windows) and WebAssembly (`wasm32-unknown-unknown`) mounted under the `/elysianfields` subpath. Release builds use symbol stripping and ThinLTO to stay within CI size and latency budgets.
6. **Clean-room rules authority.** Every Magic: The Gathering rules invariant derives exclusively from the checked-in official **Comprehensive Rules** (`assets/rules/MagicCompRules-20261106.txt`, effective November 6, 2026), parsed by `ef-mtg-cr`.

---

## 2. Layered Workspace & ECS Architecture

```mermaid
flowchart TB
    subgraph Headless["Headless Authoritative Domain Layer (zero bevy_render / wgpu)"]
        CR["ef-mtg-cr\nOfficial CR parser & query index\n(MagicCompRules-20261106.txt)"]
        RULES["ef-mtg-rules\nDeterministic MTG + Commander kernel\n& typed Effect AST"]
        TUTOR["ef-mtg-tutorial\n4-tier GuidanceLevel, 5-lesson\ncurriculum & hesitation director"]
        STORY["ef-story-duel\nStory encounters, 4-player Commander\npod orchestrator & deterministic bot AI"]
        STAGE["ef-stage3d-core\nStage3dAct v1.0 schema, validator,\nSpoiler Firewall & ARKit-to-VRM mapper"]
        ROGUELIKE["ef-roguelike-core\n3-plane Divergent & Simulated\nUniverse DAG, Equations & Co-Op"]
        CURRENCY["ef-currency-wars\nGold economy, shop, Star-Merge,\nBonds, synthesis & raid ledger"]
        POLITICS["ef-mtg-politics\nGoad, Monarch, Initiative, Voting,\nDeals & Fog-of-War redaction"]
        CARDS["ef-mtg-cards\nTyped CardBlueprint AST, offline\nMTGJSON importer & staples"]
        HSRSETS["ef-hsr-sets\nPaths, Weakness Break, Ultimates,\nBoss Sagas & planetary sets"]
        CAMPAIGN["ef-campaign-core (G4+)\nParlor Car state, deck anomalies,\nplanar arc unlocks"]
        SERVER["ef-game-server (G3+)\nAuthoritative match host,\nhidden-info view projector,\nbevy_replicon 0.45 transport"]
    end

    subgraph Client["3D Presentation Client (Bevy 0.20.1 — native + wasm32)"]
        NET["Replication & Snapshot Adapter\nbevy_replicon 0.45 client channels"]
        PHYS["Tabletop Physics & Gestures\navian3d 0.8 (springs, arcs, collision)"]
        RENDER["Arena, Holograms & Stage Renderer\nBevy PBR, VRM/glTF rigs, camera rig"]
        AUDIO["Spatial Audio & Lip-Sync Bridge\nVoicebox/ReadAlong + HOYO-MiX stems"]
        A11Y["Accessibility Bridge\nAccessKit 0.24.1 semantic tree"]
    end

    subgraph Dormant["Dormant Cartridge Boundary (feature/route-gated)"]
        CLINIC["ef-clinic-* / ef-mobile-*\n(decoupled product crates,\nzero dependency from game crates)"]
    end

    CR --> RULES
    CR --> TUTOR
    CR --> CARDS
    RULES --> TUTOR
    RULES --> STORY
    RULES --> ROGUELIKE
    RULES --> CURRENCY
    RULES --> POLITICS
    RULES --> CARDS
    RULES --> HSRSETS
    STAGE --> STORY
    RULES --> SERVER
    TUTOR --> SERVER
    STORY --> SERVER
    STAGE --> SERVER
    ROGUELIKE --> SERVER
    CURRENCY --> SERVER
    POLITICS --> SERVER
    CARDS --> SERVER
    HSRSETS --> SERVER
    CAMPAIGN --> SERVER
    SERVER <-->|"Typed commands &\nredacted snapshots"| NET
    NET --> RENDER
    NET --> PHYS
    NET --> AUDIO
    NET --> A11Y
    STAGE --> RENDER
    STAGE --> AUDIO
    Dormant -. "inactive feature gate only" .- Client
```

### 2.1 Technology Stack (Client Runtime)

| Layer | Crate / Technology | Role | Target Notes |
| --- | --- | --- | --- |
| Engine & ECS | `Bevy 0.20.1` (`default-features = false`, explicit feature sets) | Entity Component System, scheduling, PBR rendering, asset pipeline, scene graph | Native (`vulkan`/`metal`/`dx12`) + `wasm32` (`webgpu`/`webgl2`) |
| Physics & Secondary Motion | `avian3d 0.8` | Card deal/hover/slam springs, grave/exile stacks, tabletop dice/tokens, avatar hair/cloth secondary motion | Deterministic fixed timestep (`FixedUpdate`) decoupled from render FPS |
| Multiplayer Replication | `bevy_replicon 0.45` | Server-authoritative entity/state replication, per-client visibility filtering, typed client commands | Native UDP/WebTransport + `wasm32` WebSocket/WebTransport transport |
| Accessibility | `AccessKit 0.24.1` | Semantic UI tree for hand, battlefield, stack rail, priority controls, card oracle text, and stage subtitles | Full keyboard & screen-reader parity alongside 3D mouse/touch gestures |
| Rules & Domain | `ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets` | Pure-Rust, `serde` + `serde_json` + `thiserror`, zero `bevy_render`/`wgpu`/OS dependencies | Compiles identically on host, server, and `wasm32` |

---

## 3. Strict Headless vs. Client Separation

### 3.1 Headless Crates

- **`ef-mtg-cr`**: Parses `assets/rules/MagicCompRules-20261106.txt` (BOM- and CRLF-tolerant) into strongly typed `RuleNumber`, `RuleSection` (`100`–`900`), `RuleEntry` (with attached `Example:` blocks), glossary entries, and keyword ability/action indexes (`701`/`702`).
- **`ef-mtg-rules`**: Implements the deterministic state machine backed by CR citations:
  - Typed identifiers (`PlayerId`, `ObjectId`, `CardDefId`, `ZoneId`, `AbilityId`).
  - Bitmask `ColorIdentity`, exact `ManaSymbol` / `ManaCost` / `ManaPool` spending, and typed `ManaError`.
  - Ordered `ZoneKind` containers (`Library`, `Hand`, `Battlefield`, `Graveyard`, `Stack`, `Exile`, `Command`; ante intentionally omitted).
  - Exact CR 500–514 turn structure (`Phase` and `Step` enums across 12 distinct segments), `TurnOrder`, and APNAP `PriorityState`.
  - LIFO `Stack` for spells, activated abilities, and triggered abilities.
  - CR 903 Commander support: deck validation (1–2 eligible commanders, 100 cards, singleton with basic-land exception, color identity subset), escalating commander tax (`2 * casts`), and per-commander combat damage tracking (`>= 21` lethal threshold).
  - `GameState` with deterministic JSON snapshot/restore (`to_snapshot_json` / `from_snapshot_json`), pure `check_state_based_actions()` evaluation (CR 704.5), and `apply_sba()` execution.
- **`ef-mtg-tutorial`**: Headless progressive onboarding and adaptive coaching director (zero `bevy_render`/`wgpu` dependencies). Owns the live-switchable 4-tier `GuidanceLevel` policy, 5-lesson Herta Space Station curriculum, explainable CR-cited rejection cards, hesitation detection with typed `voice_cue_id` nudges, and `CheckpointStack` safe-rewind policy (detailed in [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md)).
- **`ef-story-duel`**: Headless single-player story encounter catalog, 4-player Commander pod orchestrator, and deterministic bot AI (zero `bevy_render`/`wgpu` dependencies). Bridges authoritative `ef-mtg-rules` encounters with `ef-stage3d-core` narrative cues.
- **`ef-stage3d-core`**: Consumes `Stage3dAct` v1.0 manifests (`*.stage3d.json`), enforces foreign-key/range/path-traversal/licensing/spoiler-firewall invariants, and deterministically maps beat moods, intensities, non-verbal tags, and ARKit blendshape hints to `VrmExpressionPose`.
- **`ef-roguelike-core`**: Headless 3-plane Divergent & Simulated Universe roguelike engine (zero `bevy_render`/`wgpu` dependencies). Owns deterministic `RunRng`, the branching `DomainKind` DAG, 10 HSR Paths, Blessings, Dual-Path Equations (`Dormant` → `Active` → `Expanded`), Weighted/Negative Curios, `Day`/`Night` Golden Blood's Boons, `ThresholdProtocol` (`0..=8`), co-op map voting with pooled Equation counting, and `RunSaveFile` extraction (detailed in [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md)).
- **`ef-currency-wars`**: Headless Currency Wars economy and co-op raid ledger engine (zero `bevy_render`/`wgpu` dependencies). Owns base/interest/streak income, `ShopLockState`, XP leveling (`3..=10`), `1★ → 2★ → 3★` Star-Merge preserving gear, `2 / 4 / 6` Bonds (unique deployed units across `OnField` + `OffField`), symmetric 2-component equipment synthesis, `InvestmentStrategy` perks, bounded cross-seat transfers/gifting, and Archenemy boss scaling (detailed in [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md)).
- **`ef-mtg-politics`**: Headless multiplayer Commander politics and visibility projection engine (zero `bevy_render`/`wgpu` dependencies). Owns `Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`, and Fog-of-War redaction across player and spectator views.
- **`ef-mtg-cards`**: Headless typed `CardBlueprint` / Effect AST, offline MTGJSON v5 subset importer, and evergreen Commander staple registry (zero `bevy_render`/`wgpu` dependencies).
- **`ef-hsr-sets`**: Headless HSR extended MTG mechanics (Paths, Weakness Break, Ultimate Energy, Boss Phase Sagas) and playable planetary card pools (zero `bevy_render`/`wgpu` dependencies; detailed in [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md)).

### 3.2 MTG Arena-Grade 3D Client UX

All presentation ergonomics live solely in the client crate and translate player intent into typed `GameCommand` messages validated by the authoritative server:

- **Auto-Tapper Solver (Preview + Override)**: Computes a candidate land/mana-source tap plan for a hovered spell or ability using a pure read-only copy of the player's visible `ManaPool` and untapped mana sources. Highlights the proposed lands in amber-gold on hover; players can always manually tap individual sources before committing.
- **Configurable Priority Stops**: Visual phase/step rail mirroring CR 500–514 (`Untap` through `Cleanup`). Players pin per-step stops (e.g., opponent's `Upkeep`, `End of Combat`, own `End`) and toggle **Full Control** to hold priority across every APNAP window.
- **Animated Stack Rail**: Right-hand LIFO vertical stack column anchored to the 3D arena camera. Each pushed spell or ability expands with a glowing target tether to its chosen target(s), controller portrait, and live response timer.
- **Bezier Targeting Arcs**: Declaring attackers, blockers, or spell targets projects volumetric Bezier arcs anchored from the source permanent's 3D transform to the target's bounding anchor (or player avatar). Multi-block assignments render numbered damage-order ribbons.
- **Physics-Driven Card Gestures**: `avian3d 0.8` drives kinematic/spring targets for fanning cards in hand, peeking zoomed inspect cards, smooth Bezier draw flights, slight board tilt/recoil on heavy combat slams, and haptic-style camera micro-shake on Weakness Break or lethal hits.
- **Accessible Dual Control**: Every drag, arc, and hover action has an equivalent keyboard focus path and `AccessKit 0.24.1` node action so players using keyboards or screen readers have identical competitive speed and clarity.

---

## 4. Authoritative Rules Server & Hidden-Information Multiplayer

### 4.1 Deterministic State & Command Pipeline

```mermaid
sequenceDiagram
    participant C as Client (Bevy + bevy_replicon)
    participant S as Authoritative Server (ef-mtg-rules)
    participant P as Visibility Projector

    C->>S: GameCommand { seq, player_id, action, targets }
    S->>S: Validate priority holder, legality, mana payment (CR 601/602/605)
    S->>S: Mutate authoritative GameState & record deterministic event log
    S->>S: Loop CR 704.5 SBA checks + CR 603 trigger queue until quiescent
    S->>P: Project per-viewer RedactedGameView (per PlayerId + Spectator)
    P-->>C: Replicated delta + opaque CardBack slots for hidden zones
    Note over C: Reconciles local visual state;\nnever mutates rules truth locally
```

### 4.2 Hidden-Information Commander Replication Model

Traditional desktop card-engine clients often leak full board internals or block UI responsiveness behind synchronous modal dialogs. Elysian Fields enforces strict server-side information hiding and non-blocking event-driven UX:

| Zone / Fact | Owner | Opponents | Spectators (Default) |
| --- | --- | --- | --- |
| `Library` order & contents | Hidden (count + known scry/top-reveal subset) | Hidden (count only) | Hidden (count only) |
| `Hand` | Full card defs + playability hints | Opaque `CardBack(ObjectId)` count/order slots | Hidden unless broadcast delay/reveal mode |
| `Battlefield` (face-up) | Full permanent state, counters, damage | Full permanent state, counters, damage | Full permanent state |
| `Battlefield` (face-down) | True card def + face-down characteristics | Face-down proxy metadata only | Face-down proxy metadata only |
| `Graveyard` / `Exile` (public) | Full card defs | Full card defs | Full card defs |
| `Exile` (face-down) | Revealed only if viewer has permission | Opaque slot | Opaque slot |
| `Command` | Full commander def + tax + combat damage | Full commander def + tax + combat damage | Full commander def + tax + combat damage |
| `Stack` | Full item, chosen modes, targets | Full item, chosen modes, targets | Full item, chosen modes, targets |

- **Rollback-safe replays & reconnects**: Because `GameState` snapshots serialize deterministically via `serde` and every command is appended to a monotonic sequence log, disconnecting players can rejoin a 4-player Commander pod cleanly by restoring the latest redacted snapshot plus event tail.
- **Anti-cheat by construction**: Hidden card definitions never leave the server process unless the receiving `PlayerId` has an explicit CR reveal permission.

---

## 5. Dormant Healthcare / Clinic Crate Boundary

Elysian Fields shares a repository with the dormant clinical product suite (`ef-clinic-*`, `ef-mobile-*`, `ef-connected-care`, `ef-clinical-lib`, `ef-patient-bank`, `ef-extension`, `ef-public-site`). Strict product isolation rules keep these boundaries permanent:

1. **Zero game-to-clinic imports.** No crate under the game subsystem (`ef-mtg-*`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-hsr-sets`, future `ef-campaign-core`, `ef-game-*`) may depend on any `ef-clinic-*`, `ef-mobile-*`, or clinical domain crate.
2. **Zero clinic-to-game imports.** Clinical crates never import Bevy game assets, card engines, or stage-play manifests.
3. **Feature & route gate only.** The game launcher exposes the clinic suite conceptually as an inactive, unmounted cartridge slot (see `INSCRYPTION_META_DESIGN.md`). Enabling any bridge requires an explicit workspace feature flag and separate authenticated process boundary so zero protected health data, clinical accounts, or clinical persistence ever enter a game bundle.
4. **Automated enforcement.** `ef-boundaries` validates dependency graphs and forbids cross-product leakage during workspace checks.

---

## 6. Workspace Crate Roadmap (`G0`–`G10`)

For the Wave `P1`–`P3` pre-production execution plan and vertical-slice exit criteria, see [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md). For 3D card/rig/shader/audio contracts and `/elysianfields` `wasm32` streaming budgets, see [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md).

| Phase | Scope | Primary Crates / Artifacts | Exit Gate |
| --- | --- | --- | --- |
| **G0** | Foundation, clean-room specs, CR parser, headless MTG + Commander kernel, Stage3D v1.0 schema | `docs/game/*`, `ef-mtg-cr`, `ef-mtg-rules`, `ef-stage3d-core` | Offline `fmt`, `clippy -D warnings`, unit & CR integration tests green |
| **G1** | P0 core rules simulation, continuous effects / stack / trigger pipeline, single-player story encounters, 4-player Commander pod orchestrator, deterministic bot AI, and guided new-player tutorialization | `ef-mtg-rules` (expanded), `ef-mtg-tutorial`, `ef-story-duel`, `docs/game/TUTORIAL_AND_ONBOARDING.md` | Deterministic scenario suite covering layers 1–7, Weakness Break, Ultimate Energy, 5-lesson curriculum, story duels, and 4-seat Commander bot pods |
| **G2** | Headless game client harness & minimal playable 3D Duel Arena (`Bevy 0.20.1` + `avian3d 0.8` + `AccessKit 0.24.1`) | `ef-game-client` | Playable local duel (goldfish + AI sparring), auto-tapper preview, stack rail, targeting arcs |
| **G3** | Authoritative multiplayer server & 4-player Commander pod replication (`bevy_replicon 0.45`) with hidden-information projector | `ef-game-server`, `ef-game-net` | 4-client integration test proving zero hidden-info leaks, reconnect snapshot restore |
| **G4** | Parlor Car diegetic 3D hub, cross-genre campaign state, deck-modification anomalies, Spoiler Firewall progression | `ef-campaign-core`, Parlor Car scene module | End-to-end hub transition: Parlor Car → Duel Arena → Stage Play Theater → return |
| **G5** | Stage3D VTuber theater runtime, VRM/glTF avatars, spring-bone physics, ARKit-to-VRM lip-sync, dual-engine audio cues | `ef-stage3d-runtime`, `ef-audio-bridge` | 1:1 `audio_cue_id` playback sync, commercial fail-closed voice gate verified |
| **G6** | Planetary Set Packs 1–3 (`Herta Space Station`, `Jarilo-VI`, `Xianzhou Luofu`) + boss phase transforms & holographic summons | `assets/sets/*`, `ef-mtg-sets` | Playable prologue + first two arc campaigns, draft/deck validation green |
| **G7** | `Penacony` 250-card Commander draft set, allied-pair designated commanders, dynamic HOYO-MiX boss-phase audio transitions | `assets/sets/penacony/*`, draft engine | Full 4-player pod draft + sealed deck verification |
| **G8** | `Amphoreus` & `Planarcadia` sets, Elation meta-rule twists, full Books 1–4B Spoiler Firewall audit | `assets/sets/amphoreus/*`, `assets/sets/planarcadia/*` | Complete campaign arc progression + firewall lint pass |
| **G9** | `wasm32` web delivery optimization under `/elysianfields`, cross-platform packaging, AccessKit screen-reader certification, CI budget lock | `web/`, CI pipelines | Native + `wasm32` release parity within defined CI budgets |
| **G10** | Endgame roguelike loop: 3-plane Divergent & Simulated Universe DAG, Currency Wars economy/shop/Star-Merge/Bonds/synthesis, Threshold Protocol `0..=8`, 2–4p Co-Op Archenemy raids, and `GuidanceLevel` tooltips | `ef-roguelike-core`, `ef-currency-wars`, `docs/game/ENDGAME_ROGUELIKE.md` | Pure-Rust headless unit & integration suites green (`fmt`, `clippy -D warnings`, `test --offline`), zero `bevy_render`/`wgpu` deps |
