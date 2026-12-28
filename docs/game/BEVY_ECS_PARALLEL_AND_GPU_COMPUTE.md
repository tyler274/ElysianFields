# Bevy 0.20.1 ECS Parallelism and GPU Compute Architecture

Clean-room architecture and ABI specification for `crates/ef-gpu-compute-kernels/`,
pairing Bevy `0.20.1` CPU task-pool parallelism with four `naga 30.0.2`-verified
WESL `@compute @workgroup_size(64, 1, 1)` compute shaders.

All kernels are `#![forbid(unsafe_code)]` on the host side, `wasm32-unknown-unknown`
clean, free of Bevy dependencies inside the shader/ABI crate, and cross-compiled to
WGSL, SPIR-V, and MSL with zero hardware-only extensions (`Capabilities::empty()`).

## 1. Execution Tier Split: `ComputeTaskPool` vs GPU Compute

| Workload Class | Execution Path | Rationale |
| --- | --- | --- |
| Rules, layers, SBAs, triggers | Bevy `ComputeTaskPool` / `par_iter_mut()` | Authoritative game state stays deterministic on CPU and replicates cleanly. |
| Rain splash particles (65,536) | GPU compute (`gpu_rain_splash_sim.wesl`) | Embarrassingly parallel advection, wraparound, and hash respawn with zero CPU readback. |
| Batched acoustic occlusion rays (16,384) | GPU compute (`gpu_acoustic_ray_batch.wesl`) | Companion accelerator for `bevy-raytraced-audio`; traces segment-vs-AABB/triangle with 3-band absorption. |
| Character/cloth wetness ODE (16,384) | GPU compute (`gpu_wetness_rivulet_step.wesl`) | Fixed-substep continuity flow matching `bevy-weather-core` without blocking main-world ECS queries. |
| Token swarm visibility compaction (10,000) | GPU compute (`gpu_token_swarm_compact.wesl`) | Atomic compaction writes `DrawIndirectArgs` directly for zero-CPU-stall instanced rendering. |

Use `par_iter_mut()` on Bevy `Query` values only when work per entity is pure and
order-independent (for example preparing staging slices or syncing transforms into
extract buffers). Never mutate authoritative structural components from compute
readback without explicit frame-stamped reconciliation.

## 2. Bevy `RenderApp` Extract -> Compute -> Readback Flow

```text
MainWorld (Update / FixedUpdate)
  - par_iter_mut() packs dirty uniform/element deltas into staging resources
  - Keeps authoritative ECS state deterministic and replayable
        |
        v (ExtractSchedule)
RenderApp (Prepare)
  - Writes uniform buffers (@binding(0)) and uploads dirty storage slices
  - Zeroes atomic telemetry/indirect counter buffers on GPU encoder
        |
        v (RenderGraph Compute Node)
  - Dispatches each kernel with 1D workgroup count = ceil_div(element_count, 64)
  - Barriers transition storage outputs to indirect/vertex/fragment read states
        |
        +--> Indirect Draw (zero CPU stall):
        |      gpu_token_swarm_compact -> DrawIndirectArgs (@binding(3))
        |      gpu_rain_splash_sim     -> instanced rain streak/splash draw
        |      gpu_wetness_rivulet_step -> character material uniform/storage bind
        |
        +--> Optional Async Ring-Buffered Readback (2-3 frames latency):
               gpu_acoustic_ray_batch  -> 3-band attenuation feed to audio mixer
```

Never call blocking `map_async` + poll waits on the render thread inside the
active frame. Acoustic readback uses triple-buffered staging rings so audio
gain ramps smoothly without frame-time spikes.

## 3. Compute Kernel Catalog and Dispatch Budgets

Shared workgroup size: `WORKGROUP_SIZE_X = 64` (`@compute @workgroup_size(64, 1, 1)`).
Dispatch formula: `ceil_div(elements, 64)`.

