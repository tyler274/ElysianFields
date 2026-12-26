# Elysian Fields Virtual Geometry & GPU-Driven Asset Streaming Architecture (December 2026)

Authoritative architecture specification and December 2026 state-of-the-art comparison covering hierarchical meshlet virtualized geometry (`ef-virtual-geometry`), sparse virtual texturing with cross-platform async page streaming (`ef-asset-streaming`), portable GPU occlusion culling (`meshlet_cull_hiz.wgsl`), and formal concurrency/memory safety across Desktop, Mobile, and browser WebGPU (`wgpu 30.0.2` / `naga 30.0.2`).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md) · [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md).

---

## 1. December 2026 State-of-the-Art Comparison Matrix

The matrix below contrasts production virtual-geometry, lighting, and disk-to-VRAM streaming capabilities across **Bevy `0.20.1`**, **Unreal Engine `5.6`–`5.8`**, **Unity `6`/`6000.x`**, and the **Elysian Fields G31 target** running on portable `wgpu 30.0.2` / `naga 30.0.2`.

| Capability Axis | Bevy `0.20.1` | Unreal Engine `5.6`–`5.8` | Unity `6` / `6000.x` | Elysian Fields Target (G31) |
| --- | --- | --- | --- | --- |
| **Virtualized Geometry / Meshlets** | Experimental `bevy::pbr::experimental::meshlet`: METIS-partitioned DAG, visibility buffer, two-pass Hi-Z occlusion culling; **static opaque meshes only** | Mature **Nanite**: Nanite Foliage, Assemblies, Voxels, and Nanite Skinning / Skeletal Trees | **No built-in Nanite equivalent yet**; relies on GPU Resident Drawer (`BatchRendererGroup`) + traditional mesh LODs | `ef-virtual-geometry`: deterministic `64`–`128` tri/cluster DAG, bounding spheres, normal cones, monotonic error (`parent.error >= child.error`), `<= 1.0 px` SSE cut selection, **skinned meshlet assemblies** with bone palettes & conservative envelope expansion |
| **Occlusion & Cluster Culling** | Two-pass Hi-Z compute culling inside experimental meshlet pipeline (opaque static only) | Software + hardware rasterizer hybrid with persistent hierarchical cluster culling & instance culling | **GPU Occlusion Culling** paired with GPU Resident Drawer (`BatchRendererGroup`) | Portable WGSL compute shader `meshlet_cull_hiz.wgsl` (`cs_meshlet_cull_hiz`, `@workgroup_size(64, 1, 1)`, `Capabilities::empty()`, zero hardware-only `enable` extensions): frustum + normal cone + two-pass Hi-Z occlusion → indirect draw/cluster list |
| **Far-Field & Lighting Synergy** | `bevy_solari` maturing across Vulkan, DX12, and Metal (ReSTIR / path-traced GI integration ongoing) | **MegaLights** (stochastic many-light importance sampling) + Virtual Shadow Maps (VSMs) + HWRT | Forward+ / deferred GI with APV / probes; no unified MegaLights equivalent | Far-field voxel proxy + `TTB-DVSM` `O(1)` fast-weight MLP bridge (`ef-neural-render-frontier`, `kv_cache_bytes == 0`), pairing with `ef-bevy-renderer` unified 64 B ReSTIR DI+GI+PT and `ef-shader-lab` portable kernels |
| **Disk-to-VRAM Asset & Page Streaming** | `bevy_asset` v2: **whole-asset async loading**; no built-in virtual texturing, LRU VRAM eviction, or DirectStorage / `io_uring` | **World Partition** + Virtual Texturing + `.utoc`/`.ucas` Zen / IoStore with **DirectStorage** GPU decompression | **Addressables** + Async Upload Pipeline + optional DirectStorage integration (asset/slice level, not sparse VT page streaming) | `ef-asset-streaming`: sparse Virtual Texturing `(texture_id, mip, tile_x, tile_y) -> Option<PhysicalSlot>`, mip residency bitmasks, `border_px >= 4` aniso guard, feedback-driven priority queue, and **5 cross-platform `AsyncPageIoBackend` targets** (`NvmeIoUring`, `DirectStorageGpuDecomp`, `MetalFastResourceLoad`, `WebFetchRangeOpfs`, `OfflinePackArchive`) |
| **VRAM Pool Residency & Eviction Safety** | Manual handle/asset lifecycle; no built-in fence-pinned GPU cluster/page LRU pool | Engine-managed streaming pool + Nanite root/streaming pages with internal GPU frame tracking | Configurable async upload ring buffer & texture streaming mip budget | **64 KB (`65_536 B`) demand-paged cluster pool** (`ef-virtual-geometry`) + **fence-pinned LRU eviction** (`ef-asset-streaming`, never evicts `pinned_until_fence > completed_fence`, fails closed with `PoolExhausted`), audited by `ef-gpu-arena-verifier` (7 Kani proofs) |
| **Per-Frame Upload Budgets** | Unbounded by default unless custom throttled in user systems | Engine-tunable pool & streaming bandwidth budgets | Time-sliced Async Upload Buffer (`asyncUploadBufferSize` / time slice) | Hard checked ceilings: **`<= 4 MiB/frame` Desktop** (`4_194_304 B`) and **`<= 1.5 MiB/frame` Mobile/WebGPU** (`1_572_864 B`) with deterministic priority tie-breaking |
| **Portability (`Desktop / Mobile / WebGPU`)** | Meshlet visibility buffer targets native Vulkan/DX12/Metal compute/visibility features; restricted on constrained WebGPU | Desktop/console flagship; mobile/web require stripped-down non-Nanite/legacy fallbacks | Broad cross-platform runtime, with GPU Resident Drawer focused on modern compute backends | Single `#![forbid(unsafe_code)]` pure-Rust SSOT, `wasm32`-clean, `naga 30.0.2` cross-compiled (`WGSL` / `SPIR-V 1.0` / `MSL 2.1`) under `ValidationFlags::all()` + `Capabilities::empty()` |
| **Verification & Formal Guarantees** | Visual / example integration tests | Internal QA, soak, and engine assertions | Profiler & editor test suites | Pure-Rust deterministic digests, **Kani** bounds proofs (`ef-gpu-arena-verifier`, `ef-formal-proofs`), **Loom `0.7`** async/fence state-machine readiness (`ef-loom-concurrency`), and CI `OfflinePackArchive` checksum verification |

