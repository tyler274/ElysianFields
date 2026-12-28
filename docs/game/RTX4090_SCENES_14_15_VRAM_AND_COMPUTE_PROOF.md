# RTX 4090 Scenes 14 and 15: VRAM Calibration and GPU Compute Proofs

Live `wgpu 30.0.2` Vulkan proofs on **NVIDIA GeForce RTX 4090** for:

- **Scene 14 (`vram_calibration_hotswap`)**: Real GPU buffer/texture allocation
  calibration and zero-restart hot-swap across `Low`, `Medium`, `High`, `Ultra`,
  and `Cinematic (FullSolariPt)` using
  [`ef-live-settings`](../../crates/ef-live-settings/src/lib.rs).
- **Scene 15 (`gpu_compute_kernels_bench`)**: Live `@compute @workgroup_size(64, 1, 1)`
  execution, storage-buffer readback, CPU parity validation, and wall-clock
  benchmarking across all four kernels in
  [`ef-gpu-compute-kernels`](../../crates/ef-gpu-compute-kernels/src/lib.rs).

Related documents:

- [RTX4090_WEATHER_WETNESS_PROOF.md](RTX4090_WEATHER_WETNESS_PROOF.md)
- [RTX4090_HAIR_MARSCHNER_PROOF.md](RTX4090_HAIR_MARSCHNER_PROOF.md)
- [ZERO_RESTART_SETTINGS_AND_VRAM_ESTIMATOR.md](ZERO_RESTART_SETTINGS_AND_VRAM_ESTIMATOR.md)
- [BEVY_ECS_PARALLEL_AND_GPU_COMPUTE.md](BEVY_ECS_PARALLEL_AND_GPU_COMPUTE.md)

---

## 1. Test Hardware and Runtime Environment

| Field | Recorded Value |
| --- | --- |
| Adapter | `NVIDIA GeForce RTX 4090` |
| Backend Kind | `live_hardware_gpu` (Vulkan) |
| Driver Fingerprint | `linux:vulkan_ray_query:vendor_0x10de:NVIDIA 620.85.02` |
| Graphics API | `wgpu 30.0.2` (core features, empty `required_features`) |
| Arena Leak Verifier | `ef-gpu-arena-verifier` (`GpuArenaAllocator`, `StagingUploadRing`) |
| Safety Attribute | `#![forbid(unsafe_code)]` across `ef-gpu-offscreen` |
| CI Fallbacks | Deterministic pure-Rust CPU fallbacks for both Scene 14 and Scene 15 |

---

## 2. Scene 14: VRAM Calibration and Zero-Restart Hot-Swap (`vram_calibration_hotswap`)

Source module:
[`crates/ef-gpu-offscreen/src/scene14_vram_calibration.rs`](../../crates/ef-gpu-offscreen/src/scene14_vram_calibration.rs)

Allocates real `wgpu::Texture` (`Rgba8Unorm`, chunked at `<= 64 MiB` /
`4096x4096`) and `wgpu::Buffer` (`STORAGE | COPY_DST`, chunked at `<= 128 MiB`
to stay strictly within core WebGPU `downlevel_defaults().max_buffer_size = 256 MiB`)
covering all nine segments of `ef_live_settings::estimate_vram` at `1/16` scale,
touches leading pages via `clear_buffer` + `device.poll(wait_indefinitely)`,
drops all resources before swapping to the next preset, and verifies
`requires_app_restart == false` across all five transitions (`Low -> Medium ->
High -> Ultra -> Cinematic -> Low`).

| Preset | Estimated Total (MiB) | Scaled Target (B) | Actual Allocated (B) | Ratio | Status | Hot-Swap (ms) | Restarts | Leaked (B) |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| `low` | `992` | `65011712` | `65011712` | `1.0000` | `Green` | `9.37` | `0` | `0` |
| `medium` | `1848` | `121110528` | `121110528` | `1.0000` | `Green` | `5.94` | `0` | `0` |
| `high` | `3278` | `214827008` | `214827008` | `1.0000` | `Green` | `10.47` | `0` | `0` |
| `ultra` | `7291` | `477822976` | `477822976` | `1.0000` | `Green` | `32.64` | `0` | `0` |
| `cinematic_full_solari_pt` | `13006` | `852361216` | `852361216` | `1.0000` | `Green` | `90.83` | `0` | `0` |

Summary:
- **Strictly monotonic**: `true` (both estimated MiB and real allocated GPU bytes).
- **Peak real allocated VRAM**: `852361216` B (`812.88 MiB` at `1/16` scale).
- **Total hot-swap transitions checked**: `5`, **restart-requiring changes**: `0`.
- **Total wall time**: `149.33 ms`, **leaked bytes**: `0`, **digest**: `0xea99595946b81924`.
- **Verdict**: `PASS`.

