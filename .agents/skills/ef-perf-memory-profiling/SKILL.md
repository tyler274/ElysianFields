---
name: ef-perf-memory-profiling
description: Enforces Elysian Fields tiered performance verification, GPU timestamp profiling, p50/p95/p99 frame budgets, zero-allocation hot-loop discipline, explicit VRAM/RAM arena budgets, hardware labeling, and fail-closed JSON differential regression ratchets. Use when profiling frame times, optimizing CPU/GPU passes, sizing arenas, or setting up performance gates.
---

# Elysian Fields Performance & Memory Profiling

Use this skill when benchmarking, optimizing, sizing memory arenas, or auditing regressions across headless simulation, physics, replication, and hardware ray-traced rendering.

Performance is a hard correctness contract, not a late polish phase. Exceeding a CI latency cap, frame-time budget, arena bound, or regression ratchet fails the gate just like a failing test.

---

## 1. Tiered Verification Before GPU Runs

Always clear cheaper deterministic tiers before spending GPU time or comparing rendered frame timings:

| Tier | Environment | Primary Gate | Budget / Target |
| --- | --- | --- | --- |
| **Tier 0** | Headless CI (no GPU, `--offline`) | Workspace `fmt`, `clippy -D warnings` (native + `wasm32`), unit/integration tests, and **1,000-game deterministic soak** (`ef-qa-soak`) | 1,000-game soak **`< 2 s`**; PR feedback CI within `docs/ci/budgets.json` (`360 s`) |
| **Tier 1** | Desktop RT-Core GPU (Vulkan / DXR / Metal) | Path-traced passes, ReSTIR DI/GI/PT, NRC, upscaler/RR, 120 Hz hair/cloth/hosiery | `60 FPS` (`16.67 ms`) native; `120 FPS` (`8.33 ms`) with Frame Gen or perf tier |
| **Tier 2** | Mobile SoC (Vulkan / Metal) | Inline ray queries, half-res temporal GI, ribbon/card hair LOD | `60 FPS` (`16.67 ms`) sustained within thermal budget |
| **Tier 3** | Browser WebGPU (`wasm32-unknown-unknown` under `/elysianfields`) | Compute BVH / hybrid raster + RT fallback, compressed textures, streaming bundle | `30–60 FPS` (`16.67–33.33 ms`) |

Never run GPU benchmarks to chase a simulation regression that `Tier 0` already catches in under two seconds.

---

## 2. Explicit Hardware Labeling Rule

Every benchmark log, baseline JSON, and performance report **must** label the exact execution class. Never mix, average, or compare numbers across different classes:

- `headless-ci` - Pure CPU deterministic simulation, soak, and parser workloads (no GPU context).
- `software-webgpu` - Emulated/software WebGPU adapter (e.g., headless browser verification). Functional parity only, never valid for FPS sign-off.
- `mobile-soc` - Named mobile SoC, GPU driver version, thermal state (cold vs. sustained), and render scale.
- `desktop-rt-gpu` - Named discrete GPU with hardware RT cores, driver version, API (`vulkan` / `dxr12` / `metal`), native resolution, upscaler mode, and Frame Gen on/off state.

If a measurement lacks its hardware label, resolution, API, and upscaler state, treat the measurement as **invalid** and re-collect it.

---

## 3. GPU Timestamp Query Pass Hierarchy

Instrument every render frame with disjoint-checked GPU timestamp queries capturing **`p50`**, **`p95`**, and **`p99`** across at least 300 warmed-up frames (discard cold shader-compile frames; measure shader warmup separately):

1. `tlas_blas_refit` - Bottom-level dynamic mesh refit (hair/cloth/hosiery skins, card animations) and top-level instance rebuild.
2. `gbuffer_hair_hosiery_visibility` - Primary visibility, analytical fishnet coverage, tangent/anisotropy buffers, and clean motion vectors.
3. `restir_di` - Direct-lighting reservoir sampling and temporal/spatial reuse.
4. `restir_gi_pt` - Indirect/path-traced bounce sampling and NRC cache lookup.
5. `nrc_train` - Online Neural Radiance Cache training pass (bounded tile budget).
6. `upscaler_denoise` - Active `UpscalerBackend` pass (DLSS SR/RR, FSR 3/4, XeSS 2, or SVGF/NRD fallback) + optional Frame Gen.
7. `vfx_ui_compose` - Holographic summons, Bezier arcs, stack rail, captions, HDR tonemap, and present.

### Frame-Time Percentile Budgets