| Kernel | Entry Point | Default Elements | Workgroups | Bindings | Element Buffer Size |
| --- | --- | ---: | ---: | ---: | ---: |
| `gpu_rain_splash_sim` | `cs_rain_splash_sim` | 65,536 | 1,024 | 3 | `65,536 * 48 B = 3,145,728 B` (~3.00 MiB) |
| `gpu_acoustic_ray_batch` | `cs_acoustic_ray_batch` | 16,384 | 256 | 5 | Rays `512 KiB` + Results `512 KiB` (+ scene AABBs/tris) |
| `gpu_wetness_rivulet_step` | `cs_wetness_rivulet_step` | 16,384 | 256 | 3 | `16,384 * 48 B = 786,432 B` (~0.75 MiB) |
| `gpu_token_swarm_compact` | `cs_token_swarm_compact` | 10,000 | 157 | 5 | Records `480,000 B` + Indices `40,000 B` (~0.50 MiB) |

Total baseline steady-state GPU buffer footprint (excluding scene acoustic geometry):
approximately `4.75 MiB` plus tiny uniform/counter blocks (all `< 128 B` each).

## 4. Exact `#[repr(C)]` Shader ABIs (Verified via `naga 30.0.2`)

Every struct uses explicit 16-byte row alignment (`[f32; 4]` lanes and matched scalar
tail words) with zero implicit padding. All offsets are checked at test time with
`core::mem::offset_of!` against `ef_shader_lab::reflect_struct_layout`.

### 4.1 `gpu_rain_splash_sim.wesl`
- `@group(0) @binding(0)` `uniforms: RainSimUniforms` (`80 B`, uniform):
  - `0..16`: `cam_center_dt: vec4<f32>` (`cam_x, cam_y, cam_z, dt_s`)
  - `16..32`: `box_half_extents_ground: vec4<f32>` (`half_x, half_y, half_z, ground_y`)
  - `32..48`: `wind_fall: vec4<f32>` (`wind_x, wind_y, wind_z, fall_speed`)
  - `48..64`: `rain_params: vec4<f32>` (`intensity, bounce_damping, splash_duration_s, max_speed`)
  - `64..80`: `particle_count, frame_index, seed, flags` (`u32` each)
- `@group(0) @binding(1)` `particles: array<RainParticleGpu>` (`48 B` stride, `storage, read_write`):
  - `0..16`: `pos_age: vec4<f32>`
  - `16..32`: `vel_life: vec4<f32>`
  - `32..48`: `splash_pos_strength: vec4<f32>`
- `@group(0) @binding(2)` `counters: array<atomic<u32>>` (`16 B`, `storage, read_write`):
  - `[0]` active_count, `[1]` splash_triggers, `[2]` respawn_count, `[3]` wrap_count

Supports WESL `@if(REDUCED_MOTION)` scaling via `constants::REDUCED_MOTION_SPEED_SCALE`.

### 4.2 `gpu_acoustic_ray_batch.wesl`
- `@group(0) @binding(0)` `uniforms: AcousticBatchUniforms` (`32 B`, uniform):
  - `0..16`: `ray_count, aabb_count, tri_count, flags` (`u32` each; bit 0 double-sided, bit 1 air absorption)
  - `16..32`: `t_min, air_coeff_low, air_coeff_mid, air_coeff_high` (`f32` each)
- `@group(0) @binding(1)` `rays: array<AcousticRayGpu>` (`32 B` stride, `storage, read`)
- `@group(0) @binding(2)` `aabbs: array<AcousticAabbGpu>` (`48 B` stride, `storage, read`)
- `@group(0) @binding(3)` `tris: array<AcousticTriGpu>` (`64 B` stride, `storage, read`)
- `@group(0) @binding(4)` `results: array<AcousticRayResultGpu>` (`32 B` stride, `storage, read_write`):
  - `0..16`: `attenuation_avg: vec4<f32>` (`gain_low, gain_mid, gain_high, perceptual_avg` in `[0, 1]`)
  - `16..32`: `hit_dist: f32, hit_count: u32, closest_prim_index: u32, closest_prim_kind: u32`

Band center frequencies match `bevy-raytraced-audio`: `250 Hz / 1 kHz / 4 kHz`,
perceptual average `0.2 * low + 0.35 * mid + 0.45 * high`.

