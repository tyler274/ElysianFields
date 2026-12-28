# RTX 4090 Gemstone Dispersion, Reverse Intaglio, and Kinetic UI GPU Proofs

Live `wgpu 30.0.2` offscreen graphics proofs for Scenes 9, 10, and 11 in
[`ef-gpu-offscreen`](../../crates/ef-gpu-offscreen/src/lib.rs), executing:

- [`bevy-wesl-gemstone`](../../crates/bevy-wesl-gemstone/src/lib.rs)
  (`gemstone_spectral_rt.wesl`) with
  [`bevy-gemcut-core`](../../crates/bevy-gemcut-core/src/lib.rs) Round Brilliant
  triangulated geometry and convex half-space plane buffers (`desktop_hdr` and
  `essex_crystal_full` permutations).
- [`bevy-kinetic-ui`](../../crates/bevy-kinetic-ui/src/lib.rs)
  (`skewed_trapezoid_panel.wesl`, `kinetic_wipe_transition.wesl`, and
  `halftone_ghost_backdrop.wesl`) compiled through `ef_shader_lab::wesl_pipeline`
  and validated with `naga 30.0.2`.

Related documents:

- [RTX_4090_WESL_HOSIERY_ABYSSAL_GPU_PROOF.md](RTX_4090_WESL_HOSIERY_ABYSSAL_GPU_PROOF.md)
- [WESL_SPECTRAL_GEMSTONE_RENDERING.md](WESL_SPECTRAL_GEMSTONE_RENDERING.md)
- [INTAGLIO_AND_REVERSE_INTAGLIO_GEMS.md](INTAGLIO_AND_REVERSE_INTAGLIO_GEMS.md)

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
| Capture Resolution | `512x512` (Scenes 9 & 10 `Rgba16Float` + `Depth32Float`, Scene 11 `Rgba8Unorm`) |
| CI Fallback | Deterministic pure-Rust CPU fallbacks execute when no Vulkan adapter exists |
| Compatibility | Existing `OffscreenSuiteReport` (`total_scene_count = 6`) and Scenes 7-8 preserved |

---

## 2. Scene 9: Gemstone Spectral Dispersion Proof (`gemstone_dispersion`)

Source module:
[`crates/ef-gpu-offscreen/src/scene9_gemstone.rs`](../../crates/ef-gpu-offscreen/src/scene9_gemstone.rs)

Compiles `bevy_wesl_gemstone::WESL_GEMSTONE_SPECTRAL_RT` using the `desktop_hdr`
permutation (6 spectral bands, 12 max internal TIR bounces, exact dielectric
s+p Fresnel), uploads `bevy-gemcut-core`'s `PresetCut::RoundBrilliant` mesh
(24-byte vertex stride: `position[3] + normal[3]`) and `73` convex half-space
planes into `GemstonePlaneUniforms` (`2480` bytes), and renders **Diamond**
(`n_d = 2.4175`, `B1 = 0.02303`) vs **Quartz** (`n_d = 1.544`, `B1 = 0.00680`)
at `512x512` `Rgba16Float` with `Depth32Float`.

### Shader Compilation and Timing

| Metric | Value |
| --- | --- |
| Module Path | `package::gemstone_spectral_rt` |
| Permutation | `desktop_hdr` |
| Facet Plane Count | `73` (Round Brilliant) |
| Emitted WGSL | `15234` bytes |
| Validated SPIR-V | `5680` words |
| Validated MSL | `22278` bytes |
| WESL Compile + Validate Time | `9.18 ms` |
| Offscreen HDR Render + 2 Readbacks + Audit Time | `138.00 ms` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (both HDR readbacks) | `0x34999cdadd8de8a7` |
| Verdict | `PASS` |

### Diamond vs Quartz Spectral Dispersion Metrics

