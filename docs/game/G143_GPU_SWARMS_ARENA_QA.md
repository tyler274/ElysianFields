# G143 GPU Path-Trace, Swarms, and Arena Verifier QA

## Scope
Audited and added targeted regression QA across:
- `crates/ef-gpu-pathtrace-tabletop`
- `crates/ef-gpu-ecs-swarms`
- `crates/ef-gpu-arena-verifier`

Zero `Cargo.toml` or `Cargo.lock` edits. Zero production bugs required modification.

## Regression Suites Added
- `crates/ef-gpu-pathtrace-tabletop/tests/g143_gpu_pathtrace_budgets_qa.rs` (3 tests):
  capture dimension and 2D workgroup dispatch bounds, ReSTIR M-cap/bounce clamping,
  overflow-safe VRAM tile-buffer alignment and budget caps, and deterministic CPU
  fallback showcase finiteness.
- `crates/ef-gpu-ecs-swarms/tests/g143_gpu_swarms_indirect_qa.rs` (3 tests):
  overflow-free `ceil_div_checked`, indirect compute/draw LE-byte round-trip and
  zero-work skip, ping-pong bank swap and disjointness validation, bucket
  conservation, and batch dispatch cap checks.
- `crates/ef-gpu-arena-verifier/tests/g143_gpu_arena_verifier_qa.rs` (3 tests):
  double-free/use-after-free/wrong-arena/zero-len/unaligned/transient-leak
  rejections, hosiery uniform 16-byte alignment and zero-padding audit,
  per-profile tier budget enforcement, and deterministic zero-leak/zero-growth
  showcase soak verification.
