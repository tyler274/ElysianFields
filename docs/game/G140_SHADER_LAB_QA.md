# `ef-shader-lab` `naga 30.0.2` Parity and ABI QA

Integration QA summary for `crates/ef-shader-lab/tests/g140_shader_lab_qa_tests.rs`.

## Verified Contracts

- **Multi-backend `naga 30.0.2` parity**: validates all 9 WGSL catalog shaders, cloth/hair compute shaders, and both DLSS 5 neural PT shaders across `WGSL`, `SPIR-V` (`0x0723_0203` magic header), and `MSL` (`metal_stdlib`), and verifies repeat `run_shader_lab_showcase()` digest determinism.
- **WESL module hygiene and permutation determinism**: verifies all 6 WESL modules are pure ASCII and pass `verify_wesl_syntax_hygiene`, and all 32 feature permutations (`4` entry modules x `8` flags) validate across WGSL, SPIR-V, and MSL with deterministic `suite_digest`.
- **ABI layout and fail-closed error gates**: confirms `UNIFIED_PATH_RESERVOIR_BYTES == 64` (enhanced ReSTIR PT unified path reservoir) via `verify_unified_path_reservoir_layout`, verifies `verify_hosiery_uniform_layout`, checks 16-byte alignment across reflected uniform bindings, asserts `StructNotFound` on missing struct names, and rejects malformed WGSL syntax, duplicate bindings, and non-portable `wgpu_ray_query` extensions.
