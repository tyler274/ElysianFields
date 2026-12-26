# Elysian Fields Live Bevy Renderer, Shader Lab & Offscreen GPU Architecture

Authoritative architecture reference for the live **Bevy `0.20.1`** presentation-layer renderer (`ef-bevy-renderer`), the portable **`naga 30.0.2`** shader validation and cross-compilation suite (`ef-shader-lab`), and the **`wgpu 30.0.2`** offscreen capture and differential verification harness (`ef-gpu-offscreen`).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md).

---

## 1. End-to-End Frame & Verification Flow

The live renderer preserves strict separation between headless simulation (`MainWorld` ECS + deterministic physics/rules) and GPU presentation (`RenderApp`). Pre-allocated double buffers transfer frame state into Bevy `0.20.1`'s schedule-based `RenderGraph`, while the standalone `wgpu 30.0.2` harness verifies canonical shaders offscreen with zero-leak staging accounting.

```mermaid
flowchart LR
    MW["MainWorld (Bevy 0.20.1 ECS)\nCamera, Clarity, Telemetry"]
    EXT["DoubleBufferedExtractor\n(Zero-Alloc Ping-Pong Slots)"]
    subgraph RG["Bevy 0.20.1 Schedule-Based RenderGraph (RenderGraphSystems::Render)"]
        N1["EfBvhRefitNode"]
        N2["EfGbufferHosieryNode"]
        N3["EfRestirDiGiNode"]
        N4["EfNrcCacheNode\n(Desktop RT Only)"]
        N5["EfUpscalerCompositeNode"]
        N6["EfVfxTabletopNode"]
    end
    RING["StagingUploadRing\n(ef-gpu-arena-verifier, 256 B Align)"]
    DIFF["ef-diff-render & ef-gpu-golden\n(PSNR / SSIM / OKLab+Sobel)"]

    MW --> EXT
    EXT --> N1
    N1 --> N2
    N2 --> N3
    N3 --> N4
    N3 --> N5
    N4 --> N5
    N5 --> N6
    N6 --> RING
    RING --> DIFF
```

### 1.1 Bevy `0.20.1` Schedule-Based `RenderGraph`

Bevy `0.20.1` replaced the legacy `RenderLabel` node API with the schedule-based `bevy::render::renderer::RenderGraph` (`ScheduleLabel`) and `RenderGraphSystems` (`SystemSet`). Each of the six `Ef*Node` markers in `ef-bevy-renderer::graph` derives `SystemSet` and chains strictly inside `RenderGraphSystems::Render` via `configure_bevy_render_graph_sets(schedule)`.

When `EfRendererPlugin` runs inside a headless CI `App::new()` (without `RenderApp`), it initializes all resources (`CompiledEfRenderGraph`, `UpscalerBridgeConfig`, `RestirPtEnhancedConfig`, `DoubleBufferedExtractor`, `GpuTimestampProfiler`, `RendererFrameConfig`, `RendererTelemetry`) and schedules `extract_frame_to_double_buffer` in `PostUpdate`. When `RenderApp` is present, it additionally attaches `mark_render_extract_tick` to `ExtractSchedule`, initializes `RenderGraph`, chains all six `Ef*Node` sets, and executes `EfVfxTabletopNode` to record live render-graph ticks.

| Node (`EfRenderNodeKind`) | Upstream `RenderPassKind` Mapping | Default Dependencies | Desktop RT Budget | Mobile Hybrid Budget | Browser WebGPU Budget | Active Targets |
| --- | --- | --- | ---: | ---: | ---: | --- |
| `EfBvhRefitNode` | `ShadowOrBvhBuild`, `ClothHairAndHosierySim` | *(root)* | `2.2 ms` | `2.5 ms` | `4.5 ms` | All |
| `EfGbufferHosieryNode` | `GBufferAndCardSlabs`, `StockingsFishnetsMicroNormal` | `EfBvhRefitNode` | `3.5 ms` | `3.8 ms` | `8.0 ms` | All |
| `EfRestirDiGiNode` | `PathTraceAndRestir` | `EfGbufferHosieryNode` | `4.2 ms` | `4.8 ms` | `7.5 ms` | All |
| `EfNrcCacheNode` | `NeuralRadianceCache` | `EfRestirDiGiNode` | `2.0 ms` | `0.0 ms` | `0.0 ms` | `DesktopHardwareRt` only |
| `EfUpscalerCompositeNode` | `RayReconstructionUpscale`, `TacticalClarityOverlayComposite` | `EfRestirDiGiNode`, `EfNrcCacheNode` | `2.8 ms` | `3.2 ms` | `7.5 ms` | All |
| `EfVfxTabletopNode` | `VfxAndPathAuras`, `DifferentialGoldenCapture` | `EfUpscalerCompositeNode` | `1.9 ms` | `2.3 ms` | `5.8 ms` | All |