### 1.1 How G31 Closes the Remaining Gaps

1. **Beyond Static Opaque Meshlets:** Adding per-cluster bone palettes (`MAX_BONES_PER_CLUSTER`) and conservative animation-envelope sphere expansion closes Bevy `0.20.1`'s static-meshlet limitation, tracking UE `5.6`–`5.8`'s Nanite Skinning and Assemblies without requiring vendor extensions.
2. **Beyond Whole-Asset `bevy_asset` v2 Loading:** Introducing `64 KB` demand-paged cluster pools and sparse VT tile tables (`border_px >= 4` for `8x`/`16x` anisotropic filtering) prevents VRAM spikes from whole-mesh/whole-atlas reloads during rapid tabletop camera orbits, holographic card zooms, or Boss phase biome swaps.
3. **Portable Far-Field Continuity:** When clusters recede past distance or SSE cutoffs, `far_field.rs` transitions seamlessly to voxel proxies or `TTB-DVSM` `O(1)` fast-weight neural descriptors (`kv_cache_bytes == 0`), matching UE Nanite Voxels/foliage silhouettes on constrained Mobile and WebGPU VRAM budgets.
4. **Zero-Regression Safety:** Unlike ad-hoc streaming pools that risk GPU use-after-free or silent frame-budget spikes, every slot allocation and eviction is checked against explicit `completed_fence` watermarks and bounded ring/arena invariants verified offline before live GPU wiring.

---

## 2. Offline Baking & Runtime Frame-Loop Pipelines

### 2.1 Offline Meshlet DAG & Virtual-Texture Page Packing Pipeline

All expensive mesh partitioning, simplification, error-metric bounding, bone-envelope analysis, neural distillation, and mip-tile border padding run strictly **offline** into deterministic, checksummed `OfflinePackArchive` bundles.

