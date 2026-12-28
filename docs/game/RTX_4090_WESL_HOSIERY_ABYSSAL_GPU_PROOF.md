# RTX 4090 WESL Hosiery, Skindentation, and Abyssal Void GPU Proof

Live `wgpu 30.0.2` offscreen graphics proof for Scenes 7 and 8 in
[`ef-gpu-offscreen`](../../crates/ef-gpu-offscreen/src/lib.rs), rendering
[`bevy-wesl-hosiery`](../../crates/bevy-wesl-hosiery/src/lib.rs)'s native Bevy
`0.20.1` WESL shaders (`hosiery_skindentation.wesl` and
`abyssal_void_parallax.wesl`) compiled through
`ef_shader_lab::wesl_pipeline` and validated with `naga 30.0.2`.

Related documents:

- [BEVY_WESL_HOSIERY_SKINDENTATION_ABYSSAL.md](BEVY_WESL_HOSIERY_SKINDENTATION_ABYSSAL.md)
- [RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md](RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md)
- [WESL_SHADER_ARCHITECTURE.md](WESL_SHADER_ARCHITECTURE.md)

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
| Capture Resolution | `512x512` (Scene 7 `Rgba8Unorm` + `Depth32Float`, Scene 8 `Rgba16Float`) |
| Compatibility | Existing `OffscreenSuiteReport` (`total_scene_count = 6`) preserved unchanged |

---

## 2. Scene 7: WESL Hosiery, Lace Cuff, and Skindentation Proof (`512x512`)

Source module:
[`crates/ef-gpu-offscreen/src/scene7_wesl_hosiery.rs`](../../crates/ef-gpu-offscreen/src/scene7_wesl_hosiery.rs)

Compiles `bevy_wesl_hosiery::WESL_HOSIERY_SKINDENTATION` with permutation
`solari=1_displace=1_wet=1` (`SOLARI_LIVE`, `SKINDENTATION_DISPLACE`,
`WET_CLOTH` all enabled) and renders four `256x256` curved-limb quadrants
(`40x56` mesh, `52`-byte vertex stride, symmetric front-upper key light
`[0.0, 0.28, 0.96]`, camera `[0.0, 0.0, 2.60]`, `52 deg` FOV) in a single
`512x512` `Rgba8Unorm` render pass cleared to black.

### Shader Compilation and Timing

| Metric | Value |
| --- | --- |
| Module Path | `package::hosiery_skindentation` |
| Feature Permutation | `solari=1_displace=1_wet=1` |
| Emitted WGSL | `13663` bytes |
| Validated SPIR-V | `4901` words |
| Validated MSL | `19378` bytes |
| WESL Compile + Validate Time | `9.08 ms` |
| Offscreen Render + Readback + Audit Time | `42.34 ms` |
| Non-Black Pixels | `121784 / 262144` (`46.46%`) |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest | `0x8ccabe08d95aeb4e` |
| Verdict | `PASS` |

### Four-Quadrant Optical Metrics

| Quadrant | Material Configuration | Mean Rec.709 Luma | Key Optical Verification |
| --- | --- | --- | --- |
| Q0 (top-left) | `15D` dark sheer, `SolidSheer`, strap pressure `0.88`, displace `0.04 m` | `0.4046` | Band `0.3808` vs outside `0.4645` (`18.0%` AO dip); center `0.4651` vs rim `0.3646` (`21.6%` contrast) |
| Q1 (top-right) | `45D` white inverse contrast sheer over deeper skin tone | `0.9677` | `q1_45d_white > q0_15d_dark` (`0.9677 > 0.4046`) |
| Q2 (bottom-left) | `50D` dark semi-opaque high-compression `ScallopedLace` cuff, pressure `0.92`, wetness `0.25` | `0.3869` | Band `0.3776` vs outside `0.4142` (`8.8%` AO dip); `q0_15d_dark > q2_50d_cuff` |
| Q3 (bottom-right) | `25D` tinted magenta/rose sheer, wetness `0.15`, iridescence `0.32` | `0.5666` | Chromaticity `R - G = +0.5027`, `B - G = +0.2335` |

---

## 3. Scene 8: WESL Abyssal Starry-Void Parallax Proof (`512x512`)

Source module:
[`crates/ef-gpu-offscreen/src/scene8_wesl_abyssal.rs`](../../crates/ef-gpu-offscreen/src/scene8_wesl_abyssal.rs)

Compiles `bevy_wesl_hosiery::WESL_ABYSSAL_VOID_PARALLAX` for both live Solari
(`solari=1_reduced=0`) and reduced-motion (`solari=1_reduced=1`) permutations,
then renders three `512x512` `Rgba16Float` HDR offscreen passes at
`time = 1.25 s`:

