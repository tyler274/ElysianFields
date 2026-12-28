# WESL Shader Architecture (Bevy 0.20.1)

This document defines the modular Bevy `0.20.1` native `.wesl` shader suite
and its offline compilation and `naga 30.0.2` validation pipeline introduced in
`DAB-1849`. All legacy `.wgsl` files remain untouched during this additive wave
so existing tests, plugins, and goldens continue to run unchanged.

## 1. Migration Rules (Legacy WGSL Preprocessor -> Native WESL)

| Legacy Pattern | Native WESL Rule |
| --- | --- |
| `#import pkg::mod::item` | `import package::mod::{item};` (top of file, trailing semicolon) |
| `#define_import_path ...` | Removed; module path comes from file path (`package::...`) |
| `#ifdef FLAG` / `#else` / `#endif` | `@if(FLAG)` / `@elif(...)` / `@else` attached to item or block |
| `#{CONST_NAME}` | `constants::CONST_NAME` supplied by compilation options |
| `.wgsl` extension | `.wesl` extension (pure ASCII, zero legacy `#` directives) |

Hard rules enforced by `verify_wesl_syntax_hygiene`:
- All `import ...;` declarations must appear before any shader item or attribute.
- Every `import` must end with `;`.
- Zero `#import`, `#ifdef`, `#ifndef`, `#else`, `#endif`, `#define_import_path`,
  or `#{...}` tokens in `.wesl` files.
- Zero unresolved `constants::`, `@if`, `@elif`, `@else`, or `import ` tokens
  may survive lowering before `naga 30.0.2` parsing.

## 2. Module Graph

```mermaid
flowchart LR
    CM["common_math.wesl"]
    PS["pbr_sheen.wesl"]
    CF["card_foil_tabletop.wesl"]
    SW["gpu_ecs_swarm_step.wesl"]
    HO["hosiery_anisotropic.wesl"]
    HL["hologram_avatar.wesl"]

    CM --> PS
    CM --> CF
    CM --> SW
    CM --> HO
    PS --> HO
    CM --> HL
```

| Module Path | File | Role / Entry Points |
| --- | --- | --- |
| `package::common_math` | `crates/ef-shader-lab/assets/shaders/wesl/common_math.wesl` | Shared pure-math helpers (safe normalize, velocity clamp, Fresnel, GGX, iridescence, lattice distance) |
| `package::pbr_sheen` | `crates/ef-shader-lab/assets/shaders/wesl/pbr_sheen.wesl` | Microcylinder anisotropic sheen and Solari bounce gain gating |
| `package::card_foil_tabletop` | `crates/ef-shader-lab/assets/shaders/wesl/card_foil_tabletop.wesl` | Graphics (`vs_main`, `fs_main`), 144 B `CardFoilUniforms` |
| `package::gpu_ecs_swarm_step` | `crates/ef-shader-lab/assets/shaders/wesl/gpu_ecs_swarm_step.wesl` | Compute (`cs_gpu_ecs_swarm_step`), 64 B `SwarmStepUniforms`, 48 B `SwarmParticleGpu` |
| `package::hosiery_anisotropic` | `crates/ef-cloth-hair-sim/assets/shaders/hosiery_anisotropic.wesl` | Graphics (`vs_main`, `fs_main`), `HosieryUniforms` |
| `package::hologram_avatar` | `crates/ef-vfx-summon/assets/shaders/hologram_avatar.wesl` | Graphics (`vs_main`, `fs_main`), `HologramUniforms` |

Topological post-order resolution deduplicates shared imports (for example,
`package::common_math` is emitted once when compiling `package::hosiery_anisotropic`
even though both `hosiery_anisotropic` and `pbr_sheen` import it).

## 3. Feature Permutation Matrix

Three compile-time flags produce `2^3 = 8` permutations across all 4 entry
shaders (`32` full `naga 30.0.2` validations and WGSL/SPIR-V/MSL compiles):

| Flag | Off (`false`) | On (`true`) | Affected Modules |
| --- | --- | --- | --- |
| `SOLARI_LIVE` | Baseline static gain (`1.0` / `1.45` rim) | Live Solari bounce & rim boost (`constants::SOLARI_BOUNCE_GAIN`, `constants::HOLOGRAM_SOLARI_RIM_BOOST`, swarm counter bit 0) | `pbr_sheen`, `card_foil_tabletop`, `gpu_ecs_swarm_step`, `hosiery_anisotropic`, `hologram_avatar` |
| `HOSIERY_ANISO` | Lightweight isotropic sheen, zero knot-bulge offset | Full microcylinder anisotropic sheen and `constants::KNOT_BULGE_OFFSET_SCALE` | `pbr_sheen`, `hosiery_anisotropic` |
| `REDUCED_MOTION` | Full time-driven foil grating, hologram flicker/shimmer, swarm speed | Frozen foil/hologram oscillation and `constants::REDUCED_MOTION_SPEED_SCALE` | `card_foil_tabletop`, `gpu_ecs_swarm_step`, `hologram_avatar` |

Canonical `constants::...` values are defined in
`WeslCompileOptions::default_constants()` inside
`crates/ef-shader-lab/src/wesl_pipeline.rs`.

## 4. Offline Compilation & Validation Pipeline

`crates/ef-shader-lab/src/wesl_pipeline.rs` is `#![forbid(unsafe_code)]`,
`wasm32`-clean (embeds all `.wesl` sources with `include_str!`), and adds zero
external Cargo dependencies or `Cargo.lock` changes.

Pipeline stages:
1. Comment stripping (`//` and nested `/* ... */`) with line preservation.
2. Syntax hygiene validation (legacy directive ban, import ordering, semicolons).
3. Top-level `import ...;` parsing, cycle detection, and topological flattening.
4. Recursive-descent `@if` / `@elif` / `@else` evaluation (`!`, `&&`, `||`, parens).
5. `constants::NAME` substitution and imported-symbol existence checks.
6. Residual WESL token guard, followed by strict `naga 30.0.2` validation
   (`ValidationFlags::all()`, `Capabilities::empty()`) and emission to WGSL,
   SPIR-V, and MSL.

## 5. Next-Wave Full Migration Checklist

1. Port remaining `ef-shader-lab` shaders (`hosiery_fishnet_pbr`, `hosiery_fishnet_optics_ii`,
   `tabletop_card_pathtrace`, `restir_di_gi`, `nrc_online_cache`, `bvh_pathtrace_inline`,
   `xpbd_cloth_solve`, `lss_hair_strand_step`, `gpu_ecs_pingpong_compact`,
   `meshlet_cull_hiz`, `dvsm_fast_weight_eval`, `envmap_cdf_nee`, `coop_vec_hosiery_mlp`,
   `hosiery_transmission_psr`, `lss_hair_intersect`, `vrpt_light_cluster_guide`).
2. Port remaining `ef-vfx-summon` shaders (`summon_circle`, `weakness_break_flash`).
3. Switch `ShaderLabBevyPlugin` and Bevy runtime materials to load `.wesl` assets
   directly once visual parity tests confirm byte/frame equivalence.
4. Retire duplicate `.wgsl` files only after all downstream crates and golden
   harnesses pass against `.wesl`.
5. Optionally wire `wesl` crate directly when a workspace-level dependency bump
   is approved, keeping `wesl_pipeline` tests as the cross-check oracle.
