# G110-G118 Performance Benchmark Suite and Fail-Closed JSON Ratchet

Expands `crates/ef-perf-bench-suite/` (`ef-perf-cli`, `#![forbid(unsafe_code)]`)
from 6 to **12 deterministic headless CPU benchmarks** covering `G110`-`G118`,
adds hard per-metric `p99_ms` budget caps (`BudgetCap` / `check_report_budgets`)
alongside differential baseline regression ratcheting, and documents the
optimization plan for live RTX 4090 Scene 15 GPU compute submit/readback
overhead.

No external crates were added. `Cargo.lock` adds only the 6 internal path
dependencies inside the `ef-perf-bench-suite` package stanza
(`bevy-binaural-dsp`, `bevy-raytraced-audio`, `ef-arena-ux`,
`ef-commander-lobby`, `ef-live-settings`, `ef-procedural-card-art`).

## 1. Measurement Methodology and Environment Separation

`HardwareClass` strictly prevents cross-tier comparison in the ratchet:

- **`HeadlessCi` (CPU only)**: deterministic simulation, parser, optics, audio
  DSP, synthesis, and UX resolver workloads timed with `std::time::Instant`.
  Not valid for GPU FPS sign-off (`is_valid_for_gpu_fps() == false`).
- **`DesktopRtGpu` (NVIDIA GeForce RTX 4090, Vulkan)**: separate measured GPU
  results from [`RTX4090_SCENES_14_15_VRAM_AND_COMPUTE_PROOF.md`](RTX4090_SCENES_14_15_VRAM_AND_COMPUTE_PROOF.md).

Never average, merge, or ratchet `HeadlessCi` CPU numbers against
`DesktopRtGpu` GPU numbers.

## 2. Full 12-Benchmark CPU Suite (`HeadlessCi`, `dev` Profile)

> **Build Profile Disclosure**: Numbers below were recorded inside
> `cargo test --offline -j 2 -p ef-perf-bench-suite -- --nocapture` under Rust
> `dev` profile (`[unoptimized + debuginfo]`) on Linux x86_64 (`warmup=1`,
> `iterations=3`, zero GPU context). No GPU timings are mixed into this table.
> Release (`-O3`) timings will be substantially faster.

| # | Benchmark | Crate | p50 (us) | p95 (us) | p99 (us) | max (us) | ops/s | Deterministic Digest |
| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | `draw_odds_query` | `ef-mtg-bot-ai` | 472.0 | 477.5 | 477.5 | 477.5 | 2123.6 | `0x58f78e248a2fe8d5` |
| 2 | `decklist_import_mtggoldfish` | `ef-decklist-import` | 2594.3 | 2672.6 | 2672.6 | 2672.6 | 382.3 | `0x3d610e016676ae75` |
| 3 | `corpus_verify_all` | `ef-mtg-corpus-verifier` | 10154.6 | 10195.9 | 10195.9 | 10195.9 | 98.4 | `0x22f6cbf71ec5e8eb` |
| 4 | `gemcut_round_brilliant_grade` | `bevy-gemcut-core` | 11419.2 | 11653.4 | 11653.4 | 11653.4 | 88.6 | `0x1b5acda28b2852e4` |
| 5 | `any_hair_groom_and_atlas` | `bevy-any-hair` | 29017.7 | 30701.3 | 30701.3 | 30701.3 | 34.0 | `0x4f7f42ed3a7ab843` |
| 6 | `commander_token_swarm_1024` | `ef-commander-chaos-simulator` | 14592.8 | 14603.3 | 14603.3 | 14603.3 | 69.2 | `0x7f073921f72c2359` |
| 7 | `g111_bvh_raytrace_2k` | `bevy-raytraced-audio` | 6538.0 | 6767.4 | 6767.4 | 6767.4 | 153.6 | `0xaa2facfe14ab77f5` |
| 8 | `g111_binaural_block_256_fdn8` | `bevy-binaural-dsp` | 3077.1 | 3109.0 | 3109.0 | 3109.0 | 324.7 | `0x47ae348b1e52c611` |
| 9 | `g112_vram_fps_estimator` | `ef-live-settings` | 5222.8 | 5257.8 | 5257.8 | 5257.8 | 191.4 | `0x3b11b4b185945e25` |
| 10 | `g114_procedural_asset_pack` | `ef-procedural-card-art` | 295409.3 | 296493.4 | 296493.4 | 296493.4 | 3.4 | `0xf468282413b176a2` |
| 11 | `g118_card_anatomy_explainer` | `ef-arena-ux` | 2792.7 | 2887.9 | 2887.9 | 2887.9 | 355.1 | `0x95e0eb942a448f25` |
| 12 | `g118_apnap_autopass_resolver` | `ef-commander-lobby` | 44.6 | 46.4 | 46.4 | 46.4 | 22163.3 | `0x2fba2cc77332dc78` |

Workload notes:
- `g111_bvh_raytrace_2k`: builds a 2,000-triangle stress BVH, casts 128
  Fibonacci-sphere `closest_hit` rays, and runs full box-room `trace_emitter`.
- `g111_binaural_block_256_fdn8`: initializes a `48 kHz`
  `BinauralSpatialProcessor` with 16 early taps + Hadamard FDN-8 reverb and
  processes 4 consecutive 256-sample blocks (1,024 stereo frames = `21.33 ms`
  audio duration in `3.08 ms` `dev` CPU, ~`6.9x` faster than real time).
- `g112_vram_fps_estimator`: 64 iterations x 5 `HardwarePreset` profiles
  running `recommend_settings(60)`, `recommend_settings(120)`, `estimate_vram`,
  and `estimate_fps` (1,280 evaluations total, ~`4.08 us` per full preset solve).
