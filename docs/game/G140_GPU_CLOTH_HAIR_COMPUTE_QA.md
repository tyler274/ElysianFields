# G140.60 -- GPU Cloth/Hair Compute Dispatch and CPU-Fallback Contract QA

Pure-CPU contract QA for `ef-gpu-cloth-hair-compute` verifying WebGPU dispatch sizing,
overflow-safe buffer byte limits, uniform ABI encoding, shader ABI reflection via `naga`,
and deterministic CPU fallback invariants without initializing live GPU hardware.

## Added Tests

File: `crates/ef-gpu-cloth-hair-compute/tests/g140_gpu_cloth_hair_compute_qa_tests.rs`

1. `workgroup_dispatch_budget_and_buffer_overflow_contracts`: verifies zero and oversized
   workgroup clamping, exact WebGPU per-dimension limit boundaries, hair strand/segment caps,
   canonical Scenes 7 and 8 dispatch/buffer budget math, and overflow/cap fail-closed errors.
2. `uniform_abi_byte_layouts_and_shader_contracts`: verifies `ClothUniformsGpu` and
   `HairUniformsGpu` little-endian byte layouts, positive finite sub-step `dt_secs`,
   non-zero sub-step/iteration counts, and pure-`naga` ABI reflection for both WGSL kernels.
3. `cpu_fallback_rejects_zero_frames_and_is_deterministic_scene7`: verifies zero-frame
   rejection, bit-identical multi-run digests, zero pinned-hem drift, zero NaN/leak counts,
   and `Scene7ClothResult` JSON roundtrip parity.
4. `cpu_fallback_rejects_zero_frames_and_is_deterministic_scene8`: verifies zero-frame
   rejection, bit-identical multi-run digests, unit tangent bound, zero root drift, zero
   NaN/leak counts, and `Scene8HairResult` JSON roundtrip parity.
