# Elysian Fields Neural Rendering Frontier Specification (2026)

Authoritative architecture and primary-literature citation specification integrating the 2026 real-time neural rendering frontier into Elysian Fields' **4-tier rendering stack** (with Tier 0 headless simulation kept strictly GPU-free).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md).

---

## 1. End-to-End Architecture: Offline Baking → Runtime Rendering → Verification

The frontier stack preserves a strict boundary between **offline neural/geometric baking** (zero runtime training surprises), **deterministic `#![forbid(unsafe_code)]` runtime rendering** across Tiers 1–4, and **formal + differential optical verification**.

```mermaid
flowchart LR
    subgraph Bake["Offline Baking (Tier 0 / Asset Pipeline)"]
        DR["DiffusionRenderer\n(ef-asset-baker + ef-neural-render-frontier)\nInverse G-Buffer De-Lighting & Relight Manifest"]
        DVSM_B["TTB-DVSM Fast-Weight Baker\nBakedFastWeightMlp (kv_cache_bytes == 0)"]
        CV_B["coop-vec / 8DNA BRDF Baker\nCompact Fiber / Nylon / Foil Weights"]
        LSS_B["LSS Strand Builder\nef-cloth-hair-sim -> LssSegment[]"]
    end

    subgraph Runtime["4-Tier Runtime Rendering (ef-bevy-renderer + ef-shader-lab)"]
        T1["Tier 1: Hardware Path Tracing\nUnified 64 B ReSTIR DI+GI+PT\nFootprint Reconnection + Reciprocal Pairing\nLSS Hair / Hosiery-Cord Intersect"]
        T3["Tier 3: Neural Rendering Layer\nTTB-DVSM O(1) Dioramas & Backdrops\ncoop-vec Hosiery/Foil BRDF + Online NRC\nMulti-Layer Reservoir Splatting"]
        T2["Tier 2: Pluggable UpscalerBackend\nDLSS SR+RR+FG (Auto-Decorrelation)\nFSR 3/4 | XeSS 2 | Open SVGF / NRD"]
        T4["Tier 4: Mobile & WebGPU\nPortable WGSL (Capabilities::empty)\nHalf-Res GI / Analytic LSS + fwidth SDF"]
    end

    subgraph Verify["Formal & Differential Verification"]
        ARENA["ef-gpu-arena-verifier\n7 Kani Proofs + Byte Conservation\nZero-Leak StagingUploadRing"]
        SHAD["ef-shader-lab (naga 30.0.2)\nWGSL / SPIR-V 1.0 / MSL 2.1\nABI & Binding Reflection"]
        OFF["ef-gpu-offscreen (wgpu 30.0.2)\n512x512 Live GPU / CPU Fallback"]
        DIFF["ef-diff-render & ef-gpu-golden\nPSNR / SSIM / OKLab+Sobel Gates"]
    end

    DR --> T1
    DR --> T4
    DVSM_B --> T3
    CV_B --> T3
    LSS_B --> T1
    LSS_B --> T4

    T1 <--> T3
    T1 --> T2
    T3 --> T2
    T2 --> OFF
    T4 --> OFF

    SHAD --> T1
    SHAD --> T3
    SHAD --> T4
    ARENA --> OFF
    OFF --> DIFF
```

### 1.1 Alignment with the 4-Tier Rendering Stack

| Tier | Runtime Role | Frontier Capabilities Active | Fallback / Degradation Rule |
| --- | --- | --- | --- |
| **Tier 1 — Desktop Hardware Path Tracing** | Primary ray-traced tabletop, cards, VRM attire, and Boss arenas (`bevy_solari 0.20.1`, `VK_KHR_ray_query`, DXR 1.2, Metal 3/4 RT) | Unified 64 B DI+GI+PT reservoir, `Footprint` hybrid reconnection, reciprocal neighbor pairing, duplication maps, analytic **LSS** strand/cord intersection, *DiffusionRenderer* relit PBR maps | Falls back to `FixedThreshold` mode only for controlled A/B parity baselines |
| **Tier 2 — Pluggable `UpscalerBackend`** | Neural reconstruction, super resolution, and frame generation behind a vendor-neutral trait | Auto-enabled stochastic decorrelation (`decorrelation_factor = 0.35`) and duplication-map tracking on **DLSS SR+RR** (`ActiveUpscalerKind::DlssSrRr`) to eliminate temporal correlation ghosting | `FSR 3/4`, `XeSS 2`, and open `SVGF/NRD` disable stochastic decorrelation by default to retain raw reuse efficiency |
| **Tier 3 — Neural Rendering Layer** | Compact fused neural evaluation augmenting Tier 1 without unbounded VRAM growth | **TTB-DVSM** `O(1)` fast-weight MLP holographic card dioramas & backdrops (`kv_cache_bytes == 0`), **coop-vec / `8DNA`** micro-fiber hosiery/foil BRDF MLP, **Multi-Layer Reservoir Splatting** for disoccluded hair/lace/hologram layers, online NRC | Falls back cleanly to portable FP32 WGSL mat-vec execution or Tier 1 analytical lobes + direct PBR |
| **Tier 4 — Mobile & Browser WebGPU** | Thermal-governed mobile Vulkan/Metal inline RT and `wasm32` WebGPU compute-BVH hybrid | Strict `Capabilities::empty()` WGSL shaders (zero vendor `enable` pragmas), *DiffusionRenderer* baked relit atlases (KTX2/ASTC/BC7), analytical LSS/card-hair LOD, band-limited `fwidth` fishnet SDF | Zero online NRC training; zero blocking readback under `wasm32` (`WasmWebGpuContract`) |

