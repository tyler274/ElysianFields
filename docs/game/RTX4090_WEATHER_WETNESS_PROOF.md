# RTX 4090 Weather Wetness and Rivulets GPU Proof

Live `wgpu 30.0.2` offscreen graphics proof for Scene 13 (`weather_wetness_rivulets`)
in [`ef-gpu-offscreen`](../../crates/ef-gpu-offscreen/src/lib.rs), executing
[`bevy-wesl-wetness`](../../crates/bevy-wesl-wetness/src/lib.rs)
(`character_wetness_rivulets.wesl` and `wet_ground_puddles.wesl`) compiled through
`ef_shader_lab::wesl_pipeline` and validated with `naga 30.0.2` across four
compile-time permutations.

Related documents:

- [RTX4090_HAIR_MARSCHNER_PROOF.md](RTX4090_HAIR_MARSCHNER_PROOF.md)
- [RTX4090_GEMSTONE_INTAGLIO_KINETIC_PROOFS.md](RTX4090_GEMSTONE_INTAGLIO_KINETIC_PROOFS.md)
- [RTX_4090_WESL_HOSIERY_ABYSSAL_GPU_PROOF.md](RTX_4090_WESL_HOSIERY_ABYSSAL_GPU_PROOF.md)

---

## 1. Test Hardware and Runtime Environment

| Field | Recorded Value |
| --- | --- |
| Adapter | `NVIDIA GeForce RTX 4090` |
| Backend Kind | `live_hardware_gpu` (Vulkan) |
| Driver Fingerprint | `linux:vulkan_ray_query:vendor_0x10de:NVIDIA 620.85.02` |
| Graphics API | `wgpu 30.0.2` (core features, empty `required_features`) |
| Shader Toolchain | `ef_shader_lab::wesl_pipeline` + `naga 30.0.2` (`WGSL`, `SPIR-V`, `MSL`) |
| Arena Leak Verifier | `ef-gpu-arena-verifier` (`GpuArenaAllocator`, `StagingUploadRing`) |
| Safety Attribute | `#![forbid(unsafe_code)]` across `ef-gpu-offscreen` |
| Capture Resolution | `512x512` (`Rgba16Float` HDR + `Depth32Float`, `Rgba8Unorm` LDR + `Depth32Float`) |
| Torso / Bust Mesh | `3705` vertices (`60`-byte stride), `21504` indices (`64x56` parametric torso/bust) |
| Ground Cobblestone Mesh | `1089` vertices (`40`-byte stride), `6144` indices (`32x32` cobblestone plane) |
| CI Fallback | Deterministic pure-Rust CPU fallback using `bevy_wesl_wetness::cpu_ref` |

---

## 2. Scene 13: Dynamic Weather Wetness Proof (`weather_wetness_rivulets`)

Source module:
[`crates/ef-gpu-offscreen/src/scene13_wetness.rs`](../../crates/ef-gpu-offscreen/src/scene13_wetness.rs)

Compiles and validates four permutations spanning two WESL modules, packs
`WetnessMaterialUniforms` (`256` bytes) and `PuddleUniforms` (`160` bytes) in
little-endian layout bound at `@group(0) @binding(0)`, and executes eight
offscreen render + readback passes:

1. `skin_dry` (`character_skin_hdr`, `DrySkin`, `t = 0.0`, `Rgba16Float`)
2. `skin_wet_t0` (`character_skin_hdr`, `AnimeFacePreservedWetSkin`, `t = 0.0`, `Rgba16Float`)
3. `skin_wet_t1` (`character_skin_hdr`, `AnimeFacePreservedWetSkin`, `t = 0.5`, `Rgba16Float`)
4. `cloth_dry` (`character_porous_hdr`, `CrimsonLaceWet` with `global_wetness = 0.0`, `Rgba16Float`)
5. `cloth_wet` (`character_porous_hdr`, `CrimsonLaceWet` with `global_wetness = 0.84`, `Rgba16Float`)
6. `puddle_t0` (`ground_puddles_ripples_hdr`, `WetCobblestonePuddle`, `t = 0.0`, `Rgba16Float`)
7. `puddle_t1` (`ground_puddles_ripples_hdr`, `WetCobblestonePuddle`, `t = 0.6`, `Rgba16Float`)
8. `hybrid_ldr` (`character_hybrid_ldr`, `AnimeFacePreservedWetSkin` + neckline garment blend, hot lightning-flash key `light_intensity = 14.0`, `hdr_exposure = 1.60`, `Rgba8Unorm`)

### Shader Compilation and Output Sizes

| Permutation | WESL Module | WGSL Bytes | SPIR-V Words | MSL Bytes | Target Format |
| --- | --- | ---: | ---: | ---: | --- |
| `character_skin_hdr` | `package::character_wetness_rivulets` | `12620` | `4199` | `16657` | `Rgba16Float` |
| `character_porous_hdr` | `package::character_wetness_rivulets` | `12147` | `3923` | `16062` | `Rgba16Float` |
| `character_hybrid_ldr` | `package::character_wetness_rivulets` | `14825` | `5052` | `20158` | `Rgba8Unorm` |
| `ground_puddles_ripples_hdr` | `package::wet_ground_puddles` | `6796` | `2707` | `11034` | `Rgba16Float` |

| Timing / Integrity Metric | Recorded Value |
| --- | --- |
| Combined WESL Compile + `naga 30.0.2` Validation Time | `22.80 ms` |
| Offscreen Render + 8 Readbacks + Audit Time | `284.12 ms` |
| NaN / Inf Pixels (all 8 passes) | `0 / 0` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (all 8 readbacks) | `0xf6f5ecba208c0b10` |
| Verdict | `PASS` |

