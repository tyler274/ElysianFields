# Bevy 0.20.1 WESL Hosiery, Skindentation & Abyssal Void Parallax

`crates/bevy-wesl-hosiery` is a standalone, upstreamable (`MIT OR Apache-2.0`),
`#![forbid(unsafe_code)]`, `wasm32`-clean Bevy `0.20.1` shader and
`MaterialExtension` crate with zero proprietary IP and zero external dependency
additions.

## 1. Module Overview

| File | Responsibility |
| --- | --- |
| `assets/shaders/hosiery_skindentation.wesl` | Native WESL vertex + fragment shader for sheer hosiery, fishnet/lace SDFs, tech-seam decals, snag runs, wet cloth, and SDF skindentation |
| `assets/shaders/abyssal_void_parallax.wesl` | Native WESL vertex + fragment shader for multi-layer view-raymarched interior starry-void parallax and cosmic rift dissolve |
| `src/hosiery_material.rs` | `HosieryOpticalProfile`, `SkindentationParams`, `HosieryPatternKind`, `HosieryUniforms` (224 B), `HosieryMaterialExtension`, and CPU reference evaluators |
| `src/abyssal_material.rs` | `AbyssalVoidParams`, `AbyssalVoidUniforms` (144 B), `AbyssalVoidMaterialExtension`, and CPU reference evaluators |
| `src/lib.rs` | Embedded shader constants, feature-flag permutations, `ef_shader_lab::wesl_pipeline` + `naga 30.0.2` validation wrappers, and headless-safe `BevyWeslHosieryPlugin` |

## 2. Hosiery & Skindentation Shader Architecture

Feature flags (`2^3 = 8` permutations):

- `SOLARI_LIVE`: Applies live Solari bounce gain (`constants::SOLARI_BOUNCE_GAIN`).
- `SKINDENTATION_DISPLACE`: Enables inward vertex trough and outward adjacent
  flesh bulge displacement along vertex normals in `vs_main`.
- `WET_CLOTH`: Enables monotonic diffuse darkening, specular sheen preservation,
  and wet-fiber translucency coupling.

Key shading stages:

1. **Strain-coupled Beer-Lambert transmittance (`5D..80D`)**:
   `optical_path = (rest_thickness_mm * (denier / 20.0)) / (area_stretch * cos_theta_v)`
   yielding `T = exp(-sigma * optical_path)` and `opacity = 1.0 - T`.
2. **Dual-lobe sheen + iridescence**:
   Combines a sharp anisotropic microcylinder silk/nylon highlight with a broad
   grazing microfiber velvet lobe, modulated by view-angle thin-film iridescence.
3. **Anti-moire lattice & lace SDFs**:
   Supports `SolidSheer`, `DiamondFishnet`, `HexFishnet`, and `ScallopedLace`
   with `fwidth`-filtered edges and mip-fade blending toward analytic mean
   coverage to eliminate moire aliasing at distance.
4. **Tech-seam decal & snag/run masks**:
   Longitudinal seam mask and ladder-run tear opening expand dynamically with UV
   stretch factors.
5. **Volume-preserving SDF skindentation**:
   With normalized strap coordinate `u = (v - strap_center_v) / strap_half_width`:
   - Trough (`|u| < 1.0`): `-pressure * cos^2(pi * u / 2)` (integral `-pressure`).
   - Adjacent bulge (`1.0 <= |u| < 2.2`):
     `+pressure * (bulge_ratio / 1.2) * sin^2(pi * (|u| - 1.0) / 1.2)`
     (symmetric integral `+pressure * bulge_ratio`).
   - Net signed area is exactly zero when `bulge_ratio == 1.0`.
   - Paired with edge-weighted contact AO and capillary blood-compression
     subsurface scattering shift (blanched under the strap, warmer at bulge crests).
6. **Physical calibration notes (limb sheen, joint bunching, two-zone cuffs)**:
   - Broad lengthwise cool-silver anisotropic sheen (`[0.84, 0.88, 1.0]` default
     tint) paired with steep Beer-Lambert rim darkening as `N . V -> 0`.
   - Inner-knee / joint compression bunching (`area_stretch < 1.0`) multiplies
     optical path via `eval_compression_bunching` and adds subtle transverse
     micro-wrinkle normal perturbation instead of uniformly tinting bent joints.
   - Two-zone cuff transitions pair `ScallopedLace` cuff bands (with optional
     satin accent geometry) into continuous sheer `15-20D` knit and thin
     ankle/calf compression rings.
   - `HosieryOpticalProfile::sheer_tulle_sleeve()` (`18D`) reuses the same
     sheer-mesh optics family for translucent tulle sleeves and arm panels.

## 3. Abyssal Void Parallax Shader Architecture

Feature flags (`2^2 = 4` permutations):

- `SOLARI_LIVE`: Boosts neon Fresnel rift glow and interior HDR radiance.
- `REDUCED_MOTION`: Scales nebula drift and star twinkle by
  `constants::REDUCED_MOTION_SPEED_SCALE` (`0.35`).

Key shading stages:

1. **Multi-layer tangent-space parallax (`1..=8` shells)**:
   Steps interior shells by `-(v_ts.xy / max(|v_ts.z|, 0.12)) * depth_t * parallax_depth`.
2. **Procedural Voronoi starfield & fBM nebula turbulence**:
   Pure arithmetic hash-driven cells with twinkle halos and layered nebula clouds.
3. **Unlit HDR emission**:
   Direct indigo/violet/cyan HDR output exempt from cel-shadow crushing.
4. **Noise-driven cosmic edge dissolve & neon Fresnel rift border**:
   Soft alpha transition with Fresnel-weighted glowing rift band along the edge.

## 4. Uniform ABI Contract

- `HosierySkindentationUniforms` / `HosieryUniforms`: **224 bytes**
  (`mat4x4<f32>` + 10 `vec4<f32>` slots, 16-byte aligned across WGSL/SPIR-V/MSL).
- `AbyssalVoidUniforms` / `AbyssalVoidUniforms`: **144 bytes**
  (`mat4x4<f32>` + 5 `vec4<f32>` slots, 16-byte aligned across WGSL/SPIR-V/MSL).
- Both `MaterialExtension` types bind uniforms at slot `100` to avoid colliding
  with `StandardMaterial` bindings.

## 5. Offline Verification Matrix

Run inside the repository Nix shell with `CARGO_BUILD_JOBS=2`:

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p bevy-wesl-hosiery -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p bevy-wesl-hosiery --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p bevy-wesl-hosiery
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p bevy-wesl-hosiery
```

All `12` compile-time permutations (`8` hosiery + `4` abyssal) are verified
through `ef_shader_lab::wesl_pipeline` and `naga 30.0.2` for WGSL, SPIR-V, and
MSL emission alongside deterministic CPU reference parity tests.