1. `yaw = 0 deg` (`camera = [0.0, 0.0, 2.6]`), live permutation.
2. `yaw = 28 deg` (`camera = [1.2206, 0.0, 2.2957]`), live permutation.
3. `yaw = 0 deg`, `REDUCED_MOTION` permutation (`constants::REDUCED_MOTION_SPEED_SCALE = 0.35`).

### Shader Compilation and Timing

| Metric | Value |
| --- | --- |
| Module Path | `package::abyssal_void_parallax` |
| Live Permutation | `solari=1_reduced=0` (`7380` WGSL bytes, `3436` SPIR-V words, `13468` MSL bytes) |
| Reduced-Motion Permutation | `solari=1_reduced=1` (`7387` WGSL bytes) |
| WESL Compile + Validate Time (both) | `14.88 ms` |
| Offscreen HDR Render + 3 Readbacks + Audit Time | `134.50 ms` |
| Leaked GPU Arena Bytes | `0` |
| FNV-1a Digest (3 HDR readbacks) | `0x20aee2d1665637b5` |
| Verdict | `PASS` |

### Parallax, HDR Radiance, and Reduced-Motion Metrics

| Metric | Value | Assertion |
| --- | --- | --- |
| Non-black pixels (`yaw = 0 deg`) | `149247 / 262144` | `> 65536` |
| Non-black pixels (`yaw = 28 deg`) | `149247 / 262144` | `> 65536` |
| Non-black pixels (`REDUCED_MOTION`) | `149124 / 262144` | `> 65536` |
| NaN / Inf pixels (all 3 passes) | `0 / 0` | `0 / 0` |
| Mean abs parallax diff (`yaw = 0 vs 28`) | `0.14950` | `> 0.005` |
| Max channel parallax diff | `3.6919` | `> 0` |
| Shifted pixels (`max |dRGB| > 0.005`) | `254446 / 262144` (`97.1%`) | `> 0` |
| Peak HDR channel (`yaw = 0` / `yaw = 28`) | `6.6484` / `5.8438` | `> 1.0` |
| Mean HDR Rec.709 luma (`yaw = 0 deg`) | `0.7286` | `> 0` |
| Mean HDR RGB (`yaw = 0 deg`) | `(0.5591, 0.6877, 1.6329)` | `B > R` (indigo/violet/cyan) |
| Rift border pixels (`0.04 < alpha < 0.99`) | `19790` | `> 0` |
| Rift border mean HDR luma | `1.1632` | `> 0.25` |
| Rift border peak blue/cyan HDR | `5.8516` | `> 1.0` |
| Live vs `REDUCED_MOTION` mean diff | `0.12881` | `> 0.0` |

---

## 4. Existing Suite Regression Summary (Scenes 1-6 on RTX 4090)

`run_gpu_offscreen_showcase()` remained fully green with zero leaks and
unchanged `total_scene_count = 6` (`suite_digest = 0xd689847161a5957b`,
`leaked_bytes = 0`):

- `CardFoilTabletop`: `100.00 dB` PSNR, `1.00000` SSIM, `leaked = 0`
- `HosierySheerGradient`: `100.00 dB` PSNR, `1.00000` SSIM, `leaked = 0`
- `FishnetMoireStress`: `87.20 dB` PSNR, `1.00000` SSIM, `leaked = 0`
- `BossSummonVfxBloom`: `100.00 dB` PSNR, `1.00000` SSIM, `leaked = 0`
- `gpu_ecs_swarm_compute`: `1024` entities (`896` live, `128` reclaimed), `leaked = 0`
- `hosiery_foil_psr_coop_vec`: `100.00 dB` PSNR, `nan = 0`, `leaked = 0`

---

## 5. Offline Verification Commands

```bash
export CARGO_BUILD_JOBS=2
export LD_LIBRARY_PATH="/run/opengl-driver/lib:${LD_LIBRARY_PATH:-}"

nix develop /home/luluco/code/hsr_by_brando -c cargo fmt -p ef-gpu-offscreen -- --check
nix develop /home/luluco/code/hsr_by_brando -c cargo clippy --offline -j 2 -p ef-gpu-offscreen --all-targets -- -D warnings
nix develop /home/luluco/code/hsr_by_brando -c cargo test --offline -j 2 -p ef-gpu-offscreen -- --nocapture
```

Result: **19 passed, 0 failed, 0 ignored** (including deterministic zero-leak
CPU fallbacks for both Scenes 7 and 8 and `f16` decoding unit tests).