```mermaid
flowchart LR
    subgraph Sources["Authoring Sources (Tier 0 Offline)"]
        MESH["Static & Rigged Meshes\n(Cards, Props, VRM Avatars, Arenas)"]
        TEX["Source PBR & Relit Atlases\n(Albedo, Normal, ORM, Foil)"]
        DVI["Multi-View Captures\n(Dioramas & Distant Backdrops)"]
    end

    subgraph GeomBake["Meshlet DAG & Assembly Baker (ef-virtual-geometry)"]
        PART["Cluster Partitioning\n64-128 tris/cluster\n(MIN_CLUSTER_TRIS=64, MAX_CLUSTER_TRIS=128)"]
        HIER["Hierarchical Simplification\nMonotonic Error (parent >= child)\nvalidate_dag()"]
        BOUNDS["Cull Bounds Generation\nBounding Sphere (center, radius)\nNormal Cone (axis, cutoff)"]
        SKIN["Skinned Assembly Pass\nBone Palette (<= MAX_BONES_PER_CLUSTER)\nConservative Envelope Sphere Expansion"]
        FF["Far-Field Fallback Builder\nDistance Voxel Proxy +\nTTB-DVSM Bridge (kv_cache_bytes == 0)"]
        PG["64 KB Cluster Page Packer\nCLUSTER_PAGE_BYTES = 65_536\nChecked Arena Offsets"]
    end

    subgraph TexBake["Virtual-Texture Page Packer (ef-asset-streaming)"]
        MIP["Mip Pyramid & Tile Slicer\n(texture_id, mip, tile_x, tile_y)"]
        PAD["Aniso Border Pad Guard\nborder_px >= 4 (8x/16x Safe)"]
        COMP["Block Compression\nBC7/BC5 | ASTC 4x4 | KTX2/UASTC"]
    end

    subgraph Archive["Content-Addressed Streaming Container"]
        PACK["OfflinePackArchive\nDeterministic Checksums & Index\n(CI / Air-Gapped / Range-Fetch Source)"]
    end

    MESH --> PART --> HIER --> BOUNDS --> PG
    MESH --> SKIN --> BOUNDS
    DVI --> FF --> PG
    HIER --> FF

    TEX --> MIP --> PAD --> COMP --> PACK
    PG --> PACK
```

**Offline Invariants:**
- Every internal DAG cluster holds `64`–`128` triangles (`MIN_CLUSTER_TRIS = 64`, `MAX_CLUSTER_TRIS = 128`); optional tail clusters are explicitly flagged on leaf `LOD 0` only.
- Monotonic parent error (`parent.error >= child.error`) guarantees gap-free, mutually exclusive cuts under `select_lod_cut(dag, camera, max_sse_px)` at target `<= 1.0 px` screen-space error.
- Skinned clusters expand bounding spheres to cover their worst-case bone palette deformation envelope so frustum and normal-cone culling never pop live geometry.
- Virtual-texture tiles carry at least `border_px >= 4` duplicated texels around each tile interior to prevent seam bleeding under `8x`/`16x` anisotropic filtering across adjacent physical slots.
- `OfflinePackArchive` records deterministic checksums per page so CI, air-gapped development, and HTTP range-fetch mirrors verify byte integrity before GPU upload.

---

### 2.2 Runtime Frame Loop: Occlusion Cull, Demand Paging & Fence-Pinned Eviction

At runtime, culling executes on-GPU via portable WGSL compute (`meshlet_cull_hiz.wgsl`), while missing geometry pages and virtual-texture tiles flow back through a bounded feedback buffer into a budgeted priority queue and cross-platform async I/O backend.