*(Tier 0 — headless rules, `120 Hz` XPBD simulation, and `ef-neural-render-frontier` pure-Rust contracts — compiles without `bevy_render` or `wgpu` and runs on standard CI CPUs.)*

---

## 2. Five Primary Frontier Pillars & Literature Citations

### 2.1 NVIDIA RTXDI 3.0 — Unified ReSTIR PT (`Doc/RestirPT.md`)

- **Reference:** NVIDIA RTXDI 3.0 Technical Documentation — [`https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md`](https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md).
- **Unified DI + GI + PT Reservoir:** Replaces split per-domain buffers with a single 64-byte scalar-packed `UnifiedPathReservoir` (`16 × 4 B` fields, 16-byte aligned) holding radiance, target PDF $\hat{p}$, weight sum $w_{\text{sum}}$, unbiased contribution weight $W$, clamped history $M$, packed `path_flags`, reconnection vertex `(rc_pos, rc_roughness)`, lobe-indexed `pss_seed`, clamped Jacobian $|J|$, `reciprocal_idx`, and `sample_id`.
- **`FixedThreshold` vs `Footprint` Reconnection:** `ReconnectionMode` supports both legacy `FixedThreshold` (static distance/roughness cutoffs) and default `Footprint` (projected path footprint `camera_distance * roughness`). On glossy holographic card foil and anisotropic hosiery micro-sheen lobes, `Footprint` selects **random replay**; on rough matte felt and diffuse surfaces, it selects **vertex reconnection**.
- **Stochastic Decorrelation for DLSS-RR / NRD:** Spatial/temporal reuse can correlate residual error across neighboring pixels, degrading learned ray reconstruction filters (DLSS-RR) and spatiotemporal denoisers (NRD). `DecorrelationConfig::for_upscaler(ActiveUpscalerKind::DlssSrRr)` auto-enables a 1-sample MIS Bernoulli blend against the preserved independent initial reservoir (`enabled = true`, `decorrelation_factor = 0.35`, `duplication_map_enabled = true`) and tags `PATH_FLAG_DECORRELATED` (bit `25`). Non-RR backends (`Fsr4`, `Xess2`, `SvgfTaaFallback`) leave decorrelation off by default.

### 2.2 Lin, Kettunen & Wyman (I3D 2026) — *ReSTIR PT Enhanced*

- **Reference:** Daqi Lin, Markus Kettunen, and Chris Wyman, *"ReSTIR PT Enhanced: Algorithmic Advances for Faster and More Robust ReSTIR Path Tracing"*, ACM SIGGRAPH Symposium on Interactive 3D Graphics and Games (I3D) 2026 — [`https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/`](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/).
- **Footprint-Based Reconnection + Stochastic Sigmas:** Both host `RestirPtEnhancedConfig` and `restir_di_gi.wgsl` apply stochastically jittered reconnection thresholds to eliminate hard spatial seam transitions between random-replay and reconnected regions:
  - `min_connection_footprint = 0.05` (`min_connection_footprint_sigma = 0.015`)
  - `min_pdf_roughness = 0.22` (`min_pdf_roughness_sigma = 0.08`)
  - Checked finite Jacobian clamping (`max_jacobian_clamp = 10.0`; WGSL `checked_jacobian()` and host `clamp_jacobian()` fail closed to `0.0` on non-positive, zero-denominator, `NaN`, or `±inf` values).
