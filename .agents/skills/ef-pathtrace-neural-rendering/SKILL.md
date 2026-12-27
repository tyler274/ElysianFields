---
name: ef-pathtrace-neural-rendering
description: Guides cross-platform hardware path tracing on bevy_solari 0.20.1 with ReSTIR DI/GI/PT, the pluggable UpscalerBackend trait (DLSS SR/RR/FG, AMD FSR 3/4, Intel XeSS 2, SVGF/NRD), Online Neural Radiance Cache (NRC), Neural Texture Compression, and hair/hosiery demodulation and motion-vector hygiene. Use when editing rendering passes, shaders, upscalers, denoisers, or RT acceleration structures.
---

# Elysian Fields Path Tracing & Neural Rendering

Use this skill when building or modifying hardware ray tracing, spatiotemporal resampling, neural caching/compression, upscaling, denoising, or fine-detail material demodulation inside the Bevy 3D client.

Preserve the workspace architecture boundary: **headless domain and server crates never depend on `bevy_render`, `wgpu`, or any upscaler SDK.** All GPU pipelines live strictly in client rendering crates behind explicit compile-time features.

---

## 1. Core Path-Tracing Stack (`bevy_solari 0.20.1`)

Target unified hardware ray tracing across native desktop platforms while keeping clean lower-tier fallbacks:

- **Engine baseline:** `bevy_solari 0.20.1` paired with `Bevy 0.20.1`.
- **Hardware RT APIs:**
  - Vulkan: `VK_KHR_ray_query` / `VK_KHR_ray_tracing_pipeline`
  - Windows: DXR 1.2
  - macOS / iOS: Metal 3/4 RT cores
  - Mobile & WebGPU fallback tiers: inline ray queries + half-res temporal GI (mobile); compute-shader BVH + hybrid raster/RT fallback under `/elysianfields` (browser WebGPU).
- **Resampling pipeline:** Unified **ReSTIR DI / GI / PT**:
  - *ReSTIR DI* - Spatiotemporal reservoir resampling for dynamic direct lighting (Bitterli et al., ACM SIGGRAPH 2020).
  - *ReSTIR GI* - Diffuse/glossy indirect illumination reuse across screen and previous-frame history (Ouyang et al., HPG 2021).
  - *ReSTIR PT* - Generalized resampled importance sampling with shift mappings and pairwise MIS weights (Lin et al., ACM SIGGRAPH 2022).
- **Unbiasedness contract:** Whenever changing shift mappings, Jacobian calculations, or MIS weights, cross-check against the Lean 4 unbiasedness conditions (see `ef-formal-verification`).

### BLAS / TLAS Discipline

1. Separate **static arena geometry** (compact immutable BLAS) from **dynamic skinned/deforming assets** (card slabs, avatars, 120 Hz hair strands, cloth panels, hosiery skins).
2. Refit dynamic BLASes inside the pre-allocated scratch arena (`tlas_blas_refit` timestamp pass); trigger full rebuilds only when topology changes or bounding-box inflation crosses threshold.
3. Verify scratch/instance byte conservation and zero per-frame heap allocation (`ef-perf-memory-profiling`).

---

## 2. Pluggable `UpscalerBackend` Trait

Isolate every proprietary vendor SDK behind clean Cargo feature flags and a single typed trait boundary so core render graphs never branch on vendor names:

```rust
pub enum UpscalerMode {
    NativeAA,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
}

pub struct UpscalerInputs<'a> {
    pub color_hdr: &'a GpuImageView,
    pub depth: &'a GpuImageView,
    pub motion_vectors: &'a GpuImageView,
    pub diffuse_albedo: &'a GpuImageView,
    pub specular_albedo: &'a GpuImageView,
    pub normals_roughness: &'a GpuImageView,
    pub hit_distance: Option<&'a GpuImageView>,
    pub jitter_px: [f32; 2],
    pub frame_index: u64,
    pub reset_history: bool,
    pub mode: UpscalerMode,
}

pub trait UpscalerBackend: Send + Sync {
    fn backend_id(&self) -> UpscalerBackendId;
    fn capabilities(&self) -> UpscalerCapabilities;
    fn execute(&mut self, encoder: &mut GpuCommandEncoder, inputs: UpscalerInputs<'_>) -> Result<GpuImageView, UpscalerError>;
}
```

### Supported Feature-Gated Backends

| Feature Flag | Backend | Capabilities | Notes |
| --- | --- | --- | --- |
| `upscaler-dlss` | **NVIDIA DLSS** | Super Resolution (SR), Ray Reconstruction (RR), Frame Generation (FG) | Optional SDK isolated to adapter crate; keep demodulation guides clean |
| `upscaler-fsr` | **AMD FSR 3 / 4** | Temporal upscaling, Optical Flow Frame Gen | Cross-vendor GPU support |
| `upscaler-xess` | **Intel XeSS 2** | Temporal upscaling, optional low-latency sync & FG | DP4a fallback on non-XMX hardware |
| `upscaler-svgf` *(always-on open fallback)* | **SVGF / NRD** | Spatiotemporal Variance-Guided Filtering (Schied et al., HPG 2017) | Default open baseline; required for CI, headless validation, and unsupported GPUs |