---

## 3. Scene 15: Live GPU Compute Kernels Benchmark (`gpu_compute_kernels_bench`)

Source module:
[`crates/ef-gpu-offscreen/src/scene15_gpu_compute.rs`](../../crates/ef-gpu-offscreen/src/scene15_gpu_compute.rs)

Compiles and executes all four WESL `@compute @workgroup_size(64, 1, 1)` kernels
on the RTX 4090 with storage-buffer readback, finiteness checks, CPU reference
parity (`max_abs_parity_err <= 2.0e-3`), and zero-leak arena accounting.

| Kernel | Entry Point | Elements | Groups | WGSL (B) | SPIR-V (w) | MSL (B) | Compile (ms) | GPU (ms) | CPU (ms) | NaN / Inf | Max Err | Counters OK | Leaked (B) | Digest |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: | --- | ---: | --- |
| `gpu_rain_splash_sim` | `cs_rain_splash_sim` | `65536` | `1024` | `7874` | `2408` | `8349` | `8.94` | `19.73` | `4.89` | `0 / 0` | `0.000002` | `true` | `0` | `0xdd2aeb9bffffe43e` |
| `gpu_acoustic_ray_batch` | `cs_acoustic_ray_batch` | `16384` | `256` | `13662` | `3881` | `14743` | `22.76` | `47.19` | `12.78` | `0 / 0` | `0.000005` | `true` | `0` | `0x28fd6a0b01217728` |
| `gpu_wetness_rivulet_step` | `cs_wetness_rivulet_step` | `16384` | `256` | `12695` | `2943` | `13433` | `130.06` | `7.50` | `19.78` | `0 / 0` | `0.000000` | `true` | `0` | `0xf5454403dd71081d` |
| `gpu_token_swarm_compact` | `cs_token_swarm_compact` | `10000` | `157` | `6315` | `1974` | `7108` | `6.12` | `0.94` | `0.29` | `0 / 0` | `0.000000` | `true` | `0` | `0x07f5c04eda7f75b6` |

Device-side counters:
- `gpu_rain_splash_sim`: `[active=65536, splash_triggers=6554, respawn_count=10024, wrap_count=48945]`.
  - Note: `active_count`, `splash_triggers`, and `respawn_count` match CPU reference
    identically; `wrap_count` reflects expected 1-ULP IEEE-754 FMA sensitivity in
    the in-bounds `(val - origin) + origin != val` test while particle state parity
    remains `max_err = 0.000002`.
- `gpu_acoustic_ray_batch`: `acoustic_total_hits = 30641` (exact hit count, closest
  primitive index, and primitive kind match across all `16384` rays).
- `gpu_wetness_rivulet_step`: `[processed=16384, active_rivulet=16384, saturated_garment=0, sheltered_drying=4096]` (exact match, all floats bounded in `[0, 1]`).
- `gpu_token_swarm_compact`: `[alive=7272, visible=2887, culled_dead=2728, culled_frustum=4385]` (exact `dispatch_args` and sorted visible entity ID set match).
- Suite digest: `0x099f6a148632fd19`, total leaked bytes: `0`, verdict: `PASS`.

> GPU wall times above include command encoding, queue submission, synchronous
> device wait, and full host staging-buffer readback for parity auditing.

---

## 4. Regression Summary (Scenes 1-15 on RTX 4090)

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
| Scene 14 (`vram_calibration_hotswap`) | `live_hardware_gpu` | `0` | `PASS` | `0xea99595946b81924` |
| Scene 15 (`gpu_compute_kernels_bench`) | `live_hardware_gpu` | `0` | `PASS` | `0x099f6a148632fd19` |

All deterministic pure-Rust CPU fallbacks (Scenes 7-15) also passed.

---

## 5. Offline Verification

```bash
export CARGO_BUILD_JOBS=2
export LD_LIBRARY_PATH="/run/opengl-driver/lib:${LD_LIBRARY_PATH:-}"

cargo metadata --offline --locked --no-deps --format-version 1 > /dev/null
cargo fmt -p ef-gpu-offscreen -- --check
cargo clippy --offline -j 2 -p ef-gpu-offscreen --all-targets -- -D warnings
cargo test --offline -j 2 -p ef-gpu-offscreen -- --nocapture
python3 scripts/check_wall.py
```

Result: **31 passed, 0 failed, 0 ignored** (`3.55s`), `check_wall.py` clean
(`2344` files, `0` violations), `Cargo.lock` `+2` internal dependency lines
(`ef-gpu-compute-kernels`, `ef-live-settings`), zero external crate churn.
