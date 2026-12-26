# Elysian Fields Path Tracing, Neural Rendering & Performance Architecture

Authoritative technical specification for the tiered cross-platform rendering stack, hardware ray-traced global illumination, pluggable neural upscaling and reconstruction, online radiance caching, hair/stockings/fishnets demodulation contracts, frame-time and VRAM arena budgets, regression ratchets, and formal verification touchpoints in **Elysian Fields**.

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md).

---

## 1. Tiered Cross-Platform Renderer Architecture

Elysian Fields decouples simulation correctness from rendering fidelity across five explicit tiers. Every gameplay invariant, deterministic physics step, hidden-information projection, and hosiery deformation kernel runs identically regardless of active render tier so fast iterative checks remain decoupled from GPU scheduling.

```mermaid
flowchart TB
    subgraph Sim["Authoritative Headless Simulation (Tier 0 — Zero GPU)"]
        RULES["ef-mtg-rules / ef-mtg-politics\nef-roguelike-core / ef-currency-wars\nef-roguelike-pvpve"]
        SIM120["ef-cloth-hair-sim (120 Hz XPBD)\nCosserat hair, panel cloth,\nhosiery F_2d & transmittance"]
        SHELL["ef-game-shell / ef-tabletop-3d\nef-net-commander / ef-qa-soak"]
    end

    subgraph RT["Hardware & Hybrid Rendering Pipeline"]
        T1["Tier 1 — Desktop Hardware Path Tracing\nbevy_solari 0.20.1 · VK_KHR_ray_query / RT Pipeline\nDXR 1.2 · Metal 3/4 RT Cores · ReSTIR DI / GI / PT"]
        T3["Tier 3 — Neural Rendering Layer\nOnline NRC · Neural Cloth/Hosiery BRDF MLPs\nNeural Texture Compression (NTC)"]
        T2["Tier 2 — Pluggable UpscalerBackend Trait\nDLSS SR+RR+FG | FSR 3/4 | XeSS 2 | Open SVGF/NRD"]
        T4["Tier 4 — Mobile & WebGPU Targets\nVulkan/Metal inline ray queries + half-res GI\nwasm32 WebGPU compute BVH + raster/RT hybrid"]
    end

    subgraph Compose["Final Composition"]
        UI["Holographic VFX (ef-vfx-summon)\nPost-Upscale Crisp HUD & AccessKit"]
    end

    RULES --> SHELL
    SIM120 --> T1
    SIM120 --> T4
    SHELL --> T1
    SHELL --> T4
    T1 <--> T3
    T1 --> T2
    T3 --> T2
    T2 --> UI
    T4 --> UI
```

### 1.1 Tier 0 — Fast Iterative Dev Check & Headless CI

- **Stack:** Headless `Bevy 0.20.1` (`MinimalPlugins` + explicit ECS/state/asset plugins, zero `bevy_render` / `wgpu` / windowing / audio backends), `avian3d 0.8.0`, `bevy_replicon 0.45.11`, and pure-Rust `ef-cloth-hair-sim`.
- **Execution envelope:** Full **1,000-game deterministic soak** (`ef-qa-soak` across 2-player constructed, 4-player Commander pods, Act 0 tutorials, and Plane 1 Divergent Universe + Currency Wars runs) completes in **`< 2 s`** on standard CPU hosts with zero GPU driver initialization.
- **Invariant parity:** All rules legality, CR 704.5 SBAs, fog-of-war redaction, `120 Hz` XPBD constraint stability, Beer–Lambert hosiery transmittance bounds, and `Stage3dAct` commercial voice gates execute and fail fast at Tier 0 before any Tier 1–4 GPU run is scheduled.

### 1.2 Tier 1 — Desktop Hardware Path Tracing (`bevy_solari 0.20.1`)

- **Engine integration:** Built on **`bevy_solari 0.20.1`** behind opt-in native rendering features on `ef-game-app` so headless crates stay GPU-free.
- **Hardware ray-tracing APIs:**
  - **Linux / Windows (Vulkan):** `VK_KHR_ray_query` for inline visibility, shadow, and material-query loops; `VK_KHR_ray_tracing_pipeline` for divergent secondary bounce and hair/cloth continuation rays.
  - **Windows (DirectX 12):** **DXR 1.2** with opacity micromaps (OMMs) and shader execution reordering (SER) where exposed by hardware drivers to cut divergence across mixed foil cards, volumetric hologram shells, and cutout lace/fishnet trims.
  - **macOS / Apple Silicon:** **Metal 3/4 RT Cores** using hardware acceleration structures and indirect command buffers for low-CPU-overhead submission.