Selection rules:
- Always compile cleanly with **no vendor SDK feature enabled** (defaulting to the open SVGF/NRD fallback).
- Query `capabilities()` at startup and fail over explicitly with a logged backend ID -- never panic or silently render corrupted buffers when a driver lacks an extension.
- Label active `backend_id` and `UpscalerMode` in every perf capture (`ef-perf-memory-profiling`).

---

## 3. Online Neural Radiance Cache (NRC) & Neural Texture Compression

### Online NRC Guardrails (Müller et al., ACM SIGGRAPH 2021)

- **Path-termination discipline:** Trace short primary/secondary bounces and query NRC once path spread/roughness exceeds the cache threshold; never query NRC on mirror-sharp specular hits, thin hair highlights, or primary fishnet strands.
- **Bounded training budget:** Cap per-frame training rays to a fixed ring buffer inside the `nrc_train` pass so frame time never spikes on rapid camera cuts.
- **Scene-cut reset:** Trigger cache learning-rate boost or soft reset on dramatic teleport cuts (e.g., Parlor Car → Duel Arena → Stage Theater transitions) to prevent stale radiance bleed.
- **Numerical safety:** Guard inference/training inputs against `NaN`/`Inf` and clamp extreme radiance fireflies consistently before gradient updates.

### Neural Texture Compression (NTC) Guardrails

- Apply NTC primarily to high-count multi-channel PBR material sets (arena stone, fabrics, wood, embossed armor, card backs).
- Keep **high-frequency analytical masks** (fishnet SDF parameters, lace alpha edges, fine card typography/rules text) **outside** lossy neural compression so edges and text stay razor sharp.
- Account for decompression scratch buffers explicitly inside the Texture & Neural Texture Pool arena budget.

---

## 4. Hair, Stockings & Fishnets Demodulation & Motion-Vector Hygiene

Temporal denoisers and neural reconstructors (DLSS-RR, FSR, XeSS, SVGF) will ghost, smear, or boil thin lattices if fed raw noisy radiance without clean guides. Enforce this contract on every character and hosiery pass:

1. **Pre-demodulate cleanly:** Output **primary diffuse albedo**, **specular albedo / Fresnel F0**, **world normal**, **effective roughness**, and **specular hit distance** separately from noisy illumination. Never bake view-dependent anisotropic sheen or high-frequency fishnet attenuation directly into the noisy radiance buffer without matching guide channels.
2. **Preserve tangent & anisotropy stability:** Feed consistent stretched yarn/hair tangent vectors to shading and keep analytical coverage smooth across subpixel boundaries (using `fwidth` / ray differentials from `ef-hair-cloth-hosiery`).
3. **Emit exact surface motion vectors:**
   - **Hair strands:** Use previous-frame vs. current-frame world vertex positions from the 120 Hz XPBD Cosserat solver -- never approximate with rigid head bone motion alone.
   - **Stockings & tights:** Emit exact skinned-surface motion vectors including pose deformation; reject history (`reset_history` / disocclusion mask) wherever tear/ladder-run masks change topology.
   - **Fishnet lattices:** Evaluate the diamond/hex SDF in **material UV / rest-space coordinates**, so surface motion vectors track the cord intersections accurately and prevent boiling or shimmering during camera pans.
4. **Separate transparent / alpha-tested layers:** Handle sheer hosiery transmission and ultra-thin foreground hair tips with dedicated transmittance/coverage buffers or reactive masks (`reactive_mask`) so temporal upscalers do not lock old background pixels behind moving legs or hair.
5. **Anti-Moiré acceptance check:** Inspect slow camera pans, close-up leg bends, and rim-lit silhouettes across **both** open SVGF and active neural upscalers (DLSS-RR / FSR / XeSS) to confirm zero crawling Moiré, zero trailing ghosts, and crisp specular highlights.

---

## 5. Checklist Before Submitting Rendering Changes

- [ ] Headless crates remain free of `bevy_render`, `wgpu`, and vendor SDK dependencies (`ef-boundaries` passes).
- [ ] Workspace builds cleanly with default features (open SVGF/NRD fallback) and any enabled vendor feature flags.
- [ ] New passes are wrapped in named GPU timestamp queries (`ef-perf-memory-profiling`).
- [ ] BLAS/TLAS, reservoir, NRC, and NTC allocations sit inside explicit bounded arenas with zero per-frame heap allocations.
- [ ] Hair, cloth, and fishnet shaders emit demodulated guides, exact motion vectors, and reactive masks without temporal boiling.
- [ ] `Tier 0` checks (`scripts/dev-check.sh --tier touched`) pass before hardware GPU capture.