Graph compilation (`compile_ef_render_graph` / `compile_ef_render_graph_from_nodes`) validates node uniqueness (`DuplicateNode`), dependency existence (`MissingDependency`), and acyclicity (`CycleDetected`) using deterministic Kahn topological sorting with `BTreeSet` tie-breaking, producing an FNV-1a 64-bit `graph_digest`.

### 1.2 Zero-Allocation Extraction & Timestamp Profiling

- **`DoubleBufferedExtractor`** (`crates/ef-bevy-renderer/src/extraction.rs`): Maintains two pre-allocated `ExtractedFrameSnapshot` slots (default `DEFAULT_MAX_EXTRACTED_INSTANCES = 64`, `TRACKED_GPU_ARENA_COUNT = 6`). Each frame clears vectors in place (`clear()`), writes the camera view-projection matrix, `48 B` `HosieryUniformBlock`, `ClarityTransitionState` (from `ef-bevy-table-3d`), instance records, and `ArenaFrameBudgetSnapshot` conservation verdicts, then calls `commit_and_swap()`. `has_zero_capacity_growth()` verifies that neither slot reallocated after warmup.
- **`GpuTimestampProfiler`** (`crates/ef-bevy-renderer/src/profiler.rs`): Requires an explicit `HardwareExecutionLabel` (`HeadlessCi`, `SoftwareWebGpu`, `MobileSoc`, `DesktopRtGpu`). Discards `SHOWCASE_WARMUP_FRAMES` (`30`), measures `SHOWCASE_MEASURED_FRAMES` (`300`), computes nearest-rank `p50`/`p95`/`p99` latencies, and fails closed on `MissingHardwareLabel`, `InsufficientProfilerSamples`, `InvalidTimingSample`, `PassBudgetExceeded`, or `FrameBudgetExceeded`.

---

## 2. Portable `naga 30.0.2` Shader Catalog & ABI Layouts

`ef-shader-lab` parses, validates, reflects, and cross-compiles all **9 WGSL shaders** (4 existing workspace shaders + 5 new shader-lab shaders) using **`naga 30.0.2`** under strict portable settings:

- **Validation:** `ValidationFlags::all()` with **`Capabilities::empty()`** (zero hardware-only WGSL `enable` directives; invalid syntax, duplicate bindings, and `wgpu_ray_query` extensions fail closed).
- **Backends:** Canonical `WGSL` (`EXPLICIT_TYPES`, verified via re-parse round-trip), `SPIR-V 1.0` (`LABEL_VARYINGS | CLAMP_FRAG_DEPTH`, magic `0x0723_0203`), and `MSL 2.1` (`fake_missing_bindings`, `zero_initialize_workgroup_memory`, `force_loop_bounding`, verified containing `metal_stdlib`).

### 2.1 Validated 9-Shader Matrix