### 4.3 `gpu_wetness_rivulet_step.wesl`
- `@group(0) @binding(0)` `uniforms: WetnessStepUniforms` (`80 B`, uniform):
  - `0..16`: `step_params: vec4<f32>` (`dt_s, rain_intensity, base_drying_rate, max_substep_dt`)
  - `16..32`: `intake_rates: vec4<f32>` (`shoulder, chest, puddle_gain, clavicle_overflow_threshold`)
  - `32..48`: `flow_rates_a: vec4<f32>` (`sh_to_clav, ch_to_clav, clav_to_clv, clv_to_bodice`)
  - `48..64`: `flow_rates_b: vec4<f32>` (`clv_to_skirt, bodice_to_skirt, skin_evap, fabric_evap`)
  - `64..80`: `puddle_drain_rate: f32, element_count: u32, max_substeps: u32, flags: u32`
- `@group(0) @binding(1)` `states: array<WetnessElementGpu>` (`48 B` stride, `storage, read_write`):
  - `0..16`: `control_upper: vec4<f32>` (`sky_occlusion, face_exposure_mask, face_wetness, shoulder_wetness`)
  - `16..32`: `torso_channel: vec4<f32>` (`upper_chest_wetness, clavicle_pool, cleavage_channel_flux, bodice_wicking_level`)
  - `32..48`: `lower_meta: vec4<f32>` (`skirt_hem_wetness, ground_puddle_wetness, mean_body_wetness, rivulet_active`)
- `@group(0) @binding(2)` `counters: array<atomic<u32>>` (`16 B`, `storage, read_write`):
  - `[0]` processed_count, `[1]` active_rivulet_count, `[2]` saturated_garment_count, `[3]` sheltered_drying_count

Matches `bevy-weather-core` continuity flow (`shoulders + upper_chest -> clavicle_pool
-> cleavage_channel_flux -> bodice_wicking_level -> skirt_hem_wetness`). Overhead
`sky_occlusion` gates rainfall intake without freezing evaporation, and skin dries
faster than deeply wicked porous fabric. Supports WESL `@if(REDUCED_MOTION)`.

### 4.4 `gpu_token_swarm_compact.wesl`
- `@group(0) @binding(0)` `uniforms: TokenCompactUniforms` (`64 B`, uniform):
  - `0..16`: `camera_pos_max_dist: vec4<f32>` (`cam_x, cam_y, cam_z, max_draw_dist`)
  - `16..32`: `camera_fwd_min_cos: vec4<f32>` (`fwd_x, fwd_y, fwd_z, min_cos_half_fov`)
  - `32..48`: `box_half_extents: vec4<f32>` (`half_x, half_y, half_z, pad`)
  - `48..64`: `token_count, vertex_count, min_stack_count, flags` (`u32` each)
- `@group(0) @binding(1)` `tokens: array<TokenSwarmRecordGpu>` (`48 B` stride, `storage, read`)
- `@group(0) @binding(2)` `visible_indices: array<u32>` (`storage, read_write`)
- `@group(0) @binding(3)` `dispatch_args: array<atomic<u32>>` (`16 B`, `storage, read_write`):
  - `DrawIndirectArgs`: `[0]` vertex_count, `[1]` instance_count (exact compacted visible count), `[2]` first_vertex, `[3]` first_instance
- `@group(0) @binding(4)` `counters: array<atomic<u32>>` (`16 B`, `storage, read_write`):
  - `[0]` total_alive, `[1]` total_visible, `[2]` culled_dead, `[3]` culled_frustum

## 5. Multi-Backend Compilation Manifest

Verified offline via `naga 30.0.2` (`Capabilities::empty()`):

| Kernel | WGSL Bytes | SPIR-V Words | MSL Bytes | FNV-1a Digest |
| --- | ---: | ---: | ---: | --- |
| `gpu_rain_splash_sim` | 7,874 | 2,408 | 8,349 | `0x1d26229ef7e0fbca` |
| `gpu_acoustic_ray_batch` | 13,662 | 3,881 | 14,743 | `0x6d015141ac0b8b97` |
| `gpu_wetness_rivulet_step` | 12,695 | 2,943 | 13,433 | `0x51c4c593b52aad42` |
| `gpu_token_swarm_compact` | 6,315 | 1,974 | 7,108 | `0xf01b90196ff8bd7b` |

## 6. Verification Commands

