# RTX 4090 Live Proof: Scene 16 (DLSS 5 Neural PT Compute Shaders)

Live `wgpu 30.0.2` Vulkan compute verification of both clean-room DLSS 5
3D-guided neural path tracing WGSL shaders reused directly from
`crates/ef-shader-lab/assets/shaders/` (zero duplicated WGSL source):

1. `dlss5_3d_guided_neural_radiance.wgsl` (`cs_dlss5_neural_radiance`)
2. `dlss5_neural_ray_reconstruction.wgsl` (`cs_dlss5_neural_ray_recon`)

## Live Hardware Verification Metrics

Measured with `scene16_dlss5_neural_pt_tests` using host Vulkan ICD
(`VK_DRIVER_FILES` pointing at `nvidia_icd.json`, `WGPU_BACKEND=vulkan`):

| Metric | Measured Value |
| --- | --- |
| Backend | `live_hardware_gpu` (`skipped_no_adapter=false`) |
| Adapter | `NVIDIA GeForce RTX 4090` |
| Driver key | `linux:vulkan_ray_query:vendor_0x10de:NVIDIA 620.85.02` |
| Resolution | `64x64` (`8x8` workgroup dispatches, `4096` pixels) |
| Shader compile + pipeline ms | `42.77 ms` |
| Live GPU dispatch + readback ms | `0.93 ms` |
| CPU reference ms | `2.51 ms` |
| NaN / Inf pixels | `0` / `0` |
| Max output channel | `1.6503` (clamp limit `16.0`) |
| Max abs parity error (GPU vs CPU) | `0.000000` (tol `2.0e-3`) |
| PSNR (GPU vs CPU) | `120.00 dB` |
| Leaked arena bytes (`ef-gpu-arena-verifier`) | `0` |
| Live GPU readback digest | `0xdd41b01b5bccf94c` |
| Result | `PASS` |

## Per-Semantic-Class Coverage (`0..=7`)

| Class ID | Label | Pixels | Mean Luma | Max Channel |
| --- | --- | --- | --- | --- |
| `0` | `default` | `512` | `0.9489` | `1.3333` |
| `1` | `skin` | `512` | `0.9785` | `1.3311` |
| `2` | `hosiery` | `512` | `1.0162` | `1.3428` |
| `3` | `velvet` | `512` | `1.0375` | `1.3191` |
| `4` | `satin` | `512` | `1.0756` | `1.3378` |
| `5` | `clear_vinyl` | `512` | `1.1122` | `1.4352` |
| `6` | `gemstone` | `512` | `1.1410` | `1.5465` |
| `7` | `foil` | `512` | `1.1706` | `1.6503` |

## Deterministic CPU Fallback Note

When invoked inside environments without a visible Vulkan ICD,
`run_scene16_dlss5_neural_pt_proof` falls back honestly via
`execute_scene16_cpu_fallback` (`backend=headless_ci_fallback`,
`skipped_no_adapter=true`, `leaked=0`, `max_err=0.000000`, `psnr=120.00dB`,
`digest=0x5190f44ae60282f6`).
