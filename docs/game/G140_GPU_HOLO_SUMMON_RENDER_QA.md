# G140.61 GPU Holo Summon Render QA

## Scope

Adds pure-CPU/config integration QA
(`crates/ef-gpu-holo-summon-render/tests/g140_gpu_holo_summon_render_qa_tests.rs`) without
initializing live GPU hardware:

- **Shader & uniform bounds**: validates `validate_scene11_shader`, binding count and uniform
  byte size, `validate_capture_dims` fail-closed guards, `workgroup_dispatch_2d`, and
  `HoloSummonUniforms::validate` rejecting zero dimensions and `NaN` intensity.
- **Pass/layer/opacity budgets**: confirms frame-budget clamping and exact time conservation
  (`granted_us + deferred_us == requested`), foil bloom layer caps (`granted + rejected == req`),
  and Porter-Duff basis-point opacity clamping (`0..=10_000`).
- **Deterministic CPU reference**: confirms `render_scene11_cpu_reference` yields bit-exact,
  finite HDR and RGBA pixels across repeated passes.