```bash
CARGO_BUILD_JOBS=2 cargo metadata --offline --locked --format-version 1 > /dev/null
cargo fmt -p ef-gpu-compute-kernels -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-gpu-compute-kernels --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-gpu-compute-kernels
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-gpu-compute-kernels -- --nocapture
python3 scripts/check_wall.py
```

## 7. Deterministic Parallel ECS Scheduler (`crates/ef-gpu-ecs-swarms`)

`crates/ef-gpu-ecs-swarms/src/parallel_ecs_scheduler.rs` (`#![forbid(unsafe_code)]`,
`wasm32`-clean) pairs Bevy `0.20.1` `ComputeTaskPool` and `Query::par_iter_mut()`
with strict entity-ID-ordered reduction (`reduce_ordered_digest`) so replay and
multiplayer digests stay bit-for-bit identical between serial and multi-threaded runs.

- **Pure-Rust core (default features, zero Bevy)**:
  - `partition_chunks(total, chunk_size)` contiguous non-overlapping chunking.
  - Three deterministic per-entity kernels: `TokenSwarmWorkItem`, `WetnessWorkItem`,
    and `AcousticRayWorkItem`.
  - Three zero-`kani::assume` `#[cfg(kani)]` harnesses (`PARALLEL_ECS_KANI_HARNESS_COUNT = 3`):
    `verify_chunk_partition_conservation`, `verify_reduction_order_invariance`,
    and `verify_wetness_step_unit_bounded`.
- **Bevy `0.20.1` plugin (`--features bevy-plugin`)**:
  - `ParallelEcsSchedulerPlugin` with chained `ParallelEcsSystems`:
    `StepTokens -> StepWetness -> StepAcousticRays -> ReduceDigests`.
  - `Query::par_iter_mut().batching_strategy(BatchingStrategy::fixed(chunk_size))`
    across `ParallelTokenComponent`, `ParallelWetnessComponent`, and
    `ParallelAcousticRayComponent`.
  - Optional `parallel-native` feature enables `bevy/multi_threaded` on native hosts
    while keeping `bevy-plugin` clean on single-threaded `wasm32-unknown-unknown`.

### Measured CPU Scaling Benchmark (`dev` profile, Linux x86_64, CPU-only)

15 iterations per population (`chunk_size = 256`, `substeps = 8`), comparing serial
execution against `ComputeTaskPool` (`parallel-native`, 4 OS threads):

| Population | Serial `p50 / p95 / p99` (us) | Parallel 4T `p50 / p95 / p99` (us) | `p50` Speedup | Ordered Digest |
| ---: | ---: | ---: | ---: | --- |
| 1,000 | `704.1 / 1022.8 / 1199.7` | `433.6 / 1489.4 / 1929.6` | `1.62x` | `0x6980c651dd79927c` |
| 4,096 | `2761.5 / 3376.0 / 3918.4` | `994.8 / 1644.0 / 1726.9` | `2.78x` | `0x08233260c1316e79` |
| 10,000 | `6872.6 / 7207.9 / 7291.6` | `2278.5 / 2510.9 / 2637.0` | `3.02x` | `0x8ea5de7407a34eac` |

Single-threaded `bevy-plugin` fallback matches the identical digests at near-parity
overhead (`p50`: `662.7 -> 684.9 us`, `2753.0 -> 2815.7 us`, `6850.0 -> 7063.3 us`).

### Verification Gates (`ef-gpu-ecs-swarms`)

- `cargo fmt -p ef-gpu-ecs-swarms -- --check`: PASS
- `cargo clippy --offline -j 2 -p ef-gpu-ecs-swarms --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo clippy --offline -j 2 -p ef-gpu-ecs-swarms --features bevy-plugin --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-gpu-ecs-swarms`: PASS
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-gpu-ecs-swarms --features bevy-plugin`: PASS
- `cargo test --offline -j 2 -p ef-gpu-ecs-swarms --features bevy-plugin -- --nocapture`: PASS (38/38 passed, 0 failed)
- `cargo test --offline -j 2 -p ef-gpu-ecs-swarms --features parallel-native --test parallel_ecs_tests -- --nocapture`: PASS (4/4 passed, 0 failed)
- `python3 scripts/check_wall.py`: PASS (2352 file(s) scanned, 0 violations)