```mermaid
flowchart TB
    CAM["Camera & Prior-Frame Hi-Z Pyramid\n(SSE Cutoff <= 1.0 px)"]

    subgraph GpuCull["GPU-Driven Cluster Culling (ef-shader-lab)"]
        CUT["Pass 1: Frustum & Normal-Cone Cull\nmeshlet_cull_hiz.wgsl (cs_meshlet_cull_hiz)\nworkgroup_size(64, 1, 1) | Capabilities::empty()"]
        HIZ["Pass 2: Two-Pass Hi-Z Occlusion Cull\nHidden-Candidate Test & Indirect Dispatch"]
        FB["Feedback Buffer Emit\nMissing Cluster Pages & VT Tile Coords\n(texture_id, mip, tile_x, tile_y)"]
    end

    subgraph Pools["Residency & Virtual Memory Pools"]
        CPOOL["64 KB Cluster Residency Pool\n(ef-virtual-geometry::pool)\nChecked Page Offsets & Bitmaps"]
        VTT["Sparse VT Page Table\n(ef-asset-streaming::virtual_texture)\nMip Residency Bitmasks"]
    end

    subgraph Stream["Budgeted Async Streaming Pipeline (ef-asset-streaming)"]
        PQ["Deterministic Priority Queue\nScreen Coverage / Mip Urgency / Age Tie-Break\nBudget: <= 4 MiB/frame (Desktop)\nBudget: <= 1.5 MiB/frame (Mobile/WebGPU)"]
        IO["AsyncPageIoBackend Dispatch\nNvmeIoUring | DirectStorageGpuDecomp |\nMetalFastResourceLoad | WebFetchRangeOpfs |\nOfflinePackArchive"]
        STAGE["256 B-Aligned Staging Upload\n(ef-gpu-arena-verifier StagingUploadRing)\nChecksum Verify -> Copy to Slot"]
    end

    subgraph Evict["Fence-Pinned LRU Reclaim"]
        FENCE["GPU Completed Fence Watermark\n(completed_fence)"]
        LRU["Fence-Pinned LRU Eviction\nState: Requested -> InFlight -> Resident\n-> Pinned(fence) -> Evictable -> Free\nFail-Closed PoolExhausted if All Pinned"]
    end

    DRAW["Visible Cluster Indirect Buffer &\nFar-Field Voxel / TTB-DVSM Fallback"]

    CAM --> CUT --> HIZ --> DRAW
    HIZ --> FB
    CPOOL -.-> CUT
    VTT -.-> DRAW

    FB --> PQ
    PQ --> IO --> STAGE
    STAGE --> CPOOL
    STAGE --> VTT

    FENCE --> LRU
    LRU -->|"Reclaim Evictable Slots"| CPOOL
    LRU -->|"Reclaim Evictable Slots"| VTT
    LRU -.->|"pinned_until_fence > completed_fence:\nNever Evicted"| STAGE
```

**Runtime Safety Contracts:**
- **Two-Pass Hi-Z Discipline:** Pass 1 culls against the prior-frame Hi-Z pyramid and builds the current-frame depth buffer; Pass 2 re-tests newly disoccluded clusters against the refreshed Hi-Z pyramid to eliminate pop-in while preserving zero false-culls on dynamic cameras and skinned assemblies.
- **Strict Frame Upload Budgets:** `DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME = 4 * 1024 * 1024` (`4 MiB/frame`) and `MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME = 1536 * 1024` (`1.5 MiB/frame`). Checked arithmetic prevents overflow on burst requests (such as sudden combat camera snaps).
- **Cross-Platform `AsyncPageIoBackend` Parity:**
  - `NvmeIoUring` — Linux NVMe queue-depth async reads.
  - `DirectStorageGpuDecomp` — Windows DirectStorage with GPU decompression queue model.
  - `MetalFastResourceLoad` — Apple Metal fast resource loading queues.
  - `WebFetchRangeOpfs` — Browser HTTP `Range` fetch backed by Origin Private File System (OPFS) cache under `wasm32`.
  - `OfflinePackArchive` — Full deterministic in-memory simulation with checksum validation for headless CI and air-gapped verification.
- **Zero GPU Use-After-Free:** Every resident slot carries `pinned_until_fence: u64`. `evict_lru(completed_fence, needed_slots)` refuses to reclaim any slot with `pinned_until_fence > completed_fence`, returning `PoolExhausted` rather than corrupting an in-flight draw or copy. State transitions follow `Requested -> InFlight -> Resident -> Pinned(fence) -> Evictable -> Free`.

---

## 3. Crate & Verification Mapping Table

All pure-Rust G31 foundations preserve `#![forbid(unsafe_code)]`, deterministic `serde` serialization, `wasm32-unknown-unknown` compilation cleanliness, and zero `bevy_render`/`wgpu` coupling in Tier 0 crates.