| Shader | Origin | Entry Points | Bindings | WGSL Out | SPIR-V Words | MSL Out | FNV-1a Digest |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| `hosiery_anisotropic.wgsl` | Existing (`ef-cloth-hair-sim`) | `fs_main`, `vs_main` | 1 | `5,737 B` | `1,949 w` | `7,648 B` | `0xa0243c463f37ba7b` |
| `hologram_avatar.wgsl` | Existing (`ef-vfx-summon`) | `fs_main`, `vs_main` | 1 | `2,560 B` | `1,177 w` | `3,960 B` | `0xd4aec93db4fad96c` |
| `summon_circle.wgsl` | Existing (`ef-vfx-summon`) | `fs_main`, `vs_main` | 1 | `2,918 B` | `1,172 w` | `3,906 B` | `0x2d7e6e765844e481` |
| `weakness_break_flash.wgsl` | Existing (`ef-vfx-summon`) | `fs_main`, `vs_main` | 1 | `2,094 B` | `835 w` | `2,884 B` | `0x478b5caa836374f7` |
| `restir_di_gi.wgsl` | New (`ef-shader-lab`) | `cs_restir_di_gi` | 5 | `19,252 B` | `5,125 w` | `20,481 B` | `0xe9a0a58192c4a793` |
| `nrc_online_cache.wgsl` | New (`ef-shader-lab`) | `cs_nrc_query`, `cs_nrc_update` | 5 | `7,125 B` | `2,384 w` | `7,820 B` | `0x653a89ff8e399a45` |
| `bvh_pathtrace_inline.wgsl` | New (`ef-shader-lab`) | `cs_bvh_pathtrace` | 4 | `13,931 B` | `4,105 w` | `15,400 B` | `0x6d75490d0351f3d0` |
| `hosiery_fishnet_pbr.wgsl` | New (`ef-shader-lab`) | `fs_main`, `vs_main` | 2 | `6,899 B` | `2,388 w` | `8,841 B` | `0x42c790d552aa4c29` |
| `card_foil_tabletop.wgsl` | New (`ef-shader-lab`) | `fs_main`, `vs_main` | 1 | `5,288 B` | `1,979 w` | `6,925 B` | `0x800d83cf1e79c2fc` |

All 4 existing repository shaders pass `Capabilities::empty()` validation without modification and emit 16-byte-aligned uniform blocks. All 5 new shaders are embedded via `include_str!` for full `wasm32` portability.

### 2.2 Reflected Uniform & Reservoir ABI Contracts

#### `HosieryUniformBlock` — 48 Bytes, 16-Byte Aligned (`hosiery_fishnet_pbr.wgsl`)

`verify_hosiery_uniform_layout()` proves byte-for-byte and offset-for-offset parity between WGSL `HosieryUniformBlock` (`@group(0) @binding(0)`) and host `ef_viewport_wgpu_bridge::HosieryUniformBlock` (`#[repr(C)]`, `HOSIERY_UNIFORM_BLOCK_SIZE == 48`).

| Offset (B) | Field | WGSL Type | Role |
| ---: | --- | --- | --- |
| `0` | `denier` | `f32` | Fiber linear density driving Beer–Lambert extinction |
| `4` | `anisotropic_ratio` | `f32` | Microcylinder sheen lobe exponent shaping |
| `8` | `moire_filter_strength` | `f32` | Nyquist blend weight suppressing lattice Moiré |
| `12` | `mip_bias_ev` | `f32` | Screen-derivative band-limiting mip bias (EV) |
| `16` | `fresnel_f0` | `f32` | Schlick dielectric Fresnel base reflectance |
| `20` | `weave_mode_u32` | `u32` | Weave discriminant (`0`–`3`: sheer, opaque, fishnet, lace) |
| `24` | `transmission_r` | `f32` | Underlying skin transmission tint (R) |
| `28` | `transmission_g` | `f32` | Underlying skin transmission tint (G) |
| `32` | `transmission_b` | `f32` | Underlying skin transmission tint (B) |
| `36` | `pad` | `u32` | Explicit zeroed padding |
| `40` | `pad_align_0` | `u32` | Explicit 16-byte tail alignment word 0 |
| `44` | `pad_align_1` | `u32` | Explicit 16-byte tail alignment word 1 |

#### `UnifiedPathReservoir` — 64 Bytes, 16-Byte Aligned (`restir_di_gi.wgsl`)

`verify_unified_path_reservoir_layout()` enforces an exact 64-byte (`4 × 16 B`) scalar-packed ABI across 16 fields so DI, GI, and indirect PT share a single reservoir buffer without per-domain duplication.

| Offset (B) | Field | WGSL Type | Role |
| ---: | --- | --- | --- |
| `0`–`8` | `selected_r`, `selected_g`, `selected_b` | `3 × f32` | Selected path contribution radiance (linear RGB) |
| `12` | `target_pdf` | `f32` | Target function value $\hat{p}$ at canonical shading point |
| `16` | `weight_sum` | `f32` | Running resampled importance weight sum $w_{\text{sum}}$ |
| `20` | `final_weight` | `f32` | Normalized unbiased contribution weight $W$ |
| `24` | `sample_count` | `u32` | Clamped effective history count $M$ |
| `28` | `path_flags` | `u32` | Packed `path_kind`, `lobe_index`, `age_frames`, `dup_count`, `RECONNECTED` (bit 24), `DECORRELATED` (bit 25) |
| `32`–`40` | `rc_pos_x`, `rc_pos_y`, `rc_pos_z` | `3 × f32` | Reconnection vertex world-space position |
| `44` | `rc_roughness` | `f32` | Roughness at reconnection vertex |
| `48` | `pss_seed` | `u32` | Lobe-indexed primary sample space RNG seed for random replay |
| `52` | `jacobian_abs` | `f32` | Checked finite clamped Jacobian determinant $\|J\|$ |
| `56` | `reciprocal_idx` | `u32` | Paired spatial reuse neighbor pixel index (`0xFFFFFFFF` if none) |
| `60` | `sample_id` | `u32` | Identifier used for duplication-map tracking |