| Target Profile | `p50` Frame Time | `p95` Frame Time | `p99` Frame Time | Note |
| --- | ---: | ---: | ---: | --- |
| Desktop 120 FPS (RT + Frame Gen / perf) | `<= 6.9 ms` | `<= 7.9 ms` | `<= 8.3 ms` | Keep headroom for OS compositor spikes |
| Desktop 60 FPS (RT native / quality) | `<= 13.5 ms` | `<= 15.8 ms` | `<= 16.6 ms` | Zero sustained drops into reprojection |
| Mobile SoC 60 FPS (sustained thermal) | `<= 14.0 ms` | `<= 16.0 ms` | `<= 16.6 ms` | Measure after thermal soak, not peak burst |
| Browser WebGPU (30–60 FPS) | `<= 15.0 ms` (60) / `<= 28.0 ms` (30) | `<= 16.6 ms` / `<= 32.0 ms` | `<= 33.3 ms` | Track WASM heap + shader compile time separately |

---

## 4. Zero-Allocation Per-Frame Hot-Loop Rule

Steady-state gameplay, physics, networking, and rendering ticks must perform **zero heap allocations per frame**:

- **Pre-allocate all scratch arenas at mode entry or resource init** (`Vec::with_capacity`, fixed ring buffers, slab pools).
- **Reuse buffers via `clear()`**, never drop-and-reallocate inside `Update`, `FixedUpdate`, or render extraction.
- **No `format!`, transient `String`, or dynamic `HashMap` growth** in per-card, per-strand, per-particle, or per-pixel-tile loops.
- **Verify zero-alloc paths in tests:** Wrap representative ticks with a counting global allocator in unit/bench harnesses and assert `alloc_count == 0` after warmup.
- **Separate cold paths explicitly:** Asset loading, deck import, shader compilation, and snapshot export allocate outside the hot loop and emit explicit timing spans.

---

## 5. Explicit VRAM & RAM Arena Budgets

Every engine subsystem owns a declared hard budget cap. Crossing a cap fails fast with a typed error (or gracefully steps down LOD where explicitly allowed) -- never silently thrashing system RAM/VRAM.

| Arena / Pool | Bound Scope | Enforcement Mechanism |
| --- | --- | --- |
| **BLAS / TLAS & Scratch Arena** | Acceleration structures for arena cards, characters, hair strands, and cloth | Fixed ring/slab pool with high-water-mark telemetry; Verus conservation invariant |
| **ReSTIR Reservoir Ring Buffers** | Temporal (previous frame) + spatial + output reservoirs sized to internal render resolution | Exact byte formula `width * height * sizeof(Reservoir) * ring_slots` checked at resize |
| **Texture & Neural Texture Pool** | Card art, PBR maps, hosiery masks, NTC compressed blocks, mip residency cache | LRU eviction bounded by target VRAM tier; zero unbounded cache growth |
| **Audio Stem & Voice Ring Buffers** | Lock-free decoded PCM rings for HOYO-MiX stems, SFX, and active voice cues | Fixed power-of-two ring capacity verified with Loom |
| **XPBD Hair / Cloth / Contact Pools** | Fixed 120 Hz guide strands, Cosserat frames, cloth panel vertices, spatial-hash cells, contact pairs | `SimulationArenaBudget` cap checked at rig spawn; overflow rejected before stepping |
| **Network Snapshot & Delta Buffers** | Per-seat redacted snapshots, command rings, and replication scratch | Bounded per-client queue depth to stop slow-client memory amplification |

Track both **live bytes** and **peak high-water mark** per arena; report fragmentation ratio if slab/freelist allocation is used.

---

## 6. Fail-Closed JSON Differential Ratchet

Store accepted baselines per hardware label in a versioned JSON schema (`perf-baseline.json`) and compare every candidate run differentially:

```json
{
  "schema_version": "1.0",
  "hardware_class": "desktop-rt-gpu",
  "device": "<gpu-model-and-driver>",
  "api": "vulkan",
  "resolution": "1920x1080",
  "upscaler": "dlss-rr-balanced",
  "metrics": {
    "frame_p50_ms": 6.4,
    "frame_p95_ms": 7.4,
    "frame_p99_ms": 8.0,
    "peak_vram_mb": 3180,
    "hot_loop_allocs": 0
  },
  "max_regression_pct": {
    "frame_p50_ms": 5.0,
    "frame_p95_ms": 7.0,
    "frame_p99_ms": 8.0,
    "peak_vram_mb": 3.0
  }
}
```

Ratchet rules:

1. **Fail closed on missing keys, mismatched `hardware_class`, or malformed JSON** -- never treat a skipped benchmark as passing.
2. **Fail on any metric regression exceeding `max_regression_pct`** or any `hot_loop_allocs > 0`.
3. **Ratchet downward only after sustained wins:** Update baselines solely when a genuine architectural improvement passes multiple consecutive runs; never raise caps casually to silence a regression.
4. **CI time budgets:** Keep automated checks within `docs/ci/budgets.json` (enforced by `scripts/ci_timings.py --check-budgets`).
5. **Distinguish cause before optimizing:** Attribute every delta to a specific named timestamp pass or arena before changing code; prefer algorithmic/data-layout fixes over micro-tweaks.
