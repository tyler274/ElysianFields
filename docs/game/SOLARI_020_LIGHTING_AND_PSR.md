# Elysian Fields Solari `0.20` Lighting, PSR & Adaptive Sampling Specification

Authoritative architecture specification detailing how **Elysian Fields** adopts upstream **Bevy `0.20.1` (`bevy_light` / `bevy_solari`)** real-time ray tracing without duplicating built-in kernels, layered with G32 policy, expanded Primary Surface Replacement (PSR), hierarchical `EnvironmentMapLight` CDF next-event estimation (NEE), and Variable-Rate Path Tracing (VRPT) extensions.

Primary reference: **JMS55**, *"Realtime Raytracing in Bevy 0.20 (Solari)"* (September 18, 2026) — [`https://jms55.github.io/posts/2026-09-18-solari-bevy-0-20/`](https://jms55.github.io/posts/2026-09-18-solari-bevy-0-20/).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md) · [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md).

---

## 1. Upstream Bevy `0.20.1` Built-In vs. Elysian Fields G32 Extension Ownership

Elysian Fields enforces a strict **reuse-before-extension** boundary: `ef-solari-lighting` imports upstream `bevy::light` types directly (`features = ["bevy_light"]`) and specifies contracts against `bevy_solari` `0.20.1` passes rather than re-implementing them. Only capabilities upstream Solari `0.20.1` omits—or policies required for determinism, formal arena safety, HSR planar skyboxes, holographic card foils, and sheer/fishnet hosiery—live in G32 extension modules and portable WGSL compute kernels (`Capabilities::empty()`).

| Capability / Subsystem | Upstream Bevy `0.20.1` Built-In (`bevy_light` / `bevy_solari`) | Elysian Fields G32 Extension | Reuse / Boundary Rule |
| --- | --- | --- | --- |
| **Scene Light & Atmosphere Primitives** | `Atmosphere`, `EnvironmentMapLight`, `DirectionalLight`, `PointLight`, `SpotLight`, `RectLight` | Arena lighting presets (`HertaSpaceStation`, `JariloVI`, `XianzhouLuofu`, `Penacony`) constructing real upstream `bevy::light` descriptors (`envmap_cdf.rs`) | Direct import; zero mirror structs for upstream light components |
| **Dual-TLAS Temporal MIS** | Dual-TLAS (`current` + `previous` frame TLAS) temporal multiple-importance-sampling visibility kernel | `ef-gpu-arena-verifier::GpuArenaAllocator` (`GpuArenaKind::TlasInstances`) double-buffer capacity, swap/retire, and zero-leak lifecycle audit (`dual_tlas.rs`) | Reuse upstream kernel; G32 enforces bounded VRAM and handle safety |
| **GPU Instance Setup & Sparse Buffers** | GPU-driven `setup_tlas_instances` compute pass and `AtomicSparseBufferVec` | Explicit pass-hook descriptor and `ef-virtual-geometry::SkinnedMeshletAssembly` animated-mesh visibility/priority bridge | Reuse upstream pass; do **not** author duplicate `setup_tlas_instances` WGSL |
| **Core Reservoir Representation** | 48-byte `UnifiedReservoir` used by upstream `bevy_solari` passes | Separate 64-byte `UnifiedPathReservoir` (`restir_di_gi.wgsl`) for RTXDI 3.0 / *ReSTIR PT Enhanced* path-resampling fallback and research parity | Explicitly distinct layouts; G32 does not re-implement the 48 B upstream reservoir |
| **ReSTIR Default & Denoiser Policy** | ReSTIR disabled by default when paired with DLSS-RR v4.5 | `SolariRestirPolicy` (`OffWithDlssRr45`, `UnifiedOptIn`, `DisabledMobileWebGpu`) mapping `PlatformRenderTarget` tiers and banning spatial radius halving (`policy.rs`) | Policy gate wraps upstream default; fails closed on forbidden reuse settings |
| **Dielectric Specular Lobe Boost** | Smooth dielectric specular boost formula raising low-roughness specular sampling probability | Deterministic host validator and PSR packer enforcing `max(energy_prob, mix(0.5, energy_prob, perceptual_roughness))` across host & portable WGSL | Exact formula parity verified across CPU tests and `naga 30.0.2` shaders |
| **Primary Surface Replacement (PSR)** | Expanded PSR for standard opaque **metals** and **dielectrics** | Extended PSR guide-buffer contract and lobe routing for **thin-film holographic card foils** and **alpha-masked / transmissive / refractive sheer & fishnet hosiery** (`psr_materials.rs`, `hosiery_transmission_psr.wgsl`) | Extends upstream PSR guide packing to next-frontier materials |
| **Environment / Skybox NEE** | Standard environment lookup and sun/sky sampling | Hierarchical 2D CDF importance-sampling NEE over `EnvironmentMapLight` / procedural `Atmosphere` (`envmap_cdf.rs`, `envmap_cdf_nee.wgsl`) with solid-angle Jacobian PDF guard and exact sum normalization | Complementary compute pass feeding upstream lighting pipeline |
| **Adaptive Ray Allocation & Many-Light DI** | Fixed/uniform per-pixel sample budget | Variable-Rate Path Tracing (VRPT) per-tile ray budgeter + MegaLights/light-cluster DI guidance (`vrpt_clusters.rs`, `vrpt_light_cluster_guide.wgsl`) conserving exact per-frame ray totals | Complementary guidance pass over `SkinnedMeshletAssembly` clusters |

> **Portability & Isolation Contract:** Every G32 crate listed above keeps `#![forbid(unsafe_code)]`, remains `wasm32-unknown-unknown`-clean, and carries zero `bevy_render` or `wgpu` dependencies in Tier 0 pure-Rust logic. All 3 G32 WGSL extension shaders (`envmap_cdf_nee.wgsl`, `hosiery_transmission_psr.wgsl`, `vrpt_light_cluster_guide.wgsl`) compile under `naga 30.0.2` with `ValidationFlags::all()` and `Capabilities::empty()` (zero hardware-only `enable` pragmas) targeting WGSL, SPIR-V 1.0, and MSL 2.1.

---

## 2. DLSS-RR v4.5 vs. ReSTIR Tradeoff Analysis

In Bevy `0.20`, JMS55's Solari rewrite observed a counter-intuitive interaction between **Unified ReSTIR** and learned spatiotemporal denoisers (**DLSS-RR v4.5**): lowering raw per-pixel Monte Carlo variance via aggressive spatiotemporal resampling does **not** automatically improve final reconstructed image quality.

### 2.1 Why Unified ReSTIR Is Opt-In (`OffWithDlssRr45`) Rather Than Default

| Criterion | Direct Path Tracing / NEE + DLSS-RR v4.5 (`OffWithDlssRr45`, **Default**) | Unified ReSTIR Enabled (`UnifiedOptIn`) | Mobile / WebGPU (`DisabledMobileWebGpu`) |
| --- | --- | --- | --- |
| **Error Spatial Structure** | Statistically independent per-pixel residual noise — ideal input for DLSS-RR v4.5's learned spatial/temporal reconstruction kernels | Strong spatial/temporal sample correlation — neighboring pixels share identical light/path picks | No hardware ReSTIR / DLSS-RR; uses direct PBR, baked *DiffusionRenderer* relit maps, and half-res GI |
| **Motion & Disocclusion Artifacts** | Clean temporal responsiveness; no frozen "boiling patch" islands | Elevated ghosting, swimming clumps, and delayed lighting transitions unless heavily decorrelated | Screen-space / analytic fallback (`fwidth` fishnet SDF, simplified sheen) |
| **Many-Light Scaling** | Well-served by hierarchical `EnvironmentMapLight` CDF NEE + MegaLights cluster DI guidance up to moderate dynamic light counts | Excels in **heavy many-light scenes** (hundreds of overlapping Penacony neon/emissive emitters) or non-DLSS-RR denoisers (FSR 4, XeSS 2, SVGF/NRD) | Capped light-cluster list per tile within thermal/VRAM budget |
| **Active Platform Target** | `PlatformRenderTarget::DesktopHardwareRt` with DLSS-RR v4.5 | `DesktopHardwareRt` non-DLSS-RR fallback or explicit heavy-light override | `PlatformRenderTarget::MobileHybridRt`, `PlatformRenderTarget::BrowserWebGpuPbr` |

*Companion note:* When the legacy/research `ef-bevy-renderer` RTXDI 3.0 path (`EfRestirDiGiNode`, 64-byte `UnifiedPathReservoir`) runs alongside `ActiveUpscalerKind::DlssSrRr`, `DecorrelationConfig::for_upscaler` automatically activates Bernoulli decorrelation (`decorrelation_factor = 0.35`, `duplication_map_enabled = true`) as documented in [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md). On the upstream Bevy `0.20.1` Solari path, `OffWithDlssRr45` eliminates that correlation overhead altogether by default.

### 2.2 Hard Ban on Spatial Radius Halving

`SolariRestirPolicy` enforces **`allow_spatial_radius_halving = false`** as an unbypassable policy invariant:

- Progressively halving the spatial reuse radius across iterations or successive frames traps neighboring pixels inside shrinking, mutually reinforcing sample neighborhoods.
- Under neural ray reconstruction (DLSS-RR v4.5) and open spatiotemporal denoisers (SVGF/NRD), those correlated islands collapse into **low-frequency blotches, haloing, and ringing** that the denoiser mistakes for true lighting features rather than noise.
- Any configuration attempting to set `allow_spatial_radius_halving = true` fails closed at policy validation time.

### 2.3 Primary-Vertex Roughness Cutoff

A surface hit at the primary camera vertex routes through PSR / specular-reflection tracking only while its perceptual roughness remains below the configured primary-vertex roughness gate:

- **Smooth / glossy primary hits** (`perceptual_roughness <= primary_roughness_cutoff`): eligible for specular PSR replacement and low-variance reflection tracking so sharp foil glints and mirror-smooth dielectrics retain crisp motion-compensated edges instead of blurring into diffuse history.
- **Rough primary hits** (`perceptual_roughness > primary_roughness_cutoff`): keep the primary vertex directly without paying extra specular trace depth, letting NEE + VRPT diffuse/indirect lobes converge cleanly under DLSS-RR v4.5.

### 2.4 Smooth Dielectric Specular Lobe Boost Formula

For dielectric surfaces (tabletop lacquer, glass domes, varnished wood, card clear-coats, nylon filament micro-sheen), base Fresnel reflectance at normal incidence is low (`F0 ≈ 0.04`). Pure energy-proportional lobe selection assigns nearly all primary/secondary rays to the diffuse lobe, starving specular reflections and producing severe high-variance fireflies on smooth clear-coats.

Following Solari `0.20`, both `ef-solari-lighting` (`policy.rs`) and `hosiery_transmission_psr.wgsl` compute the specular lobe sampling probability as:

```text
p_spec = max(energy_prob, mix(0.5, energy_prob, perceptual_roughness))
```

where:
- `energy_prob = spec_lum / (spec_lum + diff_lum)` (failing closed to `0.5` or `0.0` guarded against zero/non-finite denominators).
- `mix(a, b, t) = a * (1.0 - t) + b * t` with `perceptual_roughness` clamped to `[0.0, 1.0]`.

**Boundary behavior:**
- At **`perceptual_roughness = 0.0`** (mirror-smooth dielectric): `mix(0.5, energy_prob, 0.0) = 0.5`, guaranteeing **at least 50% specular sampling probability** regardless of how dim `F0` is relative to diffuse albedo.
- At **`perceptual_roughness = 1.0`** (fully rough Lambertian-like surface): `mix(0.5, energy_prob, 1.0) = energy_prob`, collapsing smoothly back to unbiased energy-proportional importance sampling with zero wasted specular rays.
- Because the boost affects only the **sampling PDF** (never the BRDF evaluation), the estimator remains **unbiased** when divided by `p_spec` and `1.0 - p_spec` respectively.

---

## 3. Expanded PSR Guide-Buffer Contract & Next-Frontier Material Rules

Upstream Solari `0.20.1` expands PSR beyond mirror conductors to cover both **metals** and **dielectrics**. Elysian Fields' G32 extension (`psr_materials.rs` + `hosiery_transmission_psr.wgsl`) formalizes the guide-buffer packing contract and extends ray-routing rules to the two hero material families Solari `0.20` marks as the next parity frontier: **thin-film holographic card foils** and **alpha-masked / transmissive / refractive sheer & fishnet hosiery**.

### 3.1 PSR Guide-Buffer Contract

| Guide Channel | Encoding / Domain | Purpose for DLSS-RR v4.5 & SVGF/NRD | Special Handling on G32 Frontier Materials |
| --- | --- | --- | --- |
| **Primary / Replaced Depth** | Linear view-space depth (`>= 0`, finite) | Temporal reprojection & disocclusion detection | Uses **virtual reflected depth** for opaque mirrors/metals; retains **surface depth** on alpha-cutout fishnet cords while routing open apertures to underlying skin depth |
| **Regular Non-Specular Motion Vectors** | Screen-space `(dx, dy)` in NDC/pixels | Separates true geometric motion from parallax-shifted specular highlights | Strictly non-specular motion vectors for base skin/card substrates; avoids smearing holographic rainbow shifts as fake geometry velocity |
| **Material Mask (`roughness`, `metallic`, `transmission`)** | Packed normalized channels in `[0, 1]` | Drives denoiser edge-stopping weights and lobe-specific temporal clamps | Encodes metallic flag (foils/trim), strain-coupled `transmission` (`exp(-σ L)` for sheer nylon), and cutout mask flag for fishnet apertures |
| **Thin-Film IOR & Thickness** | Finite `ior >= 1.0`, optical thickness (nm) | Guides iridescent phase-shift classification and Fresnel boosting | Active on holographic card foils (diffraction / interference films) and dielectric clear-coats; `1.0` / disabled on matte opaque surfaces |

### 3.2 Material-Class Ray-Routing Matrix

| Material Class | Ownership | PSR Eligibility | Dominant Lobe & Sampling Rule | Transmission / Alpha / Refraction Behavior |
| --- | --- | --- | --- | --- |
| **Opaque Metals** (brushed gold trim, armor inlays, brass card frames) | Upstream Solari `0.20.1` | Yes (below `primary_roughness_cutoff`) | Conductive Fresnel specular; tracks virtual reflection vertex and normal | Opaque; zero transmission; standard energy-proportional GGX |
| **Opaque Dielectrics** (tabletop matte felt, painted wood, lacquered stone) | Upstream Solari `0.20.1` | Yes (smooth clear-coats below cutoff) | Diffuse + GGX specular with **dielectric specular boost** `max(energy_prob, mix(0.5, energy_prob, perceptual_roughness))` | Opaque; zero refraction; non-specular motion vectors written at primary hit |
| **Holographic Card Foils** (thin-film diffraction, etched/rainbow borders, card clear-coats) | G32 Extension (`psr_materials.rs`, `hosiery_transmission_psr.wgsl`) | Yes — thin-film flagged in guide buffer | Thin-film interference IOR modulation + dielectric specular boost; pairs with `TTB-DVSM` `O(1)` diorama interiors (`kv_cache_bytes == 0`) | Single-surface coated film; prevents fake parallax velocity in regular motion vectors so DLSS-RR preserves crisp foil shimmer |
| **Sheer & Matte Hosiery** (`Denier5UltraSheer`, `Denier15SheerSilk`, `Denier40SemiOpaque`, `Denier80MatteTights` from `ef_cloth_hair_sim::HosieryPreset`) | G32 Extension (`psr_materials.rs`, `hosiery_transmission_psr.wgsl`) | Conditional — anisotropic sheen lobe uses boosted dielectric probability; skin below preserved via layered depth | Strain-coupled Beer-Lambert transmittance `T = exp(-σ * L_0 / (stretch * max(cos θ, ε)))` + microcylinder anisotropic sheen | **Transmissive / refractive** continuation ray attenuating background skin irradiance; multi-layer separation prevents skin/nylon bleed (see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)) |
| **Alpha-Masked Fishnet & Lace Hosiery** (`FishnetFine`, `FishnetWide`, `LaceGarterTrim` from `ef_cloth_hair_sim::HosieryPreset`) | G32 Extension (`psr_materials.rs`, `hosiery_transmission_psr.wgsl`) | Split per aperture — cord hits shade with dielectric boost; open apertures skip straight to underlying skin | Band-limited `fwidth`-filtered diamond/scalloped SDF cutout + knot skin-bulge normal offset; hero close-ups pair with analytic LSS cords (`lss_hair_intersect.wgsl`) | **Alpha-masked pass-through** (no stochastic shadow speckle on sub-pixel mesh); preserves crisp anti-moiré silhouette at distance |