| Crate | Layer / Isolation | Key Responsibilities in G31 | Verification & Formal Hooks |
| --- | --- | --- | --- |
| [`ef-virtual-geometry`](../../crates/ef-virtual-geometry) | Tier 0, `#![forbid(unsafe_code)]`, zero `bevy_render`/`wgpu`, `wasm32`-clean | Hierarchical meshlet DAG (`dag.rs`: `64`–`128` tris/cluster, bounding spheres, normal cones, monotonic error), `<= 1.0 px` SSE cut selector (`cut.rs`), skinned meshlet assemblies with bone palettes & envelope expansion (`skinned.rs`), far-field voxel & `TTB-DVSM` bridge (`far_field.rs`), `64 KB` demand-paged GPU cluster pool (`pool.rs`), showcase report (`run_virtual_geometry_showcase`) | Deterministic unit tests (16+ tests), `validate_dag()` invariants, checked page bounds via `ef-gpu-arena-verifier`, deterministic showcase digest |
| [`ef-asset-streaming`](../../crates/ef-asset-streaming) | Tier 0, `#![forbid(unsafe_code)]`, zero `bevy_render`/`wgpu`, `wasm32`-clean | Sparse Virtual Texturing page table & feedback decoder with `border_px >= 4` aniso guard (`virtual_texture.rs`), `AsyncPageIoBackend` trait + 5 targets (`io_backends.rs`), strict `4 MiB`/`1.5 MiB` frame upload budgets & priority queue (`budget.rs`), fence-pinned LRU eviction (`eviction.rs`), FV state-machine hooks (`fv_hooks.rs`), showcase report (`run_asset_streaming_showcase`) | Deterministic unit tests (16+ tests), `verify_no_use_after_free()`, `OfflinePackArchive` checksum simulation, Kani/Loom model-transition hooks |
| [`ef-shader-lab`](../../crates/ef-shader-lab) | `#![forbid(unsafe_code)]`, `naga 30.0.2` (`ValidationFlags::all()`, `Capabilities::empty()`) | Portable WGSL validation, ABI/binding reflection, and `WGSL` / `SPIR-V 1.0` / `MSL 2.1` cross-compilation including `meshlet_cull_hiz.wgsl` (`cs_meshlet_cull_hiz`, `@workgroup_size(64, 1, 1)`) | `g31_meshlet_cull.rs` integration test validating `Capabilities::empty()`, zero hardware-only `enable` pragmas, round-trip WGSL/SPIR-V/MSL emission, and deterministic digest |
| [`ef-bevy-renderer`](../../crates/ef-bevy-renderer) | Presentation layer, `#![forbid(unsafe_code)]`, Bevy `0.20.1` | Schedule-based 6-node `EfRenderGraph` (`EfBvhRefitNode` → `EfGbufferHosieryNode` → `EfRestirDiGiNode` → `EfNrcCacheNode` → `EfUpscalerCompositeNode` → `EfVfxTabletopNode`), zero-growth `DoubleBufferedExtractor`, `GpuTimestampProfiler` | Target integration host for future meshlet Hi-Z cull pass, VT feedback readback, and per-node GPU timestamp budgets across Desktop/Mobile/WebGPU |
| [`ef-gpu-arena-verifier`](../../crates/ef-gpu-arena-verifier) | `#![forbid(unsafe_code)]`, **7 Kani proofs** (`0` escapes) | Fixed-budget slab/ring arena lifetime conservation (`live + free == capacity`), generation-tagged handles, 256 B staging alignment, overflow-free `align_up_checked`, multi-platform VRAM tier caps | Bounds & conservation foundation backing `64 KB` cluster pages, `StagingUploadRing`, and `TextureLruPool`; zero-leak 300-frame soak audit |
| [`ef-neural-render-frontier`](../../crates/ef-neural-render-frontier) | Tier 0, `#![forbid(unsafe_code)]`, zero `bevy_render`/`wgpu`, `wasm32`-clean | `TTB-DVSM` `O(1)` fast-weight MLP novel-view evaluation (`kv_cache_bytes == 0`), *DiffusionRenderer* relit PBR manifests, LSS hair/cord primitives, `coop-vec` neural BRDF MLP | Supplies far-field `TTB-DVSM` descriptors consumed by `ef-virtual-geometry::far_field` for distant dioramas, arenas, and horizon backdrops |
| [`ef-loom-concurrency`](../../crates/ef-loom-concurrency) | `#![forbid(unsafe_code)]`, `loom 0.7` (`futures`) + Miri | Exhaustive interleaving checks for `GpuFrameRing`, `SeatCommandQueue`, `AssetResidencySlot` (generation-tagged `begin_load`/`publish`/`try_read`/`recycle`), and `UiModeArbiter` | Models the exact async residency and cancel-safe staging permit discipline mirrored by `ef-asset-streaming::fv_hooks` (`Requested -> InFlight -> Resident -> Pinned -> Evictable -> Free`) |
| [`ef-formal-proofs`](../../crates/ef-formal-proofs) | `#![forbid(unsafe_code)]`, Kani / Verus / Lean 4 ratchet | Cross-layer bounded proofs and monotonic proof/TCB ratchet (`formal/proof-ratchet.json`, `formal/tcb-ratchet.json`) enforced in CI | Future home/CI anchor for promoting `ef-asset-streaming::fv_hooks` bounds and upload-budget conservation checks into full `#[kani::proof]` harnesses under zero-escape rules |