- **Unified Resampled Path Integrator (ReSTIR DI / GI / PT):**
  - **Direct Illumination (ReSTIR DI):** Spatiotemporal reservoir resampling across tabletop area lamps, holographic summon rings, Weakness Break bursts, and emissive arena panels. Based on **Bitterli et al.**, *"Spatiotemporal Reservoir Resampling for Real-Time Ray Tracing with Dynamic Direct Lighting"*, ACM SIGGRAPH 2020.
  - **Global Illumination (ReSTIR GI):** World-space/screen-space path-suffix resampling capturing soft card-to-felt color bleed, specular bounce under skirts and collars, and multi-bounce stage lighting without pre-baked lightmaps for dynamic summons. Based on **Ouyang et al.**, *"ReSTIR GI: Path Resampling for Real-Time Path Tracing"*, High-Performance Graphics (HPG) 2021.
  - **Path Tracing (ReSTIR PT):** Generalized path resampling connecting canonical specular/glossy/transmissive chains (glass tokens, foil cards, silk/nylon hosiery micro-sheen, hair dual-scattering lobes) using rigorous Jacobian correction and pairwise MIS weights to preserve unbiased energy conservation. Based on **Lin et al.**, *"Generalized Resampled Importance Sampling: Foundations of ReSTIR"*, ACM SIGGRAPH 2022, extended in the live renderer with **NVIDIA RTXDI 3.0** ([`Doc/RestirPT.md`](https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md)) and **Daqi Lin, Markus Kettunen, and Chris Wyman**, *"ReSTIR PT Enhanced: Algorithmic Advances for Faster and More Robust ReSTIR Path Tracing"*, I3D 2026 ([publication](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/)) — see [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) for the implemented 64-byte `UnifiedPathReservoir`, footprint-based hybrid reconnection, reciprocal neighbor pairing, and DLSS-RR stochastic decorrelation contract.
- **Dynamic TLAS/BLAS discipline:** Static arena geometry builds compacted BLAS buffers once at scene load; cards, tokens, and VRM rigs share instanced/skinned BLAS pools updated via bounded per-frame refit budgets.

### 1.3 Tier 2 — Pluggable `UpscalerBackend` Trait

Vendor-specific neural reconstruction, super resolution, and frame generation SDKs are strictly isolated behind a clean trait boundary and opt-in Cargo features. Core rendering passes depend only on the abstract interface and never import vendor headers or runtime libraries directly.

| Backend | Cargo Feature | Capabilities | Target Hardware |
| --- | --- | --- | --- |
| **NVIDIA DLSS** | `upscale-dlss` | Super Resolution (SR), **Ray Reconstruction (RR)**, Frame Generation (FG) | Desktop RT-core GPUs supporting DLSS SDK |
| **AMD FSR 3/4** | `upscale-fsr` | Temporal upscaling (FSR 3/4 ML path where supported), Optical Flow Frame Gen | Cross-vendor desktop GPUs & handheld APUs |
| **Intel XeSS 2** | `upscale-xess` | AI super resolution, low-latency frame sync, XeSS Frame Gen | Intel Arc & cross-vendor DP4a/XMX desktop GPUs |
| **Open SVGF / NRD** | `upscale-svgf` *(default)* | Wavelet à-trous variance-guided spatiotemporal denoiser & optional temporal anti-aliasing | Universal fallback (open Vulkan, Metal, DX12, WebGPU) |

The open **SVGF** fallback implements edge-stopping spatiotemporal variance-guided filtering based on **Schied et al.**, *"Spatiotemporal Variance-Guided Filtering: Real-Time Reconstruction for Path-Traced Global Illumination"*, High-Performance Graphics (HPG) 2017, using depth, normal, luminance-variance, and material-coverage edge weights.