- `g114_procedural_asset_pack`: full cold synthesis + FIPS 180-4 SHA-256 digest
  of all 52 procedural rarity/mana/keyword/kinetic/weather assets (`256x256`
  RGBA8 weather textures dominate `dev` runtime; cache offline in asset manifest).
- `g118_card_anatomy_explainer`: 32 iterations x 2 dense Commander cards running
  Mana Font inline tokenization, oracle text-fit layout solving, and recursive
  22-mechanic explainer stack construction (~`43.6 us` per card spec).
- `g118_apnap_autopass_resolver`: 64 4-player APNAP turn/stack cycles mixing all
  four `AutoPassPolicy` modes (`0.70 us` per full 4-seat cycle).

## 3. Fail-Closed JSON Ratchet and Budget Caps

`ef_perf_bench_suite::ratchet` enforces two complementary fail-closed gates:

1. **Differential baseline ratchet (`compare_against_baseline`)**:
   - Rejects schema version mismatch, `HardwareClass` mismatch, empty baseline,
     duplicate or missing metric names, `NaN`/`Inf`/negative values, invalid
     percentile order (`p50 <= p95 <= p99 <= max`), deterministic digest drift,
     or any `p50_ms`/`p95_ms`/`p99_ms` regression exceeding `max_regression_pct`.
2. **Absolute `p99_ms` latency caps (`check_report_budgets`)**:
   - Accepts `&[BudgetCap { name, max_p99_ms }]`.
   - Fails closed with `RatchetError::BudgetExceeded`, `MissingMetric`,
     `SchemaMismatch`, `InvalidThreshold`, or metric validation errors.

## 4. Separate Real RTX 4090 Measurements (Scene 15 GPU Compute)

Copied verbatim from
[`RTX4090_SCENES_14_15_VRAM_AND_COMPUTE_PROOF.md`](RTX4090_SCENES_14_15_VRAM_AND_COMPUTE_PROOF.md)
(`NVIDIA GeForce RTX 4090`, Vulkan, `wgpu 30.0.2`, `driver: NVIDIA 620.85.02`).
**Not** combined with the CPU table above.

| Kernel (`DesktopRtGpu`) | Elements | Groups | Compile (ms) | Single-Shot GPU + Readback (ms) | CPU Ref (ms) | Parity Max Err | Leaked (B) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `gpu_rain_splash_sim` | 65,536 | 1,024 | 8.94 | 19.73 | 4.89 | 0.000002 | 0 |
| `gpu_acoustic_ray_batch` | 16,384 | 256 | 22.76 | 47.19 | 12.78 | 0.000005 | 0 |
| `gpu_wetness_rivulet_step` | 16,384 | 256 | 130.06 | 7.50 | 19.78 | 0.000000 | 0 |
| `gpu_token_swarm_compact` | 10,000 | 157 | 6.12 | 0.94 | 0.29 | 0.000000 | 0 |

## 5. Scene 15 GPU Compute Submit/Readback Overhead Optimization Plan

Three of four kernels (`rain_splash`, `acoustic_ray_batch`, `token_swarm_compact`)
measured slower than CPU in Scene 15 solely because Scene 15 performs a
**single-shot** command encode, queue submit, synchronous `device.poll(wait)`,
and full staging-buffer host readback for parity auditing. By contrast,
`gpu_wetness_rivulet_step` is already **2.64x faster** on GPU (`7.50 ms` vs
`19.78 ms`) even including synchronous readback.

Concrete optimization plan to eliminate host/driver overhead in runtime frames:

1. **Persistent ping-pong device buffers**: keep particle, wetness, acoustic
   ray, and token storage buffers resident in `DEVICE_LOCAL` VRAM across frames
   instead of re-uploading per dispatch.
2. **Eliminate synchronous host readback**: feed `gpu_token_swarm_compact`
   directly into `draw_indexed_indirect` and keep `gpu_rain_splash_sim` /
   `gpu_wetness_rivulet_step` buffers purely GPU-side for vertex/fragment passes.
3. **Double-buffered async readback ring (acoustic/telemetry only)**: for CPU
   audio coupling (`gpu_acoustic_ray_batch`), read frame `N - 2` asynchronously
   while frame `N` executes, removing `device.poll(wait)` stalls.
4. **Coalesced single command encoder**: batch all four compute passes into one
   compute pass/submit per frame with explicit storage barriers, amortizing
   Vulkan submit overhead from `4x` to `1x`.
5. **GPU timestamp queries**: add optional `TIMESTAMP_QUERY` profiling on
   adapters that support it to separate true on-GPU kernel duration from host
   submission and readback latency.
6. **Pre-compile and pipeline-cache WESL shaders**: persist `wgpu::PipelineCache`
   data offline so `gpu_wetness_rivulet_step` (`130.06 ms` cold compile) hits
   warm cache at startup.

## 6. Verification Summary

- `cargo fmt -p ef-perf-bench-suite -- --check`: PASS
- `cargo clippy --offline -j 2 -p ef-perf-bench-suite --all-targets -- -D warnings`: PASS (`0` warnings)
- `cargo test --offline -j 2 -p ef-perf-bench-suite -- --nocapture`: **8 passed, 0 failed, 0 ignored**
  - Unit (`ef-perf-cli`): `1/1` (`cli_definition_passes_debug_assert`)
  - Integration (`tests/perf_bench_suite_tests.rs`): `7/7` (all 12 benchmarks deterministic + ordered, baseline ratchet, regression/missing/hw/NaN/digest/schema fail-closed gates, hard `BudgetCap` gate, CLI round-trip)
  - Doc-tests: `0`