- **Lobe-Indexed Primary Sample Space (PSS):** `path_flags` packs `path_kind` (bits `0..4`), `lobe_index` (bits `4..8`), `age_frames` (bits `12..16`), `dup_count` (bits `16..24`), `PATH_FLAG_RECONNECTED` (bit `24`), and `PATH_FLAG_DECORRELATED` (bit `25`). Pairing `lobe_index` with `pss_seed` ensures random replay re-evaluates the matching BSDF lobe during shift mapping.
- **Reciprocal Neighbor Selection:** `reciprocal_neighbor_pairing = true` pairs `(gid.x, gid.y)` via an exact XOR involution parameterized by frame index and spatial radius, storing the partner index in `reciprocal_idx` (`0xFFFFFFFF` when invalid) to halve shift-mapping work relative to asymmetric one-way gathers.
- **Duplication Maps:** `@group(0) @binding(4) duplication_map: array<u32>` tracks per-pixel `sample_id` collisions across spatial reuse passes, amplifying the Bernoulli decorrelation probability wherever duplicated paths threaten to freeze temporal denoising variance.

### 2.3 NVIDIA Toronto AI — *DiffusionRenderer*

- **Reference:** NVIDIA Toronto AI — *DiffusionRenderer* — [`https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/`](https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/).
- **Inverse G-Buffer De-Lighting:** During offline asset authoring, `InverseRenderPlan` decomposes painted card illustrations and concept keyframes into explicit PBR channels enumerated by `GbufferChannelKind`: `Albedo`, `Normal`, `Roughness`, `Metallic`, and `Depth`. Stripping baked painterly illumination prevents double-lighting when cards sit under dynamic tabletop area lights, hologram bloom, or Weakness Break flashes.
- **Forward Relighting Asset-Baking Manifest:** `DiffusionRelightManifest` pairs inverse-decomposed G-buffers with canonical `ForwardRelightPreset` lighting rigs so card art and **Boss Phase lighting shifts** relight consistently offline without re-painting art per biome:
  - `BelobogTwilight` (cold twilight sky + warm amber key bounce)
  - `PenaconyNeon` (saturated magenta/cyan neon rim specular)
  - `XianzhouLantern` (warm lantern volumetric diffuse + soft jade fill)
  - `BossPhaseEnrage` (high-contrast crimson/obsidian dramatic Boss phase shift)
- **Tier Bridge:** Manifests bridge `ef-asset-baker` into standard KTX2/ASTC/BC7 mip pyramids (`ASSET_AND_AUDIO_PIPELINE.md`, `CARD_ASSET_PRODUCTION.md`), ensuring Tier 4 Mobile/WebGPU matches Tier 1 look-dev mood with zero runtime diffusion inference overhead.

### 2.4 NVlabs — *DVSM* (`TTB-DVSM`)