```rust
pub struct UpscalerCapabilities {
    pub super_resolution: bool,
    pub ray_reconstruction: bool,
    pub frame_generation: bool,
    pub optical_flow_low_latency: bool,
    pub requires_demodulated_guides: bool,
}

pub struct UpscalerGuideInputs<'a> {
    pub color_noisy_diffuse: &'a GpuTextureView,
    pub color_noisy_specular: &'a GpuTextureView,
    pub depth_linear: &'a GpuTextureView,
    pub motion_vectors_unjittered: &'a GpuTextureView,
    pub primary_albedo_diffuse: &'a GpuTextureView,
    pub specular_albedo_f0: &'a GpuTextureView,
    pub normal_roughness: &'a GpuTextureView,
    pub tangent_anisotropy_oct: &'a GpuTextureView,
    pub hosiery_coverage_transmittance: &'a GpuTextureView,
    pub disocclusion_mask: &'a GpuTextureView,
    pub jitter_offset_px: [f32; 2],
    pub delta_time_s: f32,
    pub reset_history: bool,
}

pub trait UpscalerBackend: Send + Sync {
    fn id(&self) -> UpscalerBackendId;
    fn capabilities(&self) -> UpscalerCapabilities;
    fn resize(&mut self, render_extent: [u32; 2], output_extent: [u32; 2]) -> Result<(), UpscalerError>;
    fn evaluate(
        &mut self,
        encoder: &mut RenderCommandEncoder<'_>,
        guides: UpscalerGuideInputs<'_>,
        output_hdr: &GpuTextureView,
    ) -> Result<(), UpscalerError>;
}
```

- **Fail-soft runtime selection:** At renderer startup, the backend registry probes compiled-in feature flags in preference order (`DLSS` → `FSR` → `XeSS` → `SVGF`). Missing runtime drivers or unsupported adapter capabilities degrade cleanly to `upscale-svgf` with explicit diagnostic telemetry and zero panic.
- **Zero-leak UI boundary:** Post-processing draws diegetic HUD text, oracle panels, stack rails, and MSDF mana icons **after** `UpscalerBackend::evaluate` so typography never suffers temporal smearing or frame-generation ghosting.

### 1.4 Tier 3 — Neural Rendering Pipeline

1. **Online Neural Radiance Cache (NRC)**
   - Implements a compact, fully-fused online-trained radiance MLP querying indirect diffuse and glossy radiance after short path prefixes (`depth <= 2` primary + bounce). Based on **Müller et al.**, *"Real-Time Neural Radiance Caching for Path Tracing"*, ACM SIGGRAPH 2021.
   - **Self-training suffix budget:** A fixed, deterministic fraction of screen pixels (`<= 3%` training rays per frame, interleaved via blue-noise stratification) continues tracing deeper path suffixes to update the cache online—adapting smoothly when Boss Phase Saga transforms shift arena lighting mood without baking offline lightmaps.
   - **Clamped stability:** Target radiance updates apply log-space Huber loss and strict luminance firefly clamping before gradient accumulation so single-frame Ultimate flashes never corrupt long-term cache weights.
   - **Fallback:** When hardware cooperative-matrix / wave-MMA instructions are unavailable, NRC disables automatically and Tier 1 routes secondary bounces through ReSTIR GI + longer PT suffix caps (or Tier 4 half-res temporal GI).

2. **Compact Neural Cloth & Hosiery BRDF MLPs**
   - Procedural yarn-level multi-scattering for knitted tights, sheer silk nylon, and multi-ply lace trims requires high stochastic sample counts if traced naively. Compact offline-trained BRDF MLPs (2–3 hidden layers, `32–64` neurons, FP16/INT8 weights packed in constant/storage buffers) evaluate effective directional reflectance conditioned on `(wo, wi, F_2d_stretch, denier, fiber_tangent)`.
   - **Crisp lattice preservation:** Neural BRDF evaluation models *micro-fiber scattering inside each yarn strand*; macro-scale diamond/hexagonal fishnet topology remains strictly **analytical** (`fwidth` / ray-differential band-limited SDF defined in [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)) so MLPs never blur, soften, or introduce Moiré into fine fishnet apertures.

3. **Neural Texture Compression (NTC)**
   - High-resolution PBR stacks (albedo, normal, roughness, metalness, anisotropy tangent, denier/lace masks, foil masks) compress jointly into compact neural latent feature grids plus tiny per-material decoder MLPs.
   - **VRAM savings target:** `4×`–`8×` lower resident footprint relative to uncompressed BC7/BC5 mip pyramids for equivalent visual PSNR on correlated material sets, keeping hero character attire and card-art atlas pools well inside desktop and flagship mobile VRAM ceilings.
   - **Dual-target fallback:** On adapters without fast tensor/DP4a decode throughput or under `wasm32`, the asset pipeline falls back identically to standard **BC7/BC5**, **ASTC 4×4**, or **KTX2 / BasisU UASTC** atlases defined in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md).

