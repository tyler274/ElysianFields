# G143 Cloth Compute, Holo Summon, and AVBD Cloth QA

## Scope
Audited and added targeted regression QA across:
- `crates/ef-gpu-cloth-hair-compute`
- `crates/ef-gpu-holo-summon-render`
- `crates/avian-avbd-cloth`

Zero `Cargo.toml` or `Cargo.lock` edits. Zero production bugs required modification.

## Regression Suites Added
- `crates/ef-gpu-cloth-hair-compute/tests/g143_cloth_hair_compute_qa.rs` (3 tests):
  workgroup dispatch clamping and fail-closed overflow checks, strand/segment and
  buffer byte ceilings, cloth/hair shader ABI verification, and deterministic
  zero-leak Scene 7 and Scene 8 CPU fallbacks.
- `crates/ef-gpu-holo-summon-render/tests/g143_gpu_holo_summon_qa.rs` (3 tests):
  holo pass-budget allocation conservation, foil/bloom layer stack caps, integer
  Porter-Duff opacity blending, non-finite uniform and capture dimension
  rejections, shader validation, and deterministic zero-leak CPU fallback showcase.
- `crates/avian-avbd-cloth/tests/g143_avbd_cloth_qa.rs` (3 tests):
  AVBD grid-panel stepping stability and non-finite `dt` handling, soft-tissue
  jiggle chain safety resets on `NaN`/`Inf`/negative/large `dt`, and monotonic
  capped wet-hosiery coupling bounds.