---

## 4. Phased Migration Roadmap (G31 → Live Bevy `0.20.1` & Hardware Streaming)

| Phase | Scope | Exit Gate & Measurable Criteria |
| --- | --- | --- |
| **Phase 1 — G31 Pure-Rust Foundations *(Current)*** | Land `ef-virtual-geometry` (DAG, SSE cut, skinned assemblies, far-field `TTB-DVSM`, `64 KB` pool), `ef-asset-streaming` (sparse VT, 5 backend traits/models, `4 MiB`/`1.5 MiB` budgets, fence-pinned LRU, `fv_hooks`), `meshlet_cull_hiz.wgsl` (`naga 30.0.2`), and companion MCP/CI/vertical-slice wiring | All unit tests green offline, `wasm32` clippy clean, `meshlet_cull_hiz.wgsl` validated with `Capabilities::empty()` across WGSL/SPIR-V/MSL, `#![forbid(unsafe_code)]` retained, zero-escape clean-room checks green |
| **Phase 2 — Formal Proof & Loom Promotion** | Promote `ef-asset-streaming::fv_hooks` invariants into `#[kani::proof]` harnesses (slot-index bounds, budget conservation, fence-pinned non-eviction) and mirror async `InFlight -> Resident -> Pinned` transitions in `ef-loom-concurrency` (`loom 0.7` + nightly Miri) | Monotonic upward ratchet of `formal/proof-ratchet.json` and `formal/tcb-ratchet.json`; `0` escapes, `0` leaks under Miri Tree Borrows & Strict Provenance |
| **Phase 3 — Offline Content Packer Integration** | Wire `ef-asset-baker` and `ef-asset-pipeline` to emit real `OfflinePackArchive` bundles containing partitioned `64`–`128` tri meshlet pages (`64 KB` aligned), skinned envelope spheres, `TTB-DVSM` far-field weights, and `border_px >= 4` BC7/ASTC/KTX2 virtual-texture tiles | Reproducible build checksums matching CI manifests; zero missing tiles under automated camera-orbit sweep; `<= 192 MB` native / `<= 64 MB` `wasm32` active-duel VRAM ceilings preserved |
| **Phase 4 — Live Bevy `0.20.1` RenderGraph & `wgpu` Execution** | Integrate `meshlet_cull_hiz.wgsl` into `ef-bevy-renderer` (`EfBvhRefitNode` / visibility prepass) and validate `512×512` offscreen two-pass Hi-Z parity via `ef-gpu-offscreen` (`wgpu 30.0.2`) and `ef-diff-render` against reference renders; optionally evaluate interop/parity with `bevy::pbr::experimental::meshlet` and `bevy_solari` as upstream matures | Zero pop-in / zero holes on moving & skinned hero assemblies; PSNR/SSIM/OKLab+Sobel gates pass; `GpuTimestampProfiler` p95/p99 stays inside per-node Desktop/Mobile/WebGPU budgets; `0` leaked staging bytes |
| **Phase 5 — Hardware Async I/O Backends** | Replace model implementations behind `AsyncPageIoBackend` with opt-in native feature-gated adapters: Linux `io_uring` (`NvmeIoUring`), Windows DirectStorage GPU decompression (`DirectStorageGpuDecomp`), Apple Metal Fast Resource Loading (`MetalFastResourceLoad`), and browser HTTP `Range` + OPFS (`WebFetchRangeOpfs`), keeping `OfflinePackArchive` as CI fallback | Zero frame-time stalls above `4 MiB/frame` (Desktop) or `1.5 MiB/frame` (Mobile/WebGPU) during rapid scene swaps; deterministic `PoolExhausted` backpressure under synthetic VRAM saturation; `0` GPU use-after-free faults under 300-frame+ soak tests |
