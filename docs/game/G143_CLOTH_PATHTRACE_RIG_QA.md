# G143 Cloth, Path-Tracing BVH, and Rig Animation QA

## Scope
Audited and added targeted regression QA across:
- `crates/ef-cloth-hair-sim`
- `crates/ef-render-pathtrace`
- `crates/ef-rig-anim`

Zero `Cargo.toml` or `Cargo.lock` edits.

## Bugs Found and Fixed
1. `crates/ef-render-pathtrace/src/bvh.rs` (`Aabb::intersect`):
   Guarded against empty/inverted boxes (`min > max`), non-finite bounds, invalid
   rays (`!ray.is_valid()`), and non-finite/`< t_min` `max_t` by returning `false`.
   Previously, `Aabb::EMPTY` or `NaN` rays could return `true` (false slab hit)
   because `f32::max(t_enter, NaN)` preserves `t_enter`.
2. `crates/ef-render-pathtrace/src/bvh.rs` (`Triangle::intersect`):
   Added `!v.is_finite()` check alongside `v < 0.0 || u + v > 1.0` so a `NaN`
   barycentric `v` cannot bypass bounds checks and propagate into hits.

## Regression Suites Added
- `crates/ef-cloth-hair-sim/tests/g143_cloth_hosiery_qa.rs` (3 tests):
  pinned vertex invariance, bad gravity/substep rejection, capsule contact
  finiteness, triangle area stretch and hosiery/fishnet optical sanitization,
  and IPC barrier/denier bounds.
- `crates/ef-render-pathtrace/tests/g143_pathtrace_bvh_qa.rs` (3 tests):
  `Aabb::EMPTY` and non-finite ray rejection, ReSTIR reservoir and MIS
  non-finite sanitization, and NRC firefly clamping + LRU eviction.
- `crates/ef-rig-anim/tests/g143_rig_anim_qa.rs` (3 tests):
  degenerate/non-finite vector and quaternion normalization/slerp guards,
  humanoid skeleton validation and finite FK solve, and integer joint/chain/spring
  clamp bounds.
