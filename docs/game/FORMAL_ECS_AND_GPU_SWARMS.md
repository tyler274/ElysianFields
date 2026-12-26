# Elysian Fields Formal Archetype ECS & GPU-Resident Swarm Architecture (2026)

Authoritative architecture and formal-semantics specification integrating **Anisha Tasnim & Tian Zhao (2026)** into Elysian Fields' **Bevy `0.20.1`** simulation runtime, static schedule verifier (`ef-ecs-verifier`), and portable **`wgpu 30.0.2` / `naga 30.0.2`** GPU-resident swarm sub-ECS (`ef-gpu-ecs-swarms`).

Primary literature citations:

- **Anisha Tasnim & Tian Zhao (2026)**, *"The Essence of Entity Component System"*, Proceedings of the 41st ACM/SIGAPP Symposium on Applied Computing (**ACM SAC '26**) — [`https://arxiv.org/abs/2606.14919`](https://arxiv.org/abs/2606.14919).
- **Anisha Tasnim & Tian Zhao (2026)**, *"The Semantics of Entity Component System"*, ACM SIGAPP Applied Computing Review (**ACR 2026**) — [`https://boyang.cs.uwm.edu/publication/ACR2026_ecs.pdf`](https://boyang.cs.uwm.edu/publication/ACR2026_ecs.pdf).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) · [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md) · [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md) · [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md).

---

## 1. Upstream `bevy_ecs` `0.20.1` vs. GPU-Resident Sub-ECS Ownership Boundary

Elysian Fields enforces a strict **reuse-before-extension** split between the authoritative CPU ECS (**upstream `bevy_ecs` `0.20.1`**) and the fixed-archetype GPU-resident sub-ECS (**`ef-gpu-ecs-swarms`**). We do **not** fork `bevy_ecs` or mirror its dynamic archetype storage for gameplay logic; we offload only homogeneous, high-population visual/simulation swarms whose per-frame structural churn and arithmetic belong on the GPU.

| Concern / Workload | Owner | Archetype Model | Safety & Determinism Boundary |
| --- | --- | --- | --- |
| **Authoritative Rules & Game State** (stack, triggers, zones, state-based actions, turn flow) | Upstream `bevy_ecs` `0.20.1` (`MainWorld`) | Dynamic archetypes, sparse sets, deferred `Commands` | Single source of truth; replay-deterministic; zero GPU read-back |
| **Commander Pods & Multi-Seat Sessions** (up to 4+ seats, Rule 0, politics, redaction) | Upstream `bevy_ecs` `0.20.1` | Dynamic archetypes | Per-seat non-interference and zone conservation verified in Verus |
| **Story Campaign, Stage Play & Roguelike Runs** (cutscenes, encounters, branching nodes) | Upstream `bevy_ecs` `0.20.1` | Dynamic archetypes | Headless Tier 0 simulation; compiles without `bevy_render` or `wgpu` |
| **UI & 10-Screen Client FSM** (`Title`, `Deckbuilder`, `StoryCampaign`, `RoguelikeRun`, `PvPvERaid`, `CommanderLobby`, `MatchTable`, `Stage3dTheater`, `SpectatorBroadcast`, `MetaProgress`) | Upstream `bevy_ecs` `0.20.1` + `ef-live-client-loop` | Bounded resource/state FSM | Validated transition invariants and conflict-free schedule waves |
| **Render Graph Orchestration** (6-node `EfRenderGraph`: `EfBvhRefitNode` → `EfGbufferHosieryNode` → `EfRestirDiGiNode` → `EfNrcCacheNode` → `EfUpscalerCompositeNode` → `EfVfxTabletopNode`) | Upstream `bevy_ecs` `0.20.1` schedule (`RenderGraph`) + `ef-bevy-renderer` | `SystemSet` ordering inside `RenderGraphSystems::Render` | Kahn topological DAG sort + static residual-conflict audit |
| **High-Population Token Swarms** (1,000+ MTG tokens, battlefield horde instances) | **`ef-gpu-ecs-swarms`** (GPU-resident sub-ECS) | Fixed SoA archetype (`TokenSwarm`) | Visual/motion state derived from authoritative counts; `< 5%` CPU |
| **VFX Aura Particles & Path Effects** (spell blooms, Weakness Break waves, status auras) | **`ef-gpu-ecs-swarms`** | Fixed SoA archetype (`VfxAuraParticle`) | Device-side live counter + ping-pong compaction; zero host read-back |
| **Holographic Foil Bursts & Micro-Shards** (reveal sparkles, shatter particles) | **`ef-gpu-ecs-swarms`** | Fixed SoA archetype (`FoilBurstShard`) | Purely visual; deterministic WGSL `Capabilities::empty()` kernels |
| **GPU Strand Proxies** (secondary hair/cord swarm proxy instances) | **`ef-gpu-ecs-swarms`** | Fixed SoA archetype (`StrandProxy`) | Bounded capacity ceiling audited by `ef-gpu-arena-verifier` |

> **Isolation Rule:** Both `ef-ecs-verifier` and `ef-gpu-ecs-swarms` enforce `#![forbid(unsafe_code)]`, remain `wasm32-unknown-unknown`-clean, and carry zero `bevy_render` or `wgpu` dependencies in their pure-Rust core crates. `ef-ecs-verifier` reuses real upstream `bevy::ecs` types to statically audit schedules without replacing Bevy's runtime.

---

## 2. Formal Archetype ECS Semantics & Type-and-Effect Summary

Tasnim & Zhao (ACM SAC '26; ACR 2026) formalize archetype-based ECS engines as a typed imperative calculus with deferred structural mutations and an effect system that statically guarantees conflict-free parallel execution.

### 2.1 Runtime Configuration & Structural Event Queue

A running ECS state is a triple `(H, fr, q)`:

- **`H` (Archetype Heap):** A finite map from archetype signatures (sets of component types) to dense tables of entities and their typed component columns. Each live entity belongs to **exactly one** archetype table (unique ownership / no duplicate rows).
- **`fr` (Active Frame / Statement):** The remaining system statements, parallel compositions, query iterations, or synchronization barriers to execute in the current tick.
- **`q` (Deferred Structural-Event Queue):** Pending structural mutations enqueued by systems (mirroring Bevy `Commands`) that are **not** applied mid-iteration, preserving stable slice views during parallel reads/writes.

Structural mutations are staged as four primitive queued events processed atomically at a sync boundary:

| Rule | Event | Heap Transition Effect | Type-and-Effect Dirtying |
| --- | --- | --- | --- |
| **`E-Cre`** | Create entity with signature `A` | Allocates fresh entity ID `e ∉ dom(H)` and inserts row into table `A` | Marks archetype `A` dirty (`D ← D ∪ {A}`) |
| **`E-Des`** | Destroy entity `e` | Removes `e` from its owning archetype table `A` (swap-remove / logical tombstone) | Marks archetype `A` dirty (`D ← D ∪ {A}`) |
| **`E-Add`** | Add component `c : C` to entity `e ∈ A` | Migrates `e` from table `A` to `A ∪ {C}`, preserving existing columns and initializing `C` | Marks both `A` and `A ∪ {C}` dirty |
| **`E-Rem`** | Remove component `C` from entity `e ∈ A` | Migrates `e` from table `A` to `A \ {C}`, dropping column `C` and preserving remaining columns | Marks both `A` and `A \ {C}` dirty |

### 2.2 Concurrent vs. Residual Conflicts & `T-Sync` Barriers

The type-and-effect system tracks three sets per statement/system: read archetypes **`R`**, mutated component/archetype writes **`W`**, and **dirty archetypes `D`** touched by pending deferred structural events in `q`:

1. **Concurrent Conflicts (within a parallel wave):** Two systems `S1` and `S2` scheduled concurrently cannot share an immediate write-read (`W1 ∩ R2 ≠ ∅`), read-write (`R1 ∩ W2 ≠ ∅`), or write-write (`W1 ∩ W2 ≠ ∅`) overlap on the same component column, nor execute conflicting immediate structural mutations in parallel.
2. **Residual Conflicts (`R ∩ D ≠ ∅`, across sequential waves without sync):** Even when `S1` only *enqueues* deferred `Commands` (`E-Cre` / `E-Des` / `E-Add` / `E-Rem`), those queued events add target archetypes to the dirty set **`D`**. Any downstream system `S2` whose read/query set satisfies **`R2 ∩ D ≠ ∅`** observes a stale or inconsistent world view unless a synchronization barrier flushes `q` first.
3. **`T-Sync` Barrier Clearing (`ApplyDeferred` / `SyncBarrier`):** Typing a synchronization point (`T-Sync`) drains the deferred queue `q` into `H` (`E-Cre`, `E-Des`, `E-Add`, `E-Rem`), restores canonical table density, and resets the dirty effect set to empty (**`D := ∅`**). Subsequent waves start cleanly with zero residual conflicts.

### 2.3 Type-and-Effect Wave Scheduler Flow

```mermaid
flowchart TD
    IN["Input Systems & Queries\n(Read R, Write W, Deferred Dirty D_emit)"]
    CHECK_CONC{"Concurrent Conflict?\n(W_i ∩ (R_j ∪ W_j) ≠ ∅\nor Immediate Mutate)"}
    CHECK_RES{"Residual Conflict?\n(R_next ∩ D_pending ≠ ∅)"}
    PACK["Pack into Current\nParallel Wave_k\n(Disjoint Access, Commutative)"]
    SPLIT["Close Wave_k &\nEmit Explicit SyncBarrier\n(Bevy ApplyDeferred / T-Sync)"]
    FLUSH["Drain Event Queue q into H\n(E-Cre, E-Des, E-Add, E-Rem)\nClear Dirty Set: D := ∅"]
    NEXT["Start Wave_{k+1}\n(Verified Clean: R ∩ D = ∅)"]
    DONE["Emit Deterministic Wave Plan\n(ef-ecs-verifier Report + Digest)"]

    IN --> CHECK_CONC
    CHECK_CONC -- "No" --> CHECK_RES
    CHECK_CONC -- "Yes" --> SPLIT
    CHECK_RES -- "No (R ∩ D = ∅)" --> PACK
    CHECK_RES -- "Yes (R ∩ D ≠ ∅)" --> SPLIT
    SPLIT --> FLUSH
    FLUSH --> NEXT
    PACK --> NEXT
    NEXT -->|"More Systems"| CHECK_CONC
    NEXT -->|"All Scheduled"| DONE
```

### 2.4 Soundness Summary (Lemmas 1–6 & Theorem 1)

| Result (Tasnim & Zhao, 2026) | Formal Statement | Repository Mechanization |
| --- | --- | --- |
| **Lemma 1 — Heap Canonical Forms** | Well-typed heaps `H` keep each live entity in exactly one archetype table with matching column types and lengths | `formal/lean/ArchetypeEcsSoundness.lean` (heap typing & uniqueness) |
| **Lemma 2 — Event Preservation (`E-Cre` / `E-Des` / `E-Add` / `E-Rem`)** | Executing any single well-typed structural event from `q` yields a well-typed heap `H'` (4-case induction) | `formal/lean/ArchetypeEcsSoundness.lean` (4 structural event cases) |
| **Lemma 3 — Iteration Preservation** | Iterating over a matched archetype query table with disjoint column borrows preserves heap typing and entity membership | `formal/lean/ArchetypeEcsSoundness.lean` (query iteration safety) |
| **Lemma 4 — Merge Preservation** | Merging results of parallel, conflict-free sub-waves produces a well-typed heap identical to sequential evaluation | `formal/lean/ArchetypeEcsSoundness.lean` (merge preservation + commutativity) |
| **Lemma 5 — Progress** | Every well-typed non-terminal configuration `(H, fr, q)` with `R ∩ D = ∅` can take a well-defined evaluation step (or flush `q` at `T-Sync`) | `formal/lean/ArchetypeEcsSoundness.lean` (progress theorem) |
| **Lemma 6 — Preservation** | Every evaluation step `(H, fr, q) → (H', fr', q')` preserves well-typedness of heap, residual frame, and deferred event queue | `formal/lean/ArchetypeEcsSoundness.lean` (preservation theorem) |
| **Theorem 1 — Type-and-Effect Soundness** | A well-typed ECS schedule never gets stuck on missing components, dangling rows, or data races; its frame `fr` drains cleanly to empty (`[]` / `nil`) | `formal/lean/ArchetypeEcsSoundness.lean` + `formal/verus/ecs_schedule_and_dual_tlas.rs` + `ef-ecs-verifier` |

In addition to Lemmas 1–6 and Theorem 1, `formal/lean/ArchetypeEcsSoundness.lean` proves **Data-Parallel Disjointness** (per-row updates inside an archetype table commute without aliasing) and **Task-Parallel Commutativity** (effect-disjoint systems in the same wave commute under any scheduling order). All Lean 4 proofs depend strictly on Lean core `Init` with zero `sorry` and zero `axiom` escapes, enforced by `scripts/check_proof_ratchet.py` per [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md).

---

## 3. ACR 2026 GPU-Resident Backend Design (`ef-gpu-ecs-swarms`)

To handle 1,000+ simultaneous MTG tokens, aura particles, and holographic foil bursts without saturating CPU cache bandwidth or issuing per-entity host-to-device uploads, `ef-gpu-ecs-swarms` implements Tasnim & Zhao's ACR 2026 GPU-resident fixed-archetype sub-ECS architecture across portable `wgpu 30.0.2` / WGSL compute shaders (`Capabilities::empty()`, zero hardware-only `enable` pragmas).

### 3.1 Core Data Structures & Memory Layout

- **GPU Structure-of-Arrays (SoA) Archetype Tables:** Four fixed-schema archetypes (`TokenSwarm`, `VfxAuraParticle`, `FoilBurstShard`, `StrandProxy`) store component fields in contiguous column arrays rather than interleaved structs, ensuring coalesced SIMD/warp memory transactions on both desktop GPUs and mobile/WebGPU compute adapters.
- **Device-Side `u32` Live Counters:** Each table maintains a fixed capacity ceiling and a device-side `u32` live element count updated atomically on GPU. Compute passes guard thread execution with `if (idx >= live_count) { return; }` so tail lanes incur zero out-of-bounds access.
- **Dense Entity Index:** Checked lookup arrays (`entity_table`, `entity_row`, `entity_alive`) map logical entity handles to dense table rows. Out-of-range or dead lookups fail closed rather than aliasing stale particle slots.
- **Ping-Pong Double SoA Buffer Compaction:** Rather than stalling on CPU read-back when entities expire or tokens are sacrificed, each archetype owns paired `active_read` and `active_write` SoA buffers. Logical deletions flip a flag during the step pass; the compaction pass atomically appends surviving rows from `active_read` to `active_write`, updates the dense entity index in place, and swaps buffer roles at the sync boundary.
- **Explicit GPU `sync` Reconciliation Pass:** Mirrors the `T-Sync` formal barrier on the device side: resolves staged spawn/destroy/compaction counters, swaps ping-pong bindings, commits the new authoritative device-side `live_count`, and prepares exact indirect arguments for downstream passes.
- **Indirect Compute & Draw Dispatch Arguments:** Builds indirect dispatch tuples (`ceil_div(live_count, 64)`, `1`, `1`) with checked arithmetic (`@workgroup_size(64, 1, 1)`). When `live_count == 0`, dispatch emits a **zero-work skip** so empty archetype pools consume zero shader invocations.
- **48-Byte `FrameStatGpu` Ring Buffer:** Records per-frame telemetry in a fixed **48-byte, 16-byte-aligned** deterministic little-endian struct buffered in a device ring and read back in bulk only at shutdown or golden capture (zero per-frame `map_async` stalls). Lifetime, alignment, and zero-leak conservation across 120-frame swarm soaks are audited through `ef-gpu-arena-verifier::GpuArenaAllocator`.

### 3.2 Fixed 7-Stage GPU-Resident Swarm Pipeline

```mermaid
flowchart LR
    S1["1. Spawn / Event Ingest\n(Staged Command Upload\nto Bounded Slot Ring)"]
    S2["2. Swarm Step Compute\ngpu_ecs_swarm_step.wgsl\ncs_gpu_ecs_swarm_step\n(wg=64, Guard: idx < live)"]
    S3["3. Logical Delete Mark\n(Lifetime <= 0 or\nSacrifice Flag Set)"]
    S4["4. Ping-Pong Compaction\ngpu_ecs_pingpong_compact.wgsl\ncs_gpu_ecs_pingpong_compact\n(read -> atomic append -> write)"]
    S5["5. Explicit GPU Sync\n(Reconcile u32 Live Count,\nSwap read/write, Update\nDense Entity Index)"]
    S6["6. Indirect Args Build\n(ceil_div(live, 64), 1, 1\nZero-Work Skip if live == 0)"]
    S7["7. Indirect Draw & Telemetry\n(Instanced Token/VFX Draw\n+ Append 48 B FrameStatGpu)"]
    RING["48 B FrameStatGpu Ring\n(16 B Aligned, LE Packed,\nBulk Read-Back at Capture)"]

    S1 --> S2
    S2 --> S3
    S3 --> S4
    S4 --> S5
    S5 --> S6
    S6 --> S7
    S7 --> RING
    S5 -. "Next Frame active_read" .-> S2
```

### 3.3 Portable Shader Integration (`ef-shader-lab`)

Both swarm compute kernels compile strictly under `naga 30.0.2` with `ValidationFlags::all()` and **`Capabilities::empty()`** (cross-compiled to `WGSL`, `SPIR-V 1.0`, and `MSL 2.1`, expanding the validated shader catalog from **`16` → `18` validated shaders**):

- **`gpu_ecs_swarm_step.wgsl`** (`cs_gpu_ecs_swarm_step`, `@workgroup_size(64, 1, 1)`): Integrates SoA positions, velocities, and lifetimes guarded by the device-side `u32` live counter and stages logical deletion flags.
- **`gpu_ecs_pingpong_compact.wgsl`** (`cs_gpu_ecs_pingpong_compact`, `@workgroup_size(64, 1, 1)`): Compacts surviving entities from `active_read` to `active_write` via an atomic append counter, refreshes the dense entity index, and populates indirect dispatch arguments.

### 3.4 ACR 2026 Reference Benchmark Context

Published evaluation results reported by Tasnim & Zhao (ACR 2026) characterize the expected scaling envelope of GPU-resident archetype SoA storage with ping-pong compaction and indirect dispatch relative to traditional CPU-driven ECS synchronization:

| Metric (ACR 2026 Published Reference) | Reported Value | Architectural Implication for Elysian Fields |
| --- | ---: | --- |
| **Overall Speedup vs. Baseline** | **`6.4×–6.81×`** | Keeps large token/VFX waves far inside desktop and mobile frame envelopes |
| **Throughput @ 30,000 Entities** | **`418 FPS`** | Comfortable headroom for extreme Commander token floods + stacked auras |
| **Throughput @ 60,000 Entities** | **`260 FPS`** | Smooth degradation under worst-case stress without stalling rules ticks |
| **Frame-Time Stability (CV)** | **`< 1%`** | Predictable latency from fixed-capacity SoA buffers and zero GC/reallocation |
| **Host CPU Utilization** | **`< 5%`** | Reserves CPU budget for deterministic MTG rules, bot AI, and netcode |

*Note: These figures are cited from the published ACR 2026 paper as architectural design targets and motivation; local Elysian Fields runtime verification gates measure deterministic counts, shader ABI digests, zero-leak arena conservation, and 1,024-token + 2,048-VFX stress-soak correctness rather than wall-clock FPS on CI CPUs.*

---

## 4. Crate & Formal-Proof Mapping

| Artifact / Crate | Layer & Isolation | Core Responsibility in Formal ECS & GPU Swarm Stack |
| --- | --- | --- |
| **`ef-ecs-verifier`** | `#![forbid(unsafe_code)]`, Tier 0, `wasm32`-clean, zero `bevy_render`/`wgpu` | Reuses upstream `bevy::ecs` types to statically verify concurrent (`R/W`, `W/W`) and residual (`R ∩ D ≠ ∅`) conflicts, partition systems into deterministic waves separated by `SyncBarrier` / `ApplyDeferred`, and audit `EfRenderGraph` (6 stages) and `ef-live-client-loop` (10-screen FSM). |
| **`ef-gpu-ecs-swarms`** | `#![forbid(unsafe_code)]`, Tier 0, `wasm32`-clean, zero `bevy_render`/`wgpu` | Pure-Rust contract & reference simulator for ACR 2026 GPU-resident SoA archetypes (`TokenSwarm`, `VfxAuraParticle`, `FoilBurstShard`, `StrandProxy`), device-side `u32` live counters, checked dense entity index, ping-pong compaction, GPU `sync` barrier, indirect dispatch args, and 48 B `FrameStatGpu` ring (1,024-token + 2,048-VFX soak). |
| **`ef-shader-lab`** | `#![forbid(unsafe_code)]`, `naga 30.0.2` (`Capabilities::empty()`) | Validates, reflects, and cross-compiles (`WGSL` / `SPIR-V 1.0` / `MSL 2.1`) both swarm compute kernels (`gpu_ecs_swarm_step.wgsl`, `gpu_ecs_pingpong_compact.wgsl`), expanding the catalog from `16` to **`18` validated shaders**. |
| **`ef-gpu-arena-verifier`** | `#![forbid(unsafe_code)]`, **7 Kani proofs** (zero `kani::assume`) | Audits bounded capacity ceilings, alignment, handle generations, and exact zero-leak byte conservation (`live + free == capacity`) for GPU swarm SoA arenas, Dual-TLAS ping-pong buffers, and the 48 B `FrameStatGpu` ring across 120-frame soaks. |
| **`ef-bevy-renderer`** | `#![forbid(unsafe_code)]`, Bevy `0.20.1` `RenderGraph` | Owns the 6-node schedule-based render graph (`EfBvhRefitNode` → `EfGbufferHosieryNode` → `EfRestirDiGiNode` → `EfNrcCacheNode` → `EfUpscalerCompositeNode` → `EfVfxTabletopNode`) audited by `ef-ecs-verifier` and integrates indirect swarm VFX/token draws inside `EfVfxTabletopNode`. |
| **`ef-live-client-loop`** | `#![forbid(unsafe_code)]`, Tier 0, `wasm32`-clean | Owns the 10-screen deterministic `ClientScreen` FSM (`Title` through `MetaProgress`) whose schedule dependencies and deferred transitions are statically audited for residual-conflict freedom by `ef-ecs-verifier`. |
| **`ArchetypeEcsSoundness.lean`** | Lean 4 core `Init` only (`0` `sorry`, `0` `axiom`) | `formal/lean/ArchetypeEcsSoundness.lean` — mechanizes `(H, fr, q)`, `E-Cre`/`E-Des`/`E-Add`/`E-Rem`, `no_conflict` (`R ∩ D = ∅`), `T-Sync` dirty-set clearing, Lemmas 1–6 (Heap Canonical Forms, Event/Iteration/Merge Preservation, Progress, Preservation), Theorem 1 (Soundness), Data-Parallel Disjointness, and Task-Parallel Commutativity. |
| **`ecs_schedule_and_dual_tlas.rs`** | Verus (`0` `admit`, `0` `assume`, `0` `external_body`) | `formal/verus/ecs_schedule_and_dual_tlas.rs` — inductively verifies static ECS wave scheduling (`R ∩ D = ∅` and barrier clearing), bounded GPU `u32` live-counter conservation, and Dual-TLAS ping-pong half-buffer non-overlap with zero-leak conservation (linking back to [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md)). |

---

## 5. Citation Index

| # | Authors & Venue | Title | URL |
| ---: | --- | --- | --- |
| 1 | **Anisha Tasnim & Tian Zhao (2026)**, ACM SAC '26 | *The Essence of Entity Component System* | [`https://arxiv.org/abs/2606.14919`](https://arxiv.org/abs/2606.14919) |
| 2 | **Anisha Tasnim & Tian Zhao (2026)**, ACM SIGAPP ACR 2026 | *The Semantics of Entity Component System* | [`https://boyang.cs.uwm.edu/publication/ACR2026_ecs.pdf`](https://boyang.cs.uwm.edu/publication/ACR2026_ecs.pdf) |