### 1.5 Tier 4 — Mobile & Browser WebGPU (`/elysianfields`)

| Sub-Tier | API & Traversal | GI & Shading Strategy | Hosiery & Hair Adaptation | Frame Target |
| --- | --- | --- | --- | --- |
| **Mobile Flagship** | Vulkan / Metal inline ray queries (`ray_query`) | Half-resolution temporal GI + 1-bounce specular reflections + contact shadows | Ribbon/card hair LOD + analytical Beer–Lambert hosiery & band-limited fishnet SDF (neural BRDF optional) | `16.6 ms` (`60 FPS`, thermal-governed) |
| **Browser WebGPU** | `wasm32` WebGPU compute-shader BVH + hybrid raster/RT fallback | Rasterized primary visibility + compute-traced shadow/ambient rays + lightweight SVGF temporal pass | Card-tier hair + analytical `fwidth` hosiery/fishnet shader; zero NRC online training overhead | `16.6–33.3 ms` (`30–60 FPS`) |
| **WebGL2 Compat** | `wasm32` WebGL2 forward PBR | Single-pass baked irradiance probes + analytic directional/point lighting | Simplified anisotropic sheen + Beer–Lambert transmittance + `fwidth` fishnet alpha-test/blend | `<= 33.3 ms` (`30 FPS` floor) |

- **Thermal governor (Mobile):** Monitors rolling `p95` GPU frame time and OS thermal pressure callbacks; smoothly scales internal GI resolution (`0.75×` → `0.5×`) before dropping foreground card or dialogue clarity.
- **Asset parity:** All Tier 4 targets load from the exact `/elysianfields` chunked streaming manifests and share identical rules and `AccessKit 0.24.1` parity with Tier 0–3.

---

## 2. Hair, Stockings & Fishnets Demodulation Contract

Standard path-tracing denoisers assume isotropic diffuse albedo over solid surfaces. Fine diamond fishnet lattices, semi-sheer stretched silk stockings, and specular dual-scattering hair strands violate those assumptions and suffer **ghosting, boiling, Moiré shimmer, and smearing** under naive temporal accumulation.

Every ray-traced and hybrid frame enforces the following **strict demodulation and guide-buffer contract** before invoking `UpscalerBackend::evaluate` (DLSS Ray Reconstruction, FSR 3/4, XeSS 2, or open SVGF/NRD):

### 2.1 Mandatory Guide-Buffer Layout

| Buffer / Channel | Format | Content & Encoding | Why Denoisers Need It |
| --- | --- | --- | --- |
| **`color_noisy_diffuse`** | `RGBA16F` | Demodulated diffuse irradiance (`L_diff / max(A_diff, eps)`) + specular-hit distance | Prevents dark fishnet cords from contaminating adjacent illuminated skin lighting |
| **`color_noisy_specular`** | `RGBA16F` | Demodulated glossy/sheen radiance (`L_spec / max(F_spec, eps)`) + roughness-weighted lobe variance | Keeps crisp nylon microcylinder sheen & hair glint spikes stable without smearing |
| **`primary_albedo_diffuse`** | `RGBA8_UNORM` | Composited pre-filter base albedo blending skin albedo with attenuated fiber albedo (`T * A_skin + (1 - T) * A_fiber`) | Exact remodulation after lighting denoising preserves razor-sharp weave edges |
| **`specular_albedo_f0`** | `RGBA16F` | Pre-integrated directional `F0`/env-BRDF reflectance for skin, silk/nylon micro-sheen, and hair Marschner `R`/`TT`/`TRT` lobes | Enables energy-conserving separation of view-dependent grazing sheen from diffuse noise |
| **`normal_roughness`** | `RGBA16F` | Perturbed shading normal (including knot/garter skin-bulge normal offset) + effective composite roughness | Prevents lighting bleed across elastic strap indentations and knee micro-wrinkles |
| **`tangent_anisotropy_oct`** | `RG16F` + `R8` | Octahedral-encoded stretched yarn/hair tangent vector + anisotropy magnitude `[0, 1]` | Stops anisotropic highlights from turning isotropic or boiling during camera orbit |
| **`hosiery_coverage_transmittance`** | `RG16F` | `R`: analytical band-limited fishnet/lace cord coverage `[0, 1]`; `G`: strain-coupled Beer–Lambert transmittance `T` | Edge-stopping guide weight halting spatial blurs at diamond aperture boundaries |
| **`motion_vectors_unjittered`** | `RG16F` | Exact screen-space velocity `(prev_uv - curr_uv)` from skeletal skinning + `120 Hz` XPBD deltas, camera jitter removed | Eliminates trailing ghosts behind swinging hair strands and flexing leg meshes |
| **`disocclusion_mask`** | `R8_UNORM` | Bitfield: bit `0` geometry disocclusion, bit `1` semi-transparent layer boundary, bit `2` tear/ladder mask change, bit `3` hair-strand crossing | Triggers immediate history reset/clamp where foreground lace slides over bare skin |

