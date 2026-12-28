# RTX 4090 AnyHair Marschner/Kajiya-Kay GPU Proof

Live `wgpu 30.0.2` offscreen graphics proof for Scene 12 (`any_hair_marschner`)
in [`ef-gpu-offscreen`](../../crates/ef-gpu-offscreen/src/lib.rs), executing
[`bevy-wesl-hair`](../../crates/bevy-wesl-hair/src/lib.rs)
(`hair_marschner_cards.wesl`) compiled through `ef_shader_lab::wesl_pipeline`
and validated with `naga 30.0.2` across three compile-time permutations.

Related documents:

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
| Hair Preset | `indigo_violet` (`alpha_cutoff = 0.15`) |
| Dome Mesh | `3185` vertices (`60`-byte stride), `18432` triangle indices (`48x64` cranial dome) |
| CI Fallback | Deterministic pure-Rust CPU fallback using `bevy_wesl_hair::cpu_ref` |

---

## 2. Scene 12: Marschner/Kajiya-Kay Hair Proof (`any_hair_marschner`)

Source module:
[`crates/ef-gpu-offscreen/src/scene12_hair.rs`](../../crates/ef-gpu-offscreen/src/scene12_hair.rs)

Compiles `bevy_wesl_hair::WESL_HAIR_MARSCHNER_CARDS` (`package::hair_marschner_cards`)
across three distinct `@if(...)` permutations, packs `HairMaterialUniforms` (`224` bytes,
little-endian, bound at `@group(0) @binding(0)`), and renders all three passes onto
the procedural `48x64` cranial dome:

1. `angel_ring_full` (`Rgba16Float`, `ANGEL_RING=true`, `VOLUMETRIC_STRANDS=true`, `WEBGL2_LDR=false`, `light_intensity = 2.40`, `hdr_exposure = 1.00`)
2. `desktop_cards_hdr` (`Rgba16Float`, `ANGEL_RING=false`, `VOLUMETRIC_STRANDS=false`, `WEBGL2_LDR=false`, `light_intensity = 2.40`, `hdr_exposure = 1.00`)
3. `webgl2_cards_ldr` (`Rgba8Unorm`, `ANGEL_RING=false`, `VOLUMETRIC_STRANDS=false`, `WEBGL2_LDR=true`, hot key `light_intensity = 8.50`, `hdr_exposure = 1.50`)

### Shader Compilation and Output Sizes

| Permutation | WGSL Bytes | SPIR-V Words | MSL Bytes | Target Format |
| --- | ---: | ---: | ---: | --- |
| `angel_ring_full` | `10969` | `3661` | `15324` | `Rgba16Float` |
| `desktop_cards_hdr` | `10253` | `3435` | `14035` | `Rgba16Float` |
| `webgl2_cards_ldr` | `10511` | `3538` | `14375` | `Rgba8Unorm` |

| Timing / Integrity Metric | Recorded Value |
| --- | --- |
| Combined WESL Compile + `naga 30.0.2` Validation Time | `15.84 ms` |
| Offscreen Render + 3 Readbacks + Audit Time | `139.80 ms` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (all 3 readbacks) | `0xf3161bcae386270d` |
| Verdict | `PASS` |

### Angel-Ring HDR Comparison and WebGL2 LDR Soft-Shoulder Metrics

| Metric | Recorded Value | Assertion |
| --- | --- | --- |
| `angel_ring_full` non-black pixels (`max RGB > 0.005`) | `185566 / 262144` | `>= 26214` |
| `desktop_cards_hdr` non-black pixels (`max RGB > 0.005`) | `182923 / 262144` | `>= 26214` |
| `webgl2_cards_ldr` non-black pixels (`max RGB > 0.005`) | `182923 / 262144` | `>= 26214` |
| NaN / Inf pixels (all 3 passes) | `0 / 0` | `0 / 0` |
| Upper-crown audit pixels | `69605` | `> 0` |
| Upper-crown mean Rec.709 HDR luma (`angel_ring_full`) | `1.2817` | `> desktop_cards_hdr` |
| Upper-crown mean Rec.709 HDR luma (`desktop_cards_hdr`) | `0.6215` | Finite |
| Upper-crown luminance lift (`angel_ring_full - desktop_cards_hdr`) | `+0.6602` (`+106.2%`) | `> 0.02` |
| Peak HDR RGB channel (`angel_ring_full` / `desktop_cards_hdr`) | `3.2168` / `2.5312` | Finite |
| Mean abs RGB diff (`angel_ring_full` vs `desktop_cards_hdr`) | `0.22402` | Finite |
| Max single-channel abs diff (HDR passes) | `2.1309` | Finite |
| Shifted pixels (`max |dRGB| > 0.005`) | `168819 / 262144` (`64.40%`) | `> 2.0%` |
| `webgl2_cards_ldr` max channel (hot key `intensity=8.50`, `exposure=1.50`) | `0.9804` (`250/255`) | `<= 1.0001` and `< 0.995` |
| `webgl2_cards_ldr` mean Rec.709 luminance | `0.3176` | `> 0.05` |
| `webgl2_cards_ldr` pixels hitting raw `255` on any RGB channel | `0` | `0` |

Because `indigo_violet` sets `ldr_shoulder = 0.98`, the hue-preserving soft-shoulder
curve `limit * (peak / (peak + 0.5 * limit))` strictly compresses hot specular peaks
below `0.98` without hard-clipping to `255/255`, confirmed live on the RTX 4090 by
`webgl2_ldr_max_channel = 0.9804` (8-bit quantized `250/255`) and `ldr_sat255 = 0`.

---

## 3. Regression Summary (Scenes 1-11 on RTX 4090)

All existing scenes remained green with zero arena leaks:

| Suite / Scene | Backend | Leaked Bytes | Verdict | Digest |
| --- | --- | ---: | --- | --- |
| Scenes 1-6 (`run_gpu_offscreen_showcase`) | `live_hardware_gpu` | `0` | `PASS` | `0xd689847161a5957b` |
| Scene 7 (`wesl_hosiery_skindentation`) | `live_hardware_gpu` | `0` | `PASS` | `0x8ccabe08d95aeb4e` |
| Scene 8 (`wesl_abyssal_void_parallax`) | `live_hardware_gpu` | `0` | `PASS` | `0x20aee2d1665637b5` |
| Scene 9 (`gemstone_dispersion`) | `live_hardware_gpu` | `0` | `PASS` | `0x34999cdadd8de8a7` |
| Scene 10 (`reverse_intaglio_parallax`) | `live_hardware_gpu` | `0` | `PASS` | `0xccaa8a2fdf6bfa0a` |
| Scene 11 (`kinetic_ui_shaders`) | `live_hardware_gpu` | `0` | `PASS` | `0x10000085f1e588c9` |
| Scene 12 (`any_hair_marschner`) | `live_hardware_gpu` | `0` | `PASS` | `0xf3161bcae386270d` |

Deterministic pure-Rust CPU fallbacks for Scenes 7, 8, 9, 10, 11, and 12 also passed.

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

Result: **25 passed, 0 failed, 0 ignored** (3.34s), `Cargo.lock` `+1` internal dependency line (`bevy-wesl-hair`), zero external crate churn.