| Metric | Diamond | Quartz | Notes |
| --- | --- | --- | --- |
| Non-black pixels (`max RGB > 0.005`) | `125214 / 262144` | `125214 / 262144` | Identical Round Brilliant silhouette |
| NaN / Inf pixels | `0 / 0` | `0 / 0` | All pixels finite |
| Mean Rec.709 HDR luminance | `1.1823` | `0.9986` | Stronger TIR light return in Diamond |
| Peak HDR RGB channel | `6.6172` | `8.0859` | Finite HDR highlights |
| Mean chromatic spread (`max - min`) | `0.59371` | `0.45080` | `+31.7%` higher dispersion in Diamond |
| Chromatic spread variance | `0.241039` | `0.197454` | `+22.1%` higher color variance in Diamond |
| Peak chromatic spread | `6.5449` | `8.0859` | Measurable spectral separation |
| Mean abs RGB diff (Diamond vs Quartz) | `0.33776` | - | Assertion `> 0.005` |
| Max single-channel abs diff | `7.5381` | - | Assertion `> 0` |
| Shifted pixels (`max |dRGB| > 0.005`) | `125194 / 262144` (`47.76%`) | - | `99.98%` of rendered gem pixels |

---

## 3. Scene 10: Reverse Intaglio / Essex Crystal Tilt Parallax Proof (`reverse_intaglio_parallax`)

Source module:
[`crates/ef-gpu-offscreen/src/scene10_intaglio.rs`](../../crates/ef-gpu-offscreen/src/scene10_intaglio.rs)

Compiles `bevy_wesl_gemstone::WESL_GEMSTONE_SPECTRAL_RT` using the
`essex_crystal_full` permutation (reverse intaglio + dome magnification +
concave cylindrical mandrel + pleochroism), renders `bevy-gemcut-core`'s Round
Brilliant rock crystal (`73` facet planes + `1` concave mandrel descriptor) at
`tilt = 0 deg` and `tilt = 12 deg` into `512x512` `Rgba16Float` HDR targets, and
audits finiteness, coverage, full-frame shift, center-table interior parallax
shift, and zero arena leaks.

### Shader Compilation and Timing

| Metric | Value |
| --- | --- |
| Module Path | `package::gemstone_spectral_rt` |
| Permutation | `essex_crystal_full` |
| Tilt Delta | `12.0 deg` (`0 deg` vs `12 deg`) |
| Facet Plane Count | `73` (Round Brilliant) + `1` concave mandrel |
| Emitted WGSL | `19801` bytes |
| Validated SPIR-V | `7579` words |
| Validated MSL | `30602` bytes |
| WESL Compile + Validate Time | `7.97 ms` |
| Offscreen HDR Render + 2 Readbacks + Audit Time | `145.25 ms` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (both HDR readbacks) | `0xccaa8a2fdf6bfa0a` |
| Verdict | `PASS` |

### Parallax and HDR Radiance Metrics

| Metric | Value | Assertion |
| --- | --- | --- |
| Non-black pixels (`tilt = 0 deg`) | `167156 / 262144` | `>= 13107` |
| Non-black pixels (`tilt = 12 deg`) | `164939 / 262144` | `>= 13107` |
| NaN / Inf pixels (both passes) | `0 / 0` | `0 / 0` |
| Mean Rec.709 HDR luma (`0 deg` / `12 deg`) | `1.0002` / `1.1302` | `> 0` |
| Peak HDR RGB channel | `7.9727` | Finite |
| Mean abs parallax diff (`0 vs 12 deg`) | `0.41675` | `> 0.005` |
| Max single-channel abs diff | `7.1562` | `> 0` |
| Shifted pixels (`max |dRGB| > 0.005`) | `173359 / 262144` (`66.13%`) | `> 0` |
| Center-table interior parallax diff | `0.46782` | `> 0.005` |

---

## 4. Scene 11: Kinetic UI Shader Suite Proof (`kinetic_ui_shaders`)

Source module:
[`crates/ef-gpu-offscreen/src/scene11_kinetic_ui.rs`](../../crates/ef-gpu-offscreen/src/scene11_kinetic_ui.rs)