---

## 4. Architecture Flowcharts

### 4.1 Dual-TLAS + Adaptive ReSTIR / VRPT + PSR + DLSS-RR v4.5 Frame Graph

```mermaid
flowchart TB
    subgraph Inputs["Upstream Bevy 0.20.1 Scene & G32 Geometry Bridges"]
        LIGHTS["bevy::light Primitives\nAtmosphere, EnvironmentMapLight,\nDirectional / Point / Spot / RectLight"]
        VGEOM["ef-virtual-geometry\nSkinnedMeshletAssembly\n(Bone Envelopes & Cluster Visibility)"]
        HOSIERY["ef-cloth-hair-sim (120 Hz)\nHosieryPreset & F_2d Strain\n+ Holographic Foil Params"]
    end

    subgraph Tlas["Dual-TLAS Lifecycle & Audit"]
        SETUP["Upstream setup_tlas_instances\n+ AtomicSparseBufferVec\n(Current + Previous Frame TLAS)"]
        AUDIT["ef-gpu-arena-verifier\nGpuArenaKind::TlasInstances\nSwap / Retire / Zero-Leak Audit"]
    end

    subgraph Policy["G32 Sampling Policy & Adaptive Guidance"]
        POL["SolariRestirPolicy\nOffWithDlssRr45 (Default)\nUnifiedOptIn | DisabledMobileWebGpu\nallow_spatial_radius_halving = false"]
        VRPT["VRPT + MegaLights Cluster Guide\nvrpt_light_cluster_guide.wgsl\nBudget-Conserved rpp in [1, max_rpp]"]
        ENVMAP["Hierarchical 2D CDF NEE\nenvmap_cdf_nee.wgsl\n(Solid-Angle Jacobian PDF Guard)"]
    end

    subgraph Psr["Expanded PSR & Ray Evaluation"]
        PSR["hosiery_transmission_psr.wgsl\nMetals, Dielectrics, Foils,\nSheer / Fishnet Hosiery\nDielectric Specular Boost"]
        GUIDES["PSR Guide-Buffer Pack\nDepth | Non-Specular MV |\nRoughness/Metallic/Transmission |\nThin-Film IOR"]
        EVAL["Upstream Dual-TLAS Temporal MIS\n(48 B UnifiedReservoir when Opt-In)\nvs. Independent NEE+PT (Default)"]
    end

    subgraph Recon["Reconstruction & Fallback Composition"]
        RR["DLSS-RR v4.5 Reconstruction\n(Default Tier 1 Path)"]
        ALT["FSR 4 / XeSS 2 / Open SVGF-TAA\n(UnifiedOptIn or Mobile/WebGPU)"]
        OUT["Final Tabletop, Foil &\nCharacter Presentation"]
    end

    LIGHTS --> ENVMAP
    VGEOM --> SETUP
    VGEOM --> VRPT
    SETUP <--> AUDIT
    HOSIERY --> PSR

    POL --> EVAL
    POL --> VRPT
    SETUP --> PSR
    SETUP --> EVAL
    PSR --> GUIDES
    VRPT --> EVAL
    ENVMAP --> EVAL
    GUIDES --> RR
    EVAL --> RR
    GUIDES --> ALT
    EVAL --> ALT
    RR --> OUT
    ALT --> OUT
```