### 2.2 Demodulation & Remodulation Equations

Before filtering, each pixel separates lighting variance from high-frequency material structure:

$$D_{\text{diff}} = \frac{L_{\text{diff}}}{\max(A_{\text{diff}}, \epsilon)}, \qquad D_{\text{spec}} = \frac{L_{\text{spec}}}{\max(F_{\text{spec}}, \epsilon)}, \qquad \epsilon = 10^{-4}$$

After `UpscalerBackend::evaluate` produces temporally stable irradiance estimates $\hat{D}_{\text{diff}}$ and $\hat{D}_{\text{spec}}$ (respecting edge-stopping weights derived from `hosiery_coverage_transmittance`, `tangent_anisotropy_oct`, and `normal_roughness`), final linear HDR radiance remodulates cleanly:

$$L_{\text{final}} = A_{\text{diff}} \odot \hat{D}_{\text{diff}} + F_{\text{spec}} \odot \hat{D}_{\text{spec}} + L_{\text{emissive}}$$

- **Zero Moiré guarantee:** `primary_albedo_diffuse` and `hosiery_coverage_transmittance` are evaluated with analytical screen-space/ray-differential band-limiting (`fwidth` of deformed diamond/hex SDF coordinates; see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)) *at output/demodulation precision*, never via unfiltered point-sampled alpha cutouts.
- **Anti-boiling clamp:** Secondary specular hits on sub-pixel hair strands and cord intersections apply luminance neighborhood variance clamping tied to hit-distance roughness (`k = 1.5..=2.5` standard deviations) before reservoir writeback.
- **Dual-layer velocity hygiene:** When a sheer stocking or fishnet pixel exhibits transmittance $T > 0.15$ over animated skin, motion vectors follow the *dominant visible energy layer* (`skin_uv_vel` when $T > 0.5$ in open fishnet holes; `mesh_vel` on opaque yarn cords) and flag bit `1` of `disocclusion_mask` whenever the gradient of `hosiery_coverage_transmittance` exceeds `0.35`, preventing lattice "rubber-banding" during fast thigh flexion.
- **Tear / ladder state invalidation:** Dynamic tear or ladder-run mask updates from `ef-cloth-hair-sim` mark affected texels in bit `2` of `disocclusion_mask` for one frame so freshly exposed skin snaps cleanly to its true albedo and transmittance without ghosting the torn weave.

### 2.3 Denoiser Preservation Acceptance Matrix

| Scenario | Pass Criterion | Failure Signature Caught |
| --- | --- | --- |
| **Static fishnet close-up (`512`–`1080p` scaled)** | Crisp diamond/hex apertures, zero temporal shimmer variance spike | Moiré aliasing or blurred grey uniform fog |
| **Dynamic thigh/knee flexion (`120 Hz` XPBD)** | Smooth Beer–Lambert opacity opening + taut sheen shift, intact cord intersections | Pulled/smeared knot shadows or broken elastic borders |
| **Rapid camera orbit (`90°/s`)** | Clean grazing rim-gloss tracking yarn tangent, `< 1` frame edge lag | Ghost trails or smeared anisotropic highlights |
| **Hair-over-hosiery crossing** | Independent strand edges separating cleanly from leg lattice behind them | Foreground hair smearing fishnet cords or turning opaque |

---

## 3. Performance Profiling, Optimization & Memory Management

### 3.1 Target Frame-Time Budgets

