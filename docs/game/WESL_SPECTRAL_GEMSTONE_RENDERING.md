# Bevy 0.20.1 WESL Spectral Gemstone Raytracer

`crates/bevy-wesl-gemstone` is a standalone, upstreamable (`MIT OR Apache-2.0`),
`#![forbid(unsafe_code)]`, `wasm32`-clean Bevy `0.20.1` shader crate with zero
proprietary IP and zero new external dependencies.

## 1. Module Overview

| File | Responsibility |
| --- | --- |
| `shaders/gemstone_spectral_rt.wesl` | Native WESL vertex + fragment shader implementing analytical convex half-space polyhedron intersection, optional concave cylindrical mandrels, stratified Cauchy spectral raytracing, Fresnel/TIR, Beer-Lambert pleochroism, and WebGL2 LDR tone clamping |
| `src/uniforms.rs` | `GemstonePlaneUniforms` (2480 B ABI with `[[f32; 4]; 128]` planes and 8 concave cylindrical mandrels), `GemstoneUniformConfig`, `ConcaveMandrelDescriptor`, validation, and LE serialization |
| `src/presets.rs` | Eight physically grounded mineral presets (`Diamond`, `Ruby`, `Sapphire`, `Emerald`, `Quartz`, `Zircon`, `Tanzanite`, `Moissanite`) |
| `src/cpu_ref.rs` | Deterministic CPU reference math matching WGSL Cauchy, Fresnel, TIR, CIE 1931 XYZ -> linear sRGB, Beer-Lambert absorption, pleochroism, convex/mandrel intersection, and hue-preserving LDR clamp |
| `src/plugin.rs` | Headless-safe `BevyGemstonePlugin`, `GemstoneMaterialDescriptor`, `GemstoneDescriptorRegistered`, and `GemstoneShaderRegistry` |
| `src/lib.rs` | `GemstoneFeatureFlags`, `GemstonePermutation`, `compile_gemstone_wesl`, and `validate_all_gemstone_permutations` via `ef-shader-lab` / `naga 30.0.2` |

## 2. Shader Permutations (`GemstonePermutation`)

| Permutation | Spectral Bands | Default Bounces | Concave Mandrels | Pleochroism | Output Clamp |
| --- | ---: | ---: | --- | --- | --- |
| `DesktopHdr` | 6 | 12 | Off | Off | Unclamped HDR |
| `Webgl2Ldr` | 3 | 6 | Off | Off | Hue-preserving `<= 1.0` |
| `ConcaveMandrel` | 6 | 12 | On | Off | Unclamped HDR |
| `Pleochroic` | 6 | 12 | Off | On | Unclamped HDR |
| `DesktopFull` | 6 | 12 | On | On | Unclamped HDR |
| `Webgl2Full` | 3 | 6 | On | On | Hue-preserving `<= 1.0` |

## 3. Optical Pipeline

1. **Analytical Convex Polyhedron Intersection**:
   Tests up to `128` outward half-space planes (`dot(n, p) <= d`) per ray segment
   to determine exact entry/exit distances and facet normals without BVH buffers.
2. **Concave Cylindrical Mandrels (`@if(CONCAVE_MANDREL)`)**:
   Subtracts up to `8` capped cylindrical mandrels during internal exit marching,
   bending internal rays off concave curved surfaces.
3. **Stratified Spectral Dispersion**:
   Samples `6` (Desktop) or `3` (WebGL2) uniform strata across `430..680 nm`,
   evaluating Cauchy refractive index `n(lambda) = b0 + b1 / (lambda_um * lambda_um)`
   and accumulating CIE 1931 tristimulus weights via analytic piecewise-Gaussian
   matching functions into D65 linear sRGB.
4. **Fresnel & Total Internal Reflection**:
   Computes exact unpolarized s+p average dielectric Fresnel reflectance (with a
   configurable Schlick dielectric fast path defaulting on under `WEBGL2_LDR`),
   tracing iterative internal bounces up to `12` (Desktop) or `6` (WebGL2).
5. **Beer-Lambert Absorption & c-Axis Pleochroism (`@if(PLEOCHROIC)`)**:
   Attenuates throughput exponentially per internal segment length and blends
   ordinary vs extraordinary RGB absorption vectors along `|dot(rd, c_axis)|^2`.
6. **WebGL2 LDR-Safe Tone Clamp (`@if(WEBGL2_LDR)`)**:
   Scales RGB uniformly when the peak exceeds `ldr_clamp` (`<= 1.0`), preventing
   channel-clipping hue collapse on LDR render targets.

## 4. Uniform ABI Contract (`GemstonePlaneUniforms`, 2480 Bytes)

| Slot Range | WGSL Field | Rust Field | Bytes |
| --- | --- | --- | ---: |
| `0..64` | `view_proj` | `[[f32; 4]; 4]` | 64 |
| `64..80` | `camera_pos_exposure` | `[f32; 4]` | 16 |
| `80..96` | `counts_and_bounces` | `[u32; 4]` | 16 |
| `96..112` | `dispersion_and_clamp` | `[f32; 4]` | 16 |
| `112..128` | `absorption_rgb_scale` | `[f32; 4]` | 16 |
| `128..144` | `pleochroic_rgb_strength` | `[f32; 4]` | 16 |
| `144..160` | `c_axis_and_roughness` | `[f32; 4]` | 16 |
| `160..176` | `sun_dir_and_intensity` | `[f32; 4]` | 16 |
| `176..2224` | `planes` | `[[f32; 4]; 128]` | 2048 |
| `2224..2352` | `mandrel_axes` | `[[f32; 4]; 8]` | 128 |
| `2352..2480` | `mandrel_origins` | `[[f32; 4]; 8]` | 128 |

Because the uniform layout uses plain `[[f32; 4]; 128]` half-space arrays,
external geometry crates can upload facet cuts directly without introducing a
circular dependency on this shader crate.

## 5. Offline Verification

Run inside the repository Nix development shell with `CARGO_BUILD_JOBS=2`:

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p bevy-wesl-gemstone -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p bevy-wesl-gemstone --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p bevy-wesl-gemstone
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p bevy-wesl-gemstone
python3 scripts/check_wall.py
```