### 4.2 HSR Planetary `EnvironmentMapLight` Hierarchical 2D CDF NEE + MegaLights Cluster DI Guidance

```mermaid
flowchart LR
    subgraph Arenas["HSR Planetary Arena Presets (bevy::light)"]
        HSS["HertaSpaceStation\nOrbital Starfield + Cool Key"]
        JVI["JariloVI\nBelobog Twilight + Warm Amber"]
        XYL["XianzhouLuofu\nLantern Diffuse + Jade Fill"]
        PEN["Penacony\nHigh-Contrast Neon Sky + Rim"]
    end

    subgraph CdfBuild["Offline / Init Hierarchical 2D CDF (envmap_cdf.rs)"]
        LUM["Equirectangular Luminance\nx Solid-Angle Weight sin(theta)\nFinite Non-Negative Check"]
        COND["Per-Row Conditional CDF\nP(u | v) Normalized to 1.0"]
        MARG["Marginal Row CDF\nP(v) Normalized to 1.0\nExact Sum Check (zero NaN/Inf)"]
    end

    subgraph CdfSample["Runtime GPU NEE (envmap_cdf_nee.wgsl)"]
        BIN["Binary-Search CDF Inversion\n(u, v) = (Marginal^-1, Conditional^-1)"]
        JAC["Solid-Angle Jacobian PDF Guard\np(omega) = pdf_uv / (2*pi^2 * sin(theta))\nFail-Closed Zero on Pole/NaN"]
    end

    subgraph Mega["MegaLights / Cluster DI Guidance (vrpt_clusters.rs)"]
        CLUST["Clustered Light Grid\nPoint / Spot / RectLight Bounds\n+ SkinnedMeshletAssembly Priority"]
        VAR["Tile Variance & Material Weight\nBoost Silhouette, Foil, Hosiery Tiles"]
        BUDGET["Conserved Per-Frame Ray Budget\nClamp rpp in [1, max_rpp]\nExact Sum == Frame Ray Ceiling"]
    end

    subgraph Integrator["Unbiased Direct Illumination"]
        MIS["MIS Weighting\nEnvironment NEE vs.\nClustered Analytic DI"]
    end

    HSS --> LUM
    JVI --> LUM
    XYL --> LUM
    PEN --> LUM

    LUM --> COND --> MARG --> BIN --> JAC --> MIS
    HSS -.-> CLUST
    JVI -.-> CLUST
    XYL -.-> CLUST
    PEN -.-> CLUST
    CLUST --> VAR --> BUDGET --> MIS
```