---

## 3. RTXDI 3.0 & *ReSTIR PT Enhanced* (I3D 2026) Integration

`EfRestirDiGiNode` (`crates/ef-bevy-renderer/src/restir.rs`) and `restir_di_gi.wgsl` implement the core architectural advances from **NVIDIA RTXDI 3.0** (`Doc/RestirPT.md`) and **Lin, Kettunen & Wyman (I3D 2026), *"ReSTIR PT Enhanced"***:

1. **Unified DI + GI + PT Path Reservoir (`unified_di_gi_reservoir: true`)**: Consolidates direct illumination, indirect diffuse/glossy GI, and multi-bounce PT suffixes into one 64-byte `UnifiedPathReservoir` containing both the reconnection vertex and the lobe-indexed `pss_seed`.
2. **Footprint-Based Hybrid-Shift Reconnection (`ReconnectionMode::Footprint`, default)**:
   - Evaluates projected path footprint (`camera_distance * roughness`) against stochastically jittered thresholds:
     - `min_connection_footprint = 0.05` (`min_connection_footprint_sigma = 0.015`)
     - `min_pdf_roughness = 0.22` (`min_pdf_roughness_sigma = 0.08`)
   - Diffuse surfaces with wide projected footprints use **vertex reconnection**; glossy holographic foil and anisotropic hosiery lobes fall back to **random replay**, preventing smeared specular glints or energy spikes.
   - **Checked finite Jacobian clamping:** Both host `RestirPtEnhancedConfig::clamp_jacobian()` (`max_jacobian_clamp = 10.0`) and WGSL `checked_jacobian()` fail closed to `0.0` on non-positive, zero-denominator, or non-finite values.
3. **Reciprocal Neighbor Pairing (`reciprocal_neighbor_pairing: true`)**:
   - `reciprocal_partner()` computes an exact XOR involution across `(gid.x, gid.y)` parameterized by frame index and spatial radius, pairing pixels symmetrically to halve spatial shift-mapping cost compared to one-way neighbor gathers.
4. **Stochastic Decorrelation & Duplication Maps**:
   - `@group(0) @binding(4) duplication_map: array<u32>` counts neighbor sample-ID collisions across spatial reuse passes.
   - The preserved independent `initial_reservoir` participates in a 1-sample MIS Bernoulli trial modulated by `decorrelation_factor` (amplified by duplicate count) and tags `PATH_FLAG_DECORRELATED` (bit `25`).
5. **DLSS Ray Reconstruction Auto-Decorrelation**:
   - `DecorrelationConfig::for_upscaler(ActiveUpscalerKind::DlssSrRr)` automatically enables:
     - `enabled = true`
     - `decorrelation_factor = 0.35`
     - `duplication_map_enabled = true`
   - `Fsr4`, `Xess2`, and `SvgfTaaFallback` leave stochastic decorrelation disabled by default (`enabled = false`, `decorrelation_factor = 0.0`, `duplication_map_enabled = false`) so open SVGF and non-RR backends preserve maximum raw sample reuse efficiency.

For primary literature citations and upcoming frontier rendering tracks, see [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md).

---

## 4. Live `wgpu 30.0.2` Offscreen Verification

`ef-gpu-offscreen` executes four self-contained `@workgroup_size(8, 8, 1)` WGSL compute shaders (`16 B` uniform block `[width, height, scene_id, 0]`, packed RGBA8 `u32` storage output) and scores every capture against an exact matching pure-Rust CPU reference via `ef-diff-render` and `ef-gpu-golden`. Zero compile coupling exists between `ef-gpu-offscreen` and `ef-shader-lab`.

### 4.1 Live Hardware GPU Results — NVIDIA GeForce RTX 4090 (`512×512`)

