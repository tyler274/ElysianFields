# Scene 11: Live RTX 4090 DLSS 5 3D-Guided Neural PT Compute Pipeline

Live `wgpu 30.0.2` two-pass compute verification in `crates/ef-gpu-pathtrace-tabletop/src/scene11_dlss5_neural_pt.rs`.

## Shader Reuse (Zero Duplication)

Reuses the exact validated WGSL compute shaders from `ef-shader-lab`:
1. **Pass 1 (`cs_dlss5_neural_radiance`)**: `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl`
   - 3D semantic G-buffer covering all 8 material classes (`0..=7`: default, skin, hosiery, velvet, satin, clear vinyl, gemstone, foil).
   - `TTB-DVSM` per-tile fast-weight modulation, energy-conservation budget clamp, and artist style-lock blend (`0..=10_000` BPS).
2. **Pass 2 (`cs_dlss5_neural_ray_recon`)**: `crates/ef-shader-lab/assets/shaders/dlss5_neural_ray_reconstruction.wgsl`
   - Native-resolution 3x3 neighborhood-clamped spatiotemporal ray reconstruction with motion vectors, reactive mask, and hosiery/gemstone transparency mask (`forbid_spatial_radius_halving = 1`).

## Measured Verification Results

### Live Hardware GPU Run (Vulkan)

Executed with `VK_DRIVER_FILES=/run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json` and `LD_LIBRARY_PATH=/run/opengl-driver/lib`:

| Metric | Measured Value |
| --- | --- |
| Adapter | `NVIDIA GeForce RTX 4090` |
| Backend / API | `live_hardware_gpu` / `Vulkan` |
| Driver | `NVIDIA 620.85.02` |
| `skipped_no_adapter` | `false` |
| Resolution | `256 x 256` (`65,536` px) |
| Style lock (`bps`) | `2500` |
| End-to-end compile + upload + 2-pass dispatch + readback | `78801 us` (`78.80 ms`) |
| Pass 1 PSNR / max abs err | `99.99 dB` / `1.192e-7` |
| Pass 2 PSNR / max abs err | `99.99 dB` / `1.192e-7` |
| NaN / Inf counts (Pass 1, Pass 2) | `(0, 0)` |
| Style-lock mean delta vs primary (`0`, `5000`, `10000` bps) | `(0.20123, 0.10061, 0.00000)` (`monotonic = true`) |
| `ef-gpu-arena-verifier` leaked bytes | `0` |

### Headless Fallback Run (No Vulkan ICD Env)

| Metric | Measured Value |
| --- | --- |
| Adapter | `skipped_no_adapter_cpu_fallback` |
| `skipped_no_adapter` | `true` |
| Resolution | `256 x 256` (`65,536` px) |
| Elapsed (`dispatch_us`) | `560 us` |
| Pass 1 / Pass 2 PSNR / max abs err | `99.99 dB` / `0.000e0` |
| NaN / Inf counts | `(0, 0)` |
| Leaked bytes | `0` |
