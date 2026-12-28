# Bevy 0.20.1 RenderApp GPU Compute Pipeline (`DAB-1850`)

## Overview

This document specifies the Bevy `0.20.1` `Extract -> Prepare -> RenderGraph ComputeNode -> GPU Instancing` pipeline implemented across `ef-gpu-ecs-swarms` (`EfGpuSwarmRenderPlugin`) and `ef-bevy-renderer` (`swarm_compute`).

The pipeline connects the bounded 4-archetype Structure-of-Arrays (SoA) simulation (`GpuSubEcs`) to Bevy `0.20.1`'s schedule-based `RenderApp`, `ExtractSchedule`, `Render` (`RenderSystems::Prepare`), and `RenderGraph` (`RenderGraphSystems::Render`) while preserving deterministic CPU fallback on headless CI and `wasm32-unknown-unknown` builds without a `RenderApp`.

## Pipeline Stages

1. **Main World (`Update`)**
   - `EfGpuTokenSwarmPlugin` reconciles coalesced `TokenSwarmBucket` entities into bounded `GpuSubEcs` proxy slots (`TokenSwarm`, `VfxAuraParticle`, `FoilBurstShard`, `StrandProxy`).
   - When `RenderApp` is absent, `EfGpuSwarmRenderPlugin` stays in `SwarmExecutionBackend::CpuSoaFallback` and publishes packed `GpuSwarmDispatchPlan` / `SwarmFrameStatGpu` summaries directly from the CPU SoA step with zero panics.

2. **Extract (`ExtractSchedule`)**
   - Guarded by `app.get_sub_app_mut(RenderApp)`.
   - `extract_swarm_frame_to_render_world` reads `GpuSubEcsResource` from `MainWorld` via `Extract<Option<Res<GpuSubEcsResource>>>`.
   - Reuses the pre-allocated `ExtractedSwarmFrame::instances` buffer (`Vec::clear()` without releasing capacity) and packs live SoA rows into `SwarmInstanceGpu` records.
   - Rejects any non-finite (`NaN`/`Inf`) lane before enqueueing GPU work.

3. **Prepare (`Render`, `RenderSystems::Prepare`)**
   - `prepare_swarm_gpu_buffers` encodes `GpuSwarmDispatchPlan` (64 bytes), `SwarmFrameStatGpu` (48 bytes), and `SwarmInstanceGpu` arrays (48 bytes per element) into deterministic little-endian byte representations for upload to device storage/uniform buffers.
   - Zero-population frames emit `step_groups_x = 0`, `compact_groups_x = 0`, and `draw_instance_count = 0` so downstream compute and draw stages perform zero work.

4. **RenderGraph Compute Nodes (`RenderGraph`, `RenderGraphSystems::Render`)**
   - Bevy `0.20.1` replaced legacy `RenderLabel` nodes with schedule-based `RenderGraph` `SystemSet` ordering.
   - `SwarmComputeNodeLabel` chains three ordered compute/render sets inside `RenderGraphSystems::Render`:
     - `SwarmComputeNodeLabel::SwarmStep` -> shader `gpu_ecs_swarm_step` (entry `cs_gpu_ecs_swarm_step`, workgroup size `64`).
     - `SwarmComputeNodeLabel::PingPongCompact` -> shader `gpu_ecs_pingpong_compact` (entry `cs_gpu_ecs_pingpong_compact`, workgroup size `64`).
     - `SwarmComputeNodeLabel::InstancedDraw` -> indirect instanced draw driven by compacted live counters (`DrawIndirectArgs`).

5. **GPU Instancing & Read-Back Discipline**
   - No per-frame GPU-to-CPU read-back occurs inside the frame loop.
   - Fixed 48-byte telemetry records (`SwarmFrameStatGpu` / `FrameStatGpu`) append into `FrameStatRing` and are bulk-read only at capture or shutdown.

## Buffer Alignment Invariants

All GPU-facing structs use `#[repr(C, align(16))]` and compile-time `size_of % 16 == 0` assertions:

| Struct | Size (bytes) | Align (bytes) | WGSL / Contract Mirror |
| --- | ---: | ---: | --- |
| `SwarmInstanceGpu` | `48` | `16` | `SwarmParticleGpu` (`gpu_ecs_swarm_step.wgsl`, `gpu_ecs_pingpong_compact.wgsl`) |
| `SwarmFrameStatGpu` | `48` | `16` | `FrameStatGpu` (`FrameStatRing` little-endian record) |
| `GpuSwarmDispatchPlan` | `64` | `16` | Indirect dispatch + draw metadata header (`workgroup_size = 64`) |

Workgroup dispatch counts use overflow-free `ceil_div_checked(live_count, WORKGROUP_SIZE_1D)`:
- `live_count == 0` -> `0` groups (stage skipped).
- `live_count == 100_000` -> `1563` groups (`1563 * 64 = 100_032 >= 100_000`, `1562 * 64 = 99_968 < 100_000`).

## Headless Fallback Contract

`EfGpuSwarmRenderPlugin::build` always checks:

```rust
let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
    // Headless CI / MinimalPlugins path: CPU SoA step remains authoritative.
    return;
};
```

- Under `MinimalPlugins` (no `RenderApp`), `SwarmRenderBridgeState::backend` is `SwarmExecutionBackend::CpuSoaFallback`, `render_graph_registered` is `false`, and `app.update()` steps cleanly with zero panics.
- Under a full windowed app or a test harness registering `RenderApp` (`SubApp`), `backend` is `SwarmExecutionBackend::RenderAppCompute`, `render_graph_registered` is `true`, and `ExtractSchedule` -> `RenderSystems::Prepare` -> `RenderGraphSystems::Render` execute in deterministic order.

## `AsyncComputeTaskPool` Scheduling (`ef-bevy-renderer`)

`ef-bevy-renderer::swarm_compute` batches `SwarmInstanceGpu` packing, finite-lane validation, and FNV-1a batch digesting across `bevy::tasks::AsyncComputeTaskPool`:

- Partitions input slices into fixed-size deterministic chunks (default `2048` instances per batch).
- When `AsyncComputeTaskPool::try_get()` is initialized (native multi-threaded apps), dispatches chunks through `pool.scope(...)`, then merges per-batch results strictly in chunk index order so outputs are bit-for-bit deterministic across thread counts.
- When `AsyncComputeTaskPool::try_get()` returns `None` (headless CI apps without `TaskPoolPlugin`) or on single-threaded `wasm32-unknown-unknown`, executes the exact same chunk closures inline in index order.
- Publishes `SwarmComputeTelemetry` tracking batch counts, pool usage, packed instances, workgroups dispatched, skipped zero-work batches, finite validation rejections, and conservation verification counts.

## Verification Gates

- `CARGO_BUILD_JOBS=2 cargo fmt -p ef-gpu-ecs-swarms -p ef-bevy-renderer --check`
- `CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-gpu-ecs-swarms --features bevy-plugin --all-targets -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-bevy-renderer --all-targets -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-gpu-ecs-swarms --features bevy-plugin`
- `CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-bevy-renderer`
- `CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-gpu-ecs-swarms -p ef-bevy-renderer`