- **Backend:** `live_hardware_gpu`
- **Adapter:** `NVIDIA GeForce RTX 4090`
- **Driver Fingerprint:** `linux:vulkan_ray_query:vendor_0x10de:NVIDIA 620.85.02`
- **Resolution:** `512×512` (`1,048,576 B` tightly packed RGBA8 per scene)
- **Suite Verdict:** `all_passed = true` · `total_arena_live_bytes_after_free = 0` · `suite_digest = 0x06f8ff0ebb711529`

| Canonical Scene | PSNR (Min Threshold) | SSIM (Min Threshold) | Max Channel Delta | Perceptual Edge Err | Leaked Staging Bytes | Pass | Frame Digest |
| --- | ---: | ---: | ---: | ---: | ---: | :---: | --- |
| `CardFoilTabletop` | `100.00 dB` (`32.00 dB`) | `1.00000` (`0.92`) | `1` | `0.00000` | `0` | Yes | `0xae724ec56bec2e3f` |
| `HosierySheerGradient` | `100.00 dB` (`30.00 dB`) | `1.00000` (`0.90`) | `1` | `0.00000` | `0` | Yes | `0x689e5c9dac1b7a57` |
| `FishnetMoireStress` | `87.20 dB` (`30.00 dB`) | `1.00000` (`0.90`) | `1` | `0.00000` | `0` | Yes | `0x088f1e9a5cee623d` |
| `BossSummonVfxBloom` | `100.00 dB` (`32.00 dB`) | `1.00000` (`0.92`) | `1` | `0.00000` | `0` | Yes | `0xbc441cd9f64eab88` |

The 1-LSB maximum channel delta reflects benign IEEE-754 transcendental rounding (`sin`/`cos`/`exp`/`pow`) differences between GPU hardware SFUs and host `f32`, staying well inside every `ef-gpu-golden` perceptual threshold.

### 4.2 Zero-Leak Staging Arena Verification

Each scene capture wraps its uniform upload and readback buffer lifetimes in `ef_gpu_arena_verifier::GpuArenaAllocator` configured as `GpuArenaKind::StagingUploadRing` with `STAGING_ALIGNMENT_BYTES = 256` (`HOSIERY_UNIFORM_ALIGNMENT_BYTES`):

1. `arena.begin_frame()`
2. Transient `alloc(16, 256, true)` (uniform) and `alloc(pixel_bytes, 256, true)` (readback)
3. Compute pass dispatch, `copy_buffer_to_buffer`, async `map_async(MapMode::Read)`, synchronous `#![forbid(unsafe_code)]` `block_on` + `device.poll(PollType::wait_indefinitely())`
4. Copy bytes, drop mapped view, `readback_buf.unmap()`
5. Explicit `arena.free(staging_handle)`, `arena.free(uniform_handle)`, `arena.end_frame()`
6. Fail closed (`OffscreenError::StagingLeak`) if `arena.live_bytes() != 0`

### 4.3 Graceful Fallback & Browser WebGPU Contracts

| Backend Kind (`ExecutionBackendKind`) | Selection Condition | Behavior |
| --- | --- | --- |
| `LiveHardwareGpu` | Native discrete/integrated/virtual `wgpu` adapter available | Runs live Vulkan/DX12/Metal compute shaders; scores GPU output against CPU reference |
| `LiveSoftwareGpu` | Native software rasterizer/compute adapter (e.g., lavapipe, SwiftShader) | Runs live compute shaders on software adapter; maps golden target to `SoftwareReference` |
| `HeadlessCiFallback` | No native GPU adapter or Vulkan loader exposed (e.g., headless CI) | Evaluates deterministic pure-Rust CPU reference (`100.00 dB`, `1.00000` SSIM, `0` leaked staging bytes) without panicking |
| `WasmWebGpuContract` | `target_arch = "wasm32"` | Emits declarative `WebGpuContract` (`entry_point: "main"`, `workgroup_size: [8, 8, 1]`, `uniform_buffer_bytes: 16`, `pixel_stride_bytes: 4`, `required_features: []`, `staging_alignment_bytes: 256`) with zero blocking readback |

*(On Linux systems where `libvulkan.so.1` resides outside the default loader path, omitting it cleanly exercises `HeadlessCiFallback`, while exporting the Vulkan driver directory activates `LiveHardwareGpu`.)*
