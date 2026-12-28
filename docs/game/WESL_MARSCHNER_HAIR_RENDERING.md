# Bevy 0.20.1 WESL Marschner Hair Rendering

`crates/bevy-wesl-hair` is a standalone, upstreamable (`MIT OR Apache-2.0`),
`#![forbid(unsafe_code)]`, `wasm32`-clean Bevy `0.20.1` shader and
`MaterialExtension` crate with pure ASCII sources, zero proprietary IP, and
zero external dependency additions.

## 1. Module Layout

| File | Responsibility |
| --- | --- |
| `assets/shaders/hair_marschner_cards.wesl` | Native WESL vertex and fragment shader for dual-lobe Marschner / Kajiya-Kay shading (`R`, `TT`, `TRT`), anime angel ring, flow-map hair cards, volumetric strand ribbons, and WebGL2 LDR hue-preserving clamp |
| `src/uniforms.rs` | `HairOpticalConfig`, `HairParamError`, 224-byte `HairMaterialUniforms`, and `HairMaterialExtension` (`#[uniform(100)]`) |
| `src/presets.rs` | Six physically grounded hair presets (`JetBlack`, `EspressoBrown`, `PlatinumSilver`, `CrimsonAuburn`, `RosePink`, `IndigoViolet`) |
| `src/cpu_ref.rs` | Deterministic CPU parity evaluators matching the WGSL shader math |
| `src/plugin.rs` | Headless-safe `BevyWeslHairPlugin`, `HairShaderRegistry`, `HairMaterialDescriptor`, and `HairDescriptorRegistered` |
| `src/lib.rs` | Embedded shader constant, `HairFeatureFlags`, `HairPermutation` (all 8 permutations), and `ef_shader_lab` + `naga 30.0.2` validation wrappers |

## 2. Feature Flags & Permutations

Three `@if(...)` flags yield `2^3 = 8` distinct compiled permutations:

- `ANGEL_RING`: Enables tangent-shifted stylized crown highlight band with
  smooth root/tip attenuation and view wrap.
- `VOLUMETRIC_STRANDS`: Expands ribbon geometry along the side vector in
  `vs_main` and computes cylindrical ribbon normals/alpha in `fs_main`. When
  disabled, hair-card flow-map mode decodes vertex flow vectors into local
  tangents with analytic strand comb alpha.
- `WEBGL2_LDR`: Applies a hue-preserving soft shoulder clamp guaranteeing peak
  channel `<= 1.0` for WebGL2 and mobile LDR targets.

| Permutation | `ANGEL_RING` | `VOLUMETRIC_STRANDS` | `WEBGL2_LDR` |
| --- | :---: | :---: | :---: |
| `desktop_cards_hdr` | 0 | 0 | 0 |
| `desktop_strand_hdr` | 0 | 1 | 0 |
| `webgl2_cards_ldr` | 0 | 0 | 1 |
| `webgl2_strand_ldr` | 0 | 1 | 1 |
| `angel_ring_cards_hdr` | 1 | 0 | 0 |
| `angel_ring_full` | 1 | 1 | 0 |
| `angel_ring_cards_ldr` | 1 | 0 | 1 |
| `angel_ring_strand_ldr` | 1 | 1 | 1 |

## 3. Uniform ABI Contract

`HairMaterialUniforms` is exactly **224 bytes** (`mat4x4<f32>` + 10 `vec4<f32>`
slots, 16-byte aligned across WGSL, SPIR-V, and MSL), verified directly via
`naga` struct reflection in `tests/hair_wesl_tests.rs`.

## 4. Offline Verification

Run inside the repository Nix shell with `CARGO_BUILD_JOBS=2`:

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p bevy-wesl-hair -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p bevy-wesl-hair --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p bevy-wesl-hair
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p bevy-wesl-hair
python3 scripts/check_wall.py
```