| Profile | Target Frame Time | Simulation & CPU Upload | TLAS/BLAS Refit | G-Buffer & Guides | ReSTIR DI/GI/PT + Hair/Hosiery | NRC Infer/Train | Upscaler / RR / FG | VFX, Holograms & Post-RR UI | Headroom |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **Desktop 60 FPS** *(Tier 1+2+3, 1440p→4K)* | **`16.6 ms`** | `1.2 ms` | `0.8 ms` | `1.8 ms` | `5.8 ms` | `1.8 ms` | `2.6 ms` | `1.5 ms` | `1.1 ms` |
| **Desktop 120 FPS** *(w/ Frame Gen, real frame)* | **`8.3 ms`** | `0.7 ms` | `0.5 ms` | `1.0 ms` | `2.8 ms` | `0.9 ms` | `1.1 ms` | `0.8 ms` | `0.5 ms` |
| **Mobile Flagship** *(Tier 4, 60 FPS)* | **`16.6 ms`** | `1.5 ms` | `0.7 ms` | `2.4 ms` | `5.4 ms` | `0.0 ms` *(off)* | `2.6 ms` | `2.2 ms` | `1.8 ms` |
| **Browser WebGPU** *(Tier 4, `/elysianfields`)* | **`16.6–33.3 ms`** | `2.0 ms` | `0.9 ms` | `3.2 ms` | `6.0–12.0 ms` | `0.0 ms` *(off)* | `3.0 ms` | `2.5 ms` | `>= 1.0 ms` |

- **Hardware labeling discipline:** Every profiling report and CI summary tags its exact hardware class (`headless_ci_cpu`, `software_webgpu`, `mobile_soc_vulkan`, `desktop_rt_discrete`). Metrics from different hardware tiers are **never** compared against a shared baseline.

### 3.2 GPU Timestamp Query Pass Hierarchy

All GPU profiling instruments a deterministic tree of scoped timestamp queries (`TIMESTAMP_QUERY` / Vulkan `vkCmdWriteTimestamp` / DX12 / Metal counters) resolved asynchronously with a `2`-frame readback ring (zero pipeline stalls):

```text
frame_root
├── sim_upload                 (120 Hz XPBD hair/cloth/hosiery pos, tangent, F_2d, tear mask)
├── accel_struct_update        (TLAS rebuild + dirty skinned/card BLAS refit & compaction)
├── gbuffer_guide_pass         (Primary visibility, demodulated albedos, tangents, coverage, MVs)
├── restir_di                  (Direct illumination spatial + temporal reservoir resampling)
├── restir_gi                  (Indirect diffuse/glossy path-suffix resampling)
├── hair_cloth_hosiery_trace   (Marschner/Chiang hair, panel cloth, Beer–Lambert & fishnet rays)
├── nrc_infer_and_train        (Online MLP cache inference + <= 3% self-training suffix pass)
├── upscaler_rr_pass           (UpscalerBackend: DLSS SR/RR/FG, FSR 3/4, XeSS 2, or open SVGF)
└── vfx_hologram_and_ui_compose (Path rings, Weakness Break shatter, crisp post-RR HUD & AccessKit)
```

- **Query overflow guard:** Timestamp query pools allocate fixed capacity (`64` pairs per in-flight frame × `3` frames in flight) and fail fast in debug/CI builds if a pass attempts to push past the cap.

### 3.3 Strict VRAM / RAM Arena Budgets & Hot-Loop Hygiene

**Zero-allocation per-frame hot loops:** Steady-state rendering and `FixedUpdate` simulation frames perform **zero** general-purpose heap allocations (`0` `Vec` growths, `0` per-frame `String` formatting, `0` dynamic shader/descriptor pool creation). All transient buffers slice pre-allocated ring/linear arenas sized at mode transition:

| Resource Pool / Arena | Desktop Tier 1–3 Cap | Mobile Tier 4 Cap | WebGPU `/elysianfields` Cap | Ownership / Reuse Policy |
| --- | --- | --- | --- | --- |
| **BLAS / TLAS geometry + scratch** | `<= 256 MiB` (scratch `<= 32 MiB`) | `<= 64 MiB` (scratch `<= 12 MiB`) | `<= 32 MiB` (compute BVH) | Static BLAS compacted on load; bounded ring scratch |
| **ReSTIR DI/GI/PT reservoir rings** | `<= 96 MiB` (ping-pong × 2) | `<= 24 MiB` (half-res DI/GI) | `<= 12 MiB` (lightweight GI) | Fixed struct layout, double-buffered per frame parity |
| **NRC weights & training sample ring** | `<= 48 MiB` | `0 MiB` *(disabled)* | `0 MiB` *(disabled)* | Fixed-size MLP buffer + circular blue-noise suffix pool |
| **Guide & demodulation render targets** | `<= 160 MiB` (aliased transient) | `<= 48 MiB` | `<= 32 MiB` | Transient graph aliasing across disjoint pass lifetimes |
| **Texture / NTC atlas pool** | `<= 512 MiB` *(NTC/BC7 active duel)* | `<= 192 MiB` *(ASTC/NTC)* | `<= 64 MiB` *(KTX2/BasisU)* | Active match pool only; zero unloaded planet art |
| **`ef-cloth-hair-sim` XPBD arena** | `<= 16 MiB` CPU / `<= 8 MiB` GPU | `<= 8 MiB` CPU / `<= 4 MiB` GPU | `<= 4 MiB` CPU / `<= 2 MiB` GPU | Pre-sized `SimulationArenaBudget`, zero reallocs |
| **Audio & Voicebox streaming rings** | `<= 32 MiB` | `<= 16 MiB` | `<= 12 MiB` | Lock-free SPSC ring buffers, dry 24 kHz WAV masters |

- **Shader-cache warmup:** At boot and mode entry (`ParlorCarHub`, `DuelArena`, `StageTheater`), a deterministic pipeline warmup step compiles/loads cached SPIR-V, DXIL, Metal libraries, and WGSL pipelines from disk/IndexedDB so first-time card summons, Weakness Break bursts, and Ultimate cut-ins exhibit zero compilation hitching.

### 3.4 Automated Regression Ratchet Schema (`perf-baseline.json`)

Performance checks run differentially against a checked-in, hardware-tagged `perf-baseline.json`. The verifier fails closed if any tracked `p50`, `p95`, `p99`, peak VRAM, allocation counter, or soak time breaches its ratchet tolerance.

```json
{
  "schema_version": "1.0",
  "hardware_tier": "desktop_rt_discrete",
  "scene_profile": "commander_4p_hero_stage_1440p_to_4k",
  "upscaler_backend": "upscale-svgf",
  "tier0_soak_1000_games_ms": {
    "baseline": 1650.0,
    "max_allowed": 2000.0
  },
  "frame_ms": {
    "p50": { "baseline": 11.4, "max_regression_pct": 5.0 },
    "p95": { "baseline": 14.2, "max_regression_pct": 7.5 },
    "p99": { "baseline": 15.8, "max_regression_pct": 8.0 }
  },
  "pass_p95_ms": {
    "sim_upload": 1.0,
    "accel_struct_update": 0.7,
    "gbuffer_guide_pass": 1.6,
    "restir_di": 1.9,
    "restir_gi": 2.4,
    "hair_cloth_hosiery_trace": 1.5,
    "nrc_infer_and_train": 1.6,
    "upscaler_rr_pass": 2.4,
    "vfx_hologram_and_ui_compose": 1.2
  },
  "memory": {
    "peak_vram_mib": 1024,
    "max_vram_regression_pct": 3.0,
    "steady_state_cpu_allocs_per_frame": 0
  },
  "sampling": {
    "warmup_frames": 120,
    "measured_frames": 600,
    "deterministic_camera_seed": 42
  }
}
```

- **Fail-closed rules:**
  1. `steady_state_cpu_allocs_per_frame > 0` fails unconditionally.
  2. `tier0_soak_1000_games_ms > max_allowed` fails unconditionally before any GPU stage executes.
  3. Any `frame_ms` percentile or `peak_vram_mib` exceeding `baseline * (1 + max_regression_pct / 100)` blocks merge until either optimized back inside budget or explicitly re-baselined with engineering justification and a matching hardware-tier tag.

---

## 4. Formal Verification Touchpoints

High-leverage pure-Rust simulation, memory-management, and render-graph subsystems map cleanly to Elysian Fields' verification toolkit so concurrency races, buffer overruns, NaN propagation, and optical math regressions are caught mathematically instead of by late visual hunting:

| Tool | Target Domain in Rendering & Simulation | Concrete Invariants Verified |
| --- | --- | --- |
| **Loom (`0.7`)** | Weak-memory concurrency & lock-free handoffs | Render-thread / sim-thread `120 Hz` XPBD double-buffer swap, async texture/NTC streaming queues, timestamp query readback ring, and `bevy_replicon` packet staging queues — zero lost wakes, torn reads, or deadlocks across all atomic orderings |
| **Verus** | Unbounded `forall N` inductive invariants | Render-graph topological acyclicity & transient resource lifetime non-overlap across arbitrary pass counts; BLAS/TLAS scratch arena conservation (allocated sum `<=` arena cap); `SimulationArenaBudget` upper-bound invariants; reservoir ping-pong parity separation |
| **Kani (`0.68.0`, zero `kani::assume`)** | Bounded bit-exact Rust safety | Zero-panic / zero-overflow offset math in ring buffers, NTC tile headers, and timestamp query indices; zero-NaN / finite clamping in octahedral tangent encoding, demodulation epsilon guards, and XPBD constraint projections; bounded Beer–Lambert hosiery transmittance range `T ∈ [0, 1]` |
| **Lean 4 (`4.35.0`)** | Mathematical & optical proofs | Beer–Lambert strain-coupled transmittance monotonicity ($\partial T / \partial \lambda_{\text{area}} \ge 0$, $\partial T / \partial \cos\theta_v \ge 0$); analytical `fwidth` / ray-differential fishnet band-limiting Nyquist energy bounds; ReSTIR pairwise MIS unbiasedness & Jacobian positivity conditions |
| **Miri** (`-Zmiri-tree-borrows -Zmiri-strict-provenance`, **leak detection ON**) | Pure-Rust UB, aliasing & leak checking | Zero undefined behavior, strict pointer provenance, and zero leaked allocations across `ef-cloth-hair-sim`, render-graph lifetime planners, frame-arena allocators, and offline guide-buffer packers |

- **Scope separation:** Formal harnesses target pure-Rust kernels and CPU-side graph/arena/math planners (compilable at Tier 0 with zero GPU driver mocks). GPU shader parity is continuously checked against the verified CPU reference implementations via golden numerical tolerance tests and Tier 1/2/4 demodulation acceptance captures.

---

## 5. Primary References & Next-Milestone Frontier

### 5.1 Implemented Live-Renderer References

Live Bevy `0.20.1` integration details, `naga 30.0.2` shader cross-compile metrics, and RTX 4090 offscreen verification results live in [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md).

- **NVIDIA RTXDI 3.0 — ReSTIR PT Technical Documentation:** Unified DI/GI/PT reservoir layout, hybrid shift mapping, and stochastic decorrelation guidance for neural ray reconstruction — [`https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md`](https://github.com/NVIDIA-RTX/RTXDI/blob/main/Doc/RestirPT.md).
- **Daqi Lin, Markus Kettunen, and Chris Wyman (I3D 2026):** *"ReSTIR PT Enhanced: Algorithmic Advances for Faster and More Robust ReSTIR Path Tracing"* — footprint-based reconnection criteria with stochastic jitter, symmetric reciprocal neighbor pairing, and duplication-map decorrelation — [`https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/`](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/).

### 5.2 Frontier Rendering Research Tracks

Candidate research tracks scoped for upcoming renderer milestones beyond the current `EfRenderGraph` and `ef-shader-lab` baseline:

- **NVIDIA Toronto AI — *DiffusionRenderer*:** Inverse/forward video diffusion models bridging PBR G-buffer decomposition and neural relighting for offline cinematics, card-art look-dev, and synthetic validation references — [`https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/`](https://research.nvidia.com/labs/toronto-ai/DiffusionRenderer/).
- **NVlabs — *DVSM* (`TTB-DVSM`):** `O(1)` render-time fast-weight MLP view synthesis enabling rapid dynamic hologram and stage-backdrop novel-view previews without unbounded per-frame Gaussian or ray-march scaling — [`https://github.com/NVlabs/DVSM`](https://github.com/NVlabs/DVSM).
- **NVIDIA Real-Time Rendering Research Portfolio:** Next-generation primitives and shading tracks covering **Linear Swept Spheres (LSS)** for hardware-accelerated hair/fur strand traversal, **cooperative-vector neural shading / `8DNA`** for compact fused cloth/hosiery BRDF and material MLPs, and **Multi-Layer Reservoir Splatting** for low-noise semi-transparent hair, lace, and holographic VFX compositing — [`https://research.nvidia.com/research-area/real-time-rendering`](https://research.nvidia.com/research-area/real-time-rendering).
