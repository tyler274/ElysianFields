# G140.377 Audit: `bevy-raytraced-audio`

## Scope
- Crate: `crates/bevy-raytraced-audio/src/`
- Branch: `feat/g140-bevy-raytraced-audio-audit`
- Files updated:
  - `crates/bevy-raytraced-audio/src/math.rs`
  - `crates/bevy-raytraced-audio/src/bvh.rs`
  - `crates/bevy-raytraced-audio/src/tracer.rs`
  - `crates/bevy-raytraced-audio/src/lib.rs`
- Tests added:
  - `crates/bevy-raytraced-audio/tests/g140_bevy_raytraced_audio_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs`
  - All 7 zero-escape `#[cfg(kani)]` harnesses in `src/kani_proofs.rs` and `src/spatial_binaural_room_bounds.rs` untouched
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits
  - Zero new duplicate hash, PRNG, or math helpers

## Findings & Fixes
1. **NaN false-positive hit in `Aabb::intersect_ray` (`src/math.rs`)**
   - Struct-literal `Ray` values containing `NaN` in `origin` or `dir` bypassed `Ray::new` sanitization and caused `tmin.max(NaN)` to yield a false-positive `Some(0.0)` hit. Added explicit `ray.origin.is_finite()` and `ray.dir.is_finite()` guards.
2. **Unbounded hit buffer and translate overflow in `AcousticBvh` (`src/bvh.rs`)**
   - `all_hits_sorted` previously pushed every ray-triangle intersection before sorting and truncating to `max_hits`. Replaced with bounded `O(max_hits)` tracking that dynamically tightens `t_limit` during traversal and rejects non-finite rays/bounds.
   - `AcousticTriangle::translate` now sanitizes updated vertices so repeated huge translations cannot propagate `Inf`.
   - `AcousticBvh::rebuild` uses `n.saturating_mul(2)` when reserving nodes.
3. **Missing OOM/DoS ray & distance caps (`src/tracer.rs`, `src/lib.rs`)**
   - Added and re-exported `MAX_OCCLUSION_CONE_RAYS = 128`, `MAX_OCCLUSION_HITS_PER_RAY = 64`, `MAX_REFLECTION_RAYS = 1_024`, `MAX_ROOM_PROBE_RAYS = 1_024`, `MAX_SURFACE_HITS = 256`, and `MAX_TRACE_DISTANCE_M = 100_000.0`.
   - Enforced all upper bounds and finiteness checks (`occlusion_cone_radius_m`, `surface_hit_threshold`, `max_distance_m`, `room_probe_max_dist_m`) in `AcousticConfig::validate()` and defensively clamped them in `probe_room`, `trace_frame`, `trace_emitter`, `segment_transmission`, `trace_cone_occlusion`, and `trace_early_reflections` for deserialized configs.
   - Guarded `distance_m` overflow in `trace_emitter` so extreme emitter/listener coordinates return a finite `distance_m` and trigger the out-of-range early exit cleanly.

## Verified Notes
- All 8 `src/*.rs` files are strictly pure ASCII with zero `.unwrap()`, `.expect()`, or `panic!`.
- Energy conservation in `src/material.rs` and pure-integer ITD/ILD/energy guards in `src/spatial_binaural_room_bounds.rs` remain airtight.