- **Reference:** NVlabs — *DVSM* (`TTB-DVSM`) — [`https://github.com/NVlabs/DVSM`](https://github.com/NVlabs/DVSM).
- **`O(1)` Render-Time Fast-Weight MLP Novel-View Synthesis:** `DvsmFastWeightConfig` (`hidden_dim`, `layer_count`) and `BakedFastWeightMlp` distill multi-view holographic **3D card dioramas** and distant stage **backdrops** into fixed-size fast-weight MLP parameters evaluated in strictly constant `O(1)` work per ray (`evaluate_dvsm_view(mlp, ray_origin, ray_dir) -> Result<DvsmRadianceSample, FrontierError>`).
- **Zero KV-Cache Invariant:** `kv_cache_bytes == 0` is enforced as a hard invariant. Unlike unbounded token/KV-cache or growing Gaussian-splat buffers, memory stays fixed and bounded regardless of viewing orbit length or scene duration, guaranteeing clean alignment with VRAM tier ceilings and deterministic `wasm32` execution.
- **Bounded Finite Radiance:** Output samples are validated finite and clamped before entering Tier 3 composition so grazing diorama angles never inject `NaN`/`inf` into ReSTIR reservoirs or post-upscale bloom.

### 2.5 NVIDIA Real-Time Rendering Research Portfolio

- **Reference:** NVIDIA Real-Time Rendering Research — [`https://research.nvidia.com/research-area/real-time-rendering`](https://research.nvidia.com/research-area/real-time-rendering).
- **Linear Swept Spheres (LSS) for Hair, Fur & Hosiery Cords:** `LssSegment { p0: [f32; 3], r0: f32, p1: [f32; 3], r1: f32, strand_id: u32 }` models tapered cone-sphere segments for hardware-friendly strand ray intersection, tighter AABB culling than ribbon triangle proxies, and geometric micro-cord fidelity for both hair/fur strands and hero fishnet/lace trims. `build_lss_from_cloth_hair_budget()` converts `ef-cloth-hair-sim` strand states directly into bounded LSS arrays without breaking the `120 Hz` XPBD zero-allocation budget.
- **Cooperative-Vector (`coop-vec`) Neural Shading / `8DNA`:** `CoopVecBrdfMlp` evaluates compact offline-trained multi-scattering BRDF MLPs for fiber, nylon, and holographic foil reflectance conditioned on `(wo, wi, stretch_area, denier)`, returning bounded finite linear RGB in `[0, 1]`. Portable WGSL (`coop_vec_hosiery_mlp.wgsl`) implements FP32-emulated mat-vec products under `Capabilities::empty()`, structured for future hardware `coop-vec` matrix lowering on Tier 1 adapters while keeping macro diamond/hex fishnet apertures strictly analytical (`fwidth` SDF per [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)).
- **Multi-Layer Reservoir Splatting for Disocclusions:** `MultiLayerReservoirSplatConfig` defines foreground/background disocclusion layer thresholds to pair with *ReSTIR PT Enhanced*. Separating semi-transparent foreground hair strands, lace/fishnet cords, and holographic summon overlays from occluded background skin/tabletop surfaces prevents reservoir bleed and temporal smearing across fast leg flexion and hair-over-hosiery crossings.

---

## 3. Crate-to-Capability & Verification Mapping

| Crate | Isolation / Safety Tier | Frontier Responsibilities | Key Contracts & Artifacts |
| --- | --- | --- | --- |
| **`ef-neural-render-frontier`** | `#![forbid(unsafe_code)]`, Tier 0, zero `bevy_render`/`wgpu`, `wasm32`-clean | Pure-Rust frontier data contracts, offline-baking manifests, analytic evaluators, and showcase aggregation | `DvsmFastWeightConfig` (`kv_cache_bytes == 0`), `BakedFastWeightMlp`, `evaluate_dvsm_view`, `GbufferChannelKind`, `InverseRenderPlan`, `ForwardRelightPreset`, `DiffusionRelightManifest`, `LssSegment`, `build_lss_from_cloth_hair_budget`, `CoopVecBrdfMlp`, `MultiLayerReservoirSplatConfig`, `NeuralFrontierReport`, `run_neural_frontier_showcase` |
| **`ef-shader-lab`** | `#![forbid(unsafe_code)]`, `naga 30.0.2` (`ValidationFlags::all()`, `Capabilities::empty()`) | Portable WGSL validation, ABI/binding reflection, and `WGSL` / `SPIR-V 1.0` / `MSL 2.1` cross-compilation | Existing 9-shader catalog (incl. `restir_di_gi.wgsl` 64 B `UnifiedPathReservoir`, `hosiery_fishnet_pbr.wgsl` 48 B `HosieryUniformBlock`, `nrc_online_cache.wgsl`, `bvh_pathtrace_inline.wgsl`, `card_foil_tabletop.wgsl`) **plus** frontier compute shaders: `lss_hair_intersect.wgsl` (`cs_lss_intersect`), `dvsm_fast_weight_eval.wgsl` (`cs_dvsm_eval`), `coop_vec_hosiery_mlp.wgsl` (`cs_coop_vec_hosiery`) |
| **`ef-bevy-renderer`** | `#![forbid(unsafe_code)]`, Bevy `0.20.1` schedule-based `RenderGraph` | Live 6-node render graph (`EfBvhRefitNode` → `EfGbufferHosieryNode` → `EfRestirDiGiNode` → `EfNrcCacheNode` → `EfUpscalerCompositeNode` → `EfVfxTabletopNode`), zero-growth `DoubleBufferedExtractor`, explicit `GpuTimestampProfiler` | `RestirPtEnhancedConfig`, `ReconnectionMode` (`FixedThreshold`, `Footprint`), `DecorrelationConfig::for_upscaler`, `ActiveUpscalerKind`, `UpscalerBridgeConfig` |
| **`ef-gpu-offscreen`** | `#![forbid(unsafe_code)]`, `wgpu 30.0.2`, zero coupling to `ef-shader-lab` | Live hardware/software compute capture (`512×512`) with deterministic CPU fallback and `wasm32` declarative WebGPU contract | `ExecutionBackendKind` (`LiveHardwareGpu`, `LiveSoftwareGpu`, `HeadlessCiFallback`, `WasmWebGpuContract`), 256 B-aligned `StagingUploadRing` enforcing `0` leaked bytes post-capture |
| **`ef-gpu-arena-verifier`** | `#![forbid(unsafe_code)]`, **7 Kani proofs** (zero `kani::assume`) | Fixed-budget slab/ring arena lifetime conservation, generation-tagged handle soundness, uniform alignment audits, and 300-frame zero-leak soak verification | See Section 3.1 for all 7 Kani harnesses protecting `BlasScratch`, `TlasInstances`, `RestirReservoirRing`, `TextureLruPool`, `StagingUploadRing`, and `HosieryUniformBuffer` |
| **`ef-diff-render`** | `#![forbid(unsafe_code)]`, Tier 0 pure-Rust reference | Optical differential scoring (PSNR, SSIM, OKLab + Sobel perceptual edge error, HDR non-finite detection, diff heatmaps) comparing live GPU/neural candidates against reference renders | `CanonicalDiffScene` (`CardFoilTabletop`, `HosierySheerGradient`, `FishnetMoireStress`, `BossSummonVfxBloom`), `RenderDiffMetrics`, `compare_frames`, `run_render_diff_suite` |

### 3.1 Seven Kani Bounded Verification Proofs (`ef-gpu-arena-verifier`)

All seven `#[kani::proof]` harnesses execute under the zero-escape ratchet documented in [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) (`0` `kani::assume`, `0` `kani::stub`, `0` unapproved escapes):

1. `prove_align_up_checked_sound_and_overflow_free` — exact, monotonic, overflow-free power-of-two alignment rounding across all `u64` inputs (including 16 B uniform and 256 B staging alignment).
2. `prove_checked_reservoir_ring_bytes_overflow_free` — `width × height × entry_bytes × slots` matches exact `u128` arithmetic and rejects `u32`/`u64` overflow when sizing 64 B `UnifiedPathReservoir` ping-pong rings.
3. `prove_bounded_arena_byte_conservation_arbitrary_ops` — maintains `live_bytes + free_bytes == capacity_bytes` and disjoint intervals across arbitrary alloc/free sequences.
4. `prove_generation_handle_rejects_double_free_and_uaf` — rejects double-free, stale-generation use-after-free, and forged handles without mutating arena accounting.
5. `prove_transient_leak_fails_closed` — `end_frame()` returns `ArenaError::TransientLeakDetected` whenever any transient staging/frame allocation remains live.
6. `prove_fixed_capacity_upper_bound_never_exceeded` — guarantees `live_bytes <= capacity`, `peak_live_bytes <= capacity`, bounded slot count, and `high_water_ratio_bps <= 10_000`.
7. `prove_wrong_arena_handle_rejected` — rejects cross-arena handles (`ArenaError::WrongArena`) across all six `GpuArenaKind` variants without side effects.

---

## 4. Citation Index

| # | Source | Scope in Elysian Fields | URL |
| ---: | --- | --- | --- |
| 1 | **NVIDIA RTXDI 3.0** (`Doc/RestirPT.md`) | Unified DI+GI+PT reservoir, `FixedThreshold` vs `Footprint`, stochastic decorrelation for DLSS-RR / NRD | [`https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md`](https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md) |
| 2 | **Lin, Kettunen & Wyman (I3D 2026)** — *ReSTIR PT Enhanced* | Footprint reconnection + jitter sigmas, lobe-indexed PSS, reciprocal neighbor pairing, duplication maps | [`https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/`](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/) |
| 3 | **NVIDIA Toronto AI** — *DiffusionRenderer* | Inverse G-buffer de-lighting & forward relighting manifest for card art and Boss Phase lighting shifts | [`https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/`](https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/) |
| 4 | **NVlabs** — *DVSM* (`TTB-DVSM`) | `O(1)` fast-weight MLP novel-view synthesis with `kv_cache_bytes == 0` for 3D card dioramas & backdrops | [`https://github.com/NVlabs/DVSM`](https://github.com/NVlabs/DVSM) |
| 5 | **NVIDIA Real-Time Rendering Research** | LSS hair/fur/hosiery-cord primitives, `coop-vec` neural shading / `8DNA`, Multi-Layer Reservoir Splatting | [`https://research.nvidia.com/research-area/real-time-rendering`](https://research.nvidia.com/research-area/real-time-rendering) |