### Dry vs Wet Skin Clearcoat and Masked Anime Face (`character_skin_hdr`)

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| Non-black rendered pixels (`skin_wet_t0`) | `102322 / 262144` | `>= 21845` |
| Upper chest/clavicle peak HDR (dry) | `1.0322` | Finite |
| Upper chest/clavicle peak HDR (wet) | `2.9648` | `> 1.25x dry` |
| Upper chest/clavicle luma stddev (dry) | `0.0613` | Finite |
| Upper chest/clavicle luma stddev (wet) | `0.0955` | `> 1.15x dry` |
| Masked anime face peak HDR (dry) | `0.9897` | Finite |
| Masked anime face peak HDR (wet, suppressed) | `0.9844` | Matte preserved |
| Masked anime face luma stddev (wet) | `0.0750` | Finite |
| Wet chest-to-face peak ratio | `3.012` | `> 1.15` |

### Gravity Rivulet Animation (`t = 0.0` vs `t = 0.5`)

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| Bust/cleavage + neckline handoff audit pixels | `56090` | `> 0` |
| Shifted pixels (`max |dRGB| > 0.005`) | `8642` (`15.41%`) | `> 2.0%` |
| Mean absolute RGB diff in rivulet zone | `0.00271` | Finite |

### Lagarde Porous Wet Cloth Darkening (`character_porous_hdr`)

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| Non-black rendered pixels (`cloth_dry` & `cloth_wet`) | `102322 / 262144` | `>= 21845` |
| Full garment mean Rec.709 luma (dry) | `0.1603` | Finite |
| Full garment mean Rec.709 luma (wet) | `0.1390` | `< dry` |
| Full garment wet-to-dry luma ratio (includes rim sheen) | `0.8670` | `< 0.92` |
| Front-facing diffuse core mean luma (dry) | `0.1572` | Finite |
| Front-facing diffuse core mean luma (wet) | `0.1181` | Finite |
| Front-facing diffuse core wet-to-dry ratio | `0.7515` | `< 0.82` |
| Mean normalized saturation (dry / wet) | `0.8821` / `0.8899` | `wet > dry` |
| Relative luminance contrast `std / mean` (dry / wet) | `0.1655` / `0.4302` | `wet > dry` |

### Animated Voronoi Puddle Ripples (`ground_puddles_ripples_hdr`, `t = 0.0` vs `t = 0.6`)

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| Non-black rendered pixels (`puddle_t0`) | `184320 / 262144` | `>= 21845` |
| Shifted pixels (`max |dRGB| > 0.005`) | `45109` (`17.21%`) | `> 2.0%` |
| Mean absolute RGB diff | `0.00413` | Finite |
| Max single-channel absolute diff | `0.4270` | Finite |

### WebGL2 LDR Clamp Under Hot Lightning Flash (`character_hybrid_ldr`)

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| Non-black rendered pixels | `102322 / 262144` | `>= 21845` |
| Hot lightning-flash key intensity / exposure | `14.00` / `1.60` | Elevated stress |
| Peak RGB channel (`Rgba8Unorm`) | `0.9804` (`250/255`) | `<= 1.0001` |
| Mean Rec.709 luminance | `0.6321` | `> 0.05` |
| Pixels saturated at raw `255` on any RGB channel | `0` | `0` |

With `ldr_shoulder = 0.98`, the hue-preserving soft-shoulder curve compresses
extreme lightning-flash specular spikes below `0.98` without clipping channels to
`255/255`.

---

## 3. Regression Summary (Scenes 1-13 on RTX 4090)

| Suite / Scene | Backend | Leaked Bytes | Verdict | Digest |
| --- | --- | ---: | --- | --- |
| Scenes 1-6 (`run_gpu_offscreen_showcase`) | `live_hardware_gpu` | `0` | `PASS` | `0xd689847161a5957b` |
| Scene 7 (`wesl_hosiery_skindentation`) | `live_hardware_gpu` | `0` | `PASS` | `0x8ccabe08d95aeb4e` |
| Scene 8 (`wesl_abyssal_void_parallax`) | `live_hardware_gpu` | `0` | `PASS` | `0x20aee2d1665637b5` |
| Scene 9 (`gemstone_dispersion`) | `live_hardware_gpu` | `0` | `PASS` | `0x34999cdadd8de8a7` |
| Scene 10 (`reverse_intaglio_parallax`) | `live_hardware_gpu` | `0` | `PASS` | `0xccaa8a2fdf6bfa0a` |
| Scene 11 (`kinetic_ui_shaders`) | `live_hardware_gpu` | `0` | `PASS` | `0x10000085f1e588c9` |
| Scene 12 (`any_hair_marschner`) | `live_hardware_gpu` | `0` | `PASS` | `0xf3161bcae386270d` |
| Scene 13 (`weather_wetness_rivulets`) | `live_hardware_gpu` | `0` | `PASS` | `0xf6f5ecba208c0b10` |

Deterministic pure-Rust CPU fallbacks for Scenes 7, 8, 9, 10, 11, 12, and 13 also passed.

---

## 4. Offline Verification

```bash
export CARGO_BUILD_JOBS=2
export LD_LIBRARY_PATH="/run/opengl-driver/lib:${LD_LIBRARY_PATH:-}"

cargo fmt -p ef-gpu-offscreen -- --check
cargo metadata --offline --locked --format-version 1 > /dev/null
cargo clippy --offline -j 2 -p ef-gpu-offscreen --all-targets -- -D warnings
cargo test --offline -j 2 -p ef-gpu-offscreen -- --nocapture
python3 scripts/check_wall.py
```

Result: **27 passed, 0 failed, 0 ignored** (`2.81s`), `check_wall.py` clean (`2282` files, `0` violations), `Cargo.lock` `+1` internal dependency line (`bevy-wesl-wetness`), zero external crate churn.