Compiles and executes all three `bevy-kinetic-ui` WESL `UiMaterial` shaders
bound at `@group(1) @binding(0)` over a `20`-byte-stride fullscreen quad into
`512x512` `Rgba8Unorm` render targets cleared to transparent `(0, 0, 0, 0)`:

1. `skewed_trapezoid_panel.wesl` (`brush=1_reduced=0`, `112`-byte uniform)
2. `kinetic_wipe_transition.wesl` (`shard=1_reduced=0`, `64`-byte uniform) at `t = 0.1` and `t = 0.6`
3. `halftone_ghost_backdrop.wesl` (`starburst=1_reduced=0`, `80`-byte uniform)

### Shader Compilation and Timing

| Metric | Value |
| --- | --- |
| `skewed_trapezoid_panel` WGSL | `4113` bytes |
| `kinetic_wipe_transition` WGSL | `2724` bytes |
| `halftone_ghost_backdrop` WGSL | `2835` bytes |
| Combined WESL Compile + Validate Time | `3.90 ms` |
| Offscreen Render + 4 Readbacks + Audit Time | `61.07 ms` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (all 4 readbacks) | `0x10000085f1e588c9` |
| Verdict | `PASS` |

### Kinetic UI Coverage, Progression Delta, and Contrast Metrics

| Shader / Metric | Value | Assertion |
| --- | --- | --- |
| `skewed_trapezoid_panel` opaque pixels (`alpha > 0.5`) | `189809 / 262144` (`72.41%`) | `> 65536` |
| `skewed_trapezoid_panel` transparent pixels (`alpha < 0.05`) | `67470 / 262144` (`25.74%`) | `> 13107` |
| `skewed_trapezoid_panel` mean Rec.709 luma | `0.4742` | Finite |
| `kinetic_wipe_transition` coverage at `t = 0.1` | `4319 / 262144` (`1.65%`) | `< t=0.6` |
| `kinetic_wipe_transition` coverage at `t = 0.6` | `205802 / 262144` (`78.51%`) | `> t=0.1` |
| Wipe progression mean abs RGBA delta (`t=0.1 vs 0.6`) | `0.22374` | `> 0.05` |
| Wipe shifted pixels (`max |dRGBA| > 0.02`) | `208815 / 262144` (`79.66%`) | `> 20%` |
| `halftone_ghost_backdrop` non-empty pixels | `262144 / 262144` (`100.00%`) | `> 131072` |
| `halftone_ghost_backdrop` mean Rec.709 luma | `0.0936` | Finite |
| `halftone_ghost_backdrop` luma stddev | `0.0438` | `> 0.005` |

---

## 5. Regression Summary (Scenes 1-8 on RTX 4090)

All existing suites remained green with zero arena leaks:

- `run_gpu_offscreen_showcase()` (Scenes 1-6): `all_passed = true`, `leaked_bytes = 0`, `suite_digest = 0xd689847161a5957b`
- Scene 7 (`wesl_hosiery_skindentation`): `leaked = 0`, `pass = true`, `digest = 0x8ccabe08d95aeb4e`
- Scene 8 (`wesl_abyssal_void_parallax`): `leaked = 0`, `pass = true`, `digest = 0x20aee2d1665637b5`
- Deterministic zero-leak CPU fallbacks for Scenes 7, 8, 9, 10, and 11 all passed.

---

## 6. Offline Verification

```bash
export CARGO_BUILD_JOBS=2
export LD_LIBRARY_PATH="/run/opengl-driver/lib:${LD_LIBRARY_PATH:-}"

nix develop -c cargo fmt -p ef-gpu-offscreen -- --check
nix develop -c cargo clippy --offline -j 2 -p ef-gpu-offscreen --all-targets -- -D warnings
nix develop -c cargo test --offline -j 2 -p ef-gpu-offscreen -- --nocapture
python3 scripts/check_wall.py
```

Result: **23 passed, 0 failed, 0 ignored** (4.58s).