---

## 5. Crate & Formal-Proof Mapping Table

All crates below respect `#![forbid(unsafe_code)]`, deterministic outputs, and zero external network access during offline verification. Formal proof artifacts live in `ef-gpu-arena-verifier`, [`HosieryAndRestirBounds.lean`](../../formal/lean/HosieryAndRestirBounds.lean), and [`gpu_arena_conservation.rs`](../../formal/verus/gpu_arena_conservation.rs) (governed by [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)).

| Crate | Tier / Isolation | Role in Solari `0.20` & G32 Architecture | Key Interfaces & Extension Modules | Formal Proofs & Automated Checks |
| --- | --- | --- | --- | --- |
| **`ef-solari-lighting`** | Tier 0, pure Rust + `bevy_light`, `#![forbid(unsafe_code)]`, `wasm32`-clean | Policy, Dual-TLAS audit, extended PSR material rules, HSR planetary `EnvironmentMapLight` 2D CDF NEE builder, and VRPT ray budgeter | `policy.rs` (`SolariRestirPolicy`, dielectric specular boost), `dual_tlas.rs`, `psr_materials.rs`, `envmap_cdf.rs`, `vrpt_clusters.rs`, `run_solari_lighting_showcase` | Deterministic unit tests, exact CDF sum/finite-PDF invariants, ray-budget conservation, policy fail-closed checks |
| **`ef-shader-lab`** | Tier 0, `naga 30.0.2`, `#![forbid(unsafe_code)]`, `wasm32`-clean | Portable WGSL validation, binding/ABI reflection, and `WGSL` / `SPIR-V 1.0` / `MSL 2.1` cross-compilation (`Capabilities::empty()`) | `envmap_cdf_nee.wgsl` (`cs_envmap_cdf_nee`), `hosiery_transmission_psr.wgsl` (`cs_hosiery_transmission_psr`), `vrpt_light_cluster_guide.wgsl` (`cs_vrpt_light_cluster_guide`), `restir_di_gi.wgsl`, `g32_solari_extensions` test suite | `ValidationFlags::all()` + `Capabilities::empty()` round-trip validation, distinct deterministic shader digests, binding/ABI layout checks |
| **`ef-bevy-renderer`** | Presentation (Bevy `0.20.1` `RenderApp`), `#![forbid(unsafe_code)]` | Live 6-node schedule-based `EfRenderGraph`, double-buffered extraction, upscaler bridge (`DlssSrRr`, `Fsr4`, `Xess2`, `SvgfTaaFallback`), and legacy 64 B `RestirPtEnhancedConfig` parity path | `EfBvhRefitNode`, `EfGbufferHosieryNode`, `EfRestirDiGiNode`, `EfNrcCacheNode`, `EfUpscalerCompositeNode`, `EfVfxTabletopNode`, `DecorrelationConfig::for_upscaler` | `RestirPtEnhancedConfig::validate`, `DecorrelationConfig::validate`, topological render-graph DAG validation, hardware timestamp profiler labels |
| **`ef-gpu-arena-verifier`** | Tier 0, `#![forbid(unsafe_code)]`, `wasm32`-clean | Bounded slab/ring allocators, generation-tagged handles, Dual-TLAS (`GpuArenaKind::TlasInstances`) capacity & zero-leak frame-boundary audit | `GpuArenaAllocator`, `BoundedArena`, `GpuArenaKind::TlasInstances`, `RestirReservoirRing`, `HosieryUniformBuffer`, `StagingUploadRing`, `align_up_checked`, `checked_reservoir_ring_bytes` | **7 Kani proofs**: `prove_align_up_checked_sound_and_overflow_free`, `prove_checked_reservoir_ring_bytes_overflow_free`, `prove_bounded_arena_byte_conservation_arbitrary_ops`, `prove_generation_handle_rejects_double_free_and_uaf`, `prove_transient_leak_fails_closed`, `prove_fixed_capacity_upper_bound_never_exceeded`, `prove_wrong_arena_handle_rejected` + Verus `lemma_slab_init_conserves`, `lemma_slab_alloc_conserves`, `lemma_slab_free_conserves`, `lemma_frame_ring_push_and_reset` + Lean 4 `gpu_arena_alloc_conserves`, `gpu_arena_release_conserves`, `gpu_arena_alloc_release_roundtrip` |
| **`ef-virtual-geometry`** | Tier 0, `#![forbid(unsafe_code)]`, `wasm32`-clean | Hierarchical meshlet DAG, `<= 1.0 px` SSE cuts, `64 KB` demand-paged cluster pool, and skinned meshlet envelopes bridging animated visibility into Dual-TLAS & VRPT | `SkinnedMeshletAssembly`, `SkinnedClusterAssembly`, `BoneEnvelope`, `MAX_BONES_PER_CLUSTER` (`32`), conservative expanded `envelope_bounds` and `conservative_cone` | Monotonic DAG error checks, FNV-1a deterministic envelope digests, bounded bone palette validation (details in [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)) |
| **`ef-neural-render-frontier`** | Tier 0, `#![forbid(unsafe_code)]`, `wasm32`-clean | Frontier contracts paired with G32 lighting: `TTB-DVSM` `O(1)` card dioramas (`kv_cache_bytes == 0`), *DiffusionRenderer* offline relighting manifests, LSS strands, `8DNA` `coop-vec` BRDF MLP, and multi-layer reservoir splatting | `BakedFastWeightMlp`, `DiffusionRelightManifest`, `LssSegment`, `CoopVecBrdfMlp`, `MultiLayerReservoirSplatConfig`, `splat_reservoir_layered` | Zero-KV-cache enforcement (`KvCacheForbidden`), finite bounded radiance checks, Lean 4 `restir_mis_sum_normalized`, `restir_mis_weight_le_scale`, `restir_mis_weight_le_total`, `restir_mis_append_sum`, `restir_reservoir_combine_conserves` |
| **`ef-cloth-hair-sim`** | Tier 0, `120 Hz` XPBD, `#![forbid(unsafe_code)]`, `wasm32`-clean | Authoritative optical presets and deformation-gradient inputs driving sheer, matte, fishnet, and lace hosiery PSR routing | `HosieryPreset` (`Denier5UltraSheer`, `Denier15SheerSilk`, `Denier40SemiOpaque`, `Denier80MatteTights`, `FishnetFine`, `FishnetWide`, `LaceGarterTrim`), `HosieryOpticalParams`, `validate_hosiery_shader` | Lean 4 Beer-Lambert proofs: `clampUnit_le_scale`, `clampUnit_idempotent`, `opticalPath_monotone_grazing`, `opticalPath_monotone_stretch`, `transmittance_le_one`, `transmittance_antitone_depth` |
| **`ef-render-viewport-plan`** | Tier 0, `#![forbid(unsafe_code)]`, `wasm32`-clean | Platform target envelopes, DAG planning, frame-time / VRAM caps, and anti-moiré mip-bias planning mapped onto `SolariRestirPolicy` | `PlatformRenderTarget` (`DesktopHardwareRt`, `MobileHybridRt`, `BrowserWebGpuPbr`), `HosieryFallbackMode`, `HosieryPassSpec`, `plan_viewport_render_graph`, `validate_pass_dag` | Energy-conservation check (`EnergyConservationViolated`), Nyquist anti-moiré floor check (`InsufficientMoireFiltering`), cycle-free DAG check, frame-time and VRAM budget audit |
