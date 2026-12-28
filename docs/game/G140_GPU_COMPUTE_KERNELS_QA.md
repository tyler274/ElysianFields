# G140.63 -- GPU Compute Kernels ABI, Workgroup, and CPU-Fallback Contract QA

Pure-CPU contract QA for `ef-gpu-compute-kernels` verifying WebGPU workgroup dispatch
bounds, 48-byte storage record ABI layouts, uniform serialization, offline `naga` kernel
manifest validation, token swarm compaction accounting, and deterministic CPU fallback
behavior across all four compute kernels without initializing live GPU hardware.

## Added Tests

File: `crates/ef-gpu-compute-kernels/tests/g140_gpu_compute_kernels_qa_tests.rs`

1. `workgroup_dispatch_bounds_and_tile_partition_conservation`: checks `ceil_div`,
   `dispatch_groups_for`, per-axis `validate_dispatch_dims_pure` and
   `clamp_dispatch_dims_pure`, non-power-of-two `tile_partition_range_pure` coverage
   conservation, and 48-byte storage buffer sizing across all kernels.
2. `pod_abi_48_byte_layouts_and_uniform_serialization_contracts`: checks exact compile-time
   `size_of` / `BYTE_SIZE` invariants (including 48-byte `RainParticleGpu`,
   `WetnessElementGpu`, `TokenSwarmRecordGpu`, and `AcousticAabbGpu`), uniform LE byte
   encoding headers, and deterministic offline `validate_all_kernels()` manifest parity.
3. `cpu_fallback_compaction_swarm_and_step_determinism`: checks `compact_token_swarm_cpu`
   alive/dead/frustum/visible accounting and indirect `dispatch_args`, plus bit-identical
   determinism and bounded outputs for `step_rain_splash_cpu`, `step_wetness_rivulet_cpu`,
   and `trace_acoustic_ray_batch_cpu`.
