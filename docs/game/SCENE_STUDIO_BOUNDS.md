# Scene Studio Timeline and Preset Bounds

This document summarizes the deterministic bounds enforced by
`ef_scene_studio::studio_timeline_and_preset_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown`.

2. **Scene Timeline Duration Clamping**
   - Reuses `SCENE_DOC_SCHEMA_VERSION`.
   - `clamp_timeline_ms_pure` and `validate_timeline_ms_pure` enforce
     `0 <= duration_ms <= MAX_TIMELINE_MS (300_000)`.

3. **Preset-Slot Index Bounds**
   - `validate_preset_slot_pure` enforces `1 <= preset_count <= MAX_PRESETS (256)`
     and `preset_index < preset_count`.
   - `clamp_preset_slot_pure` guarantees the clamped index is strictly less
     than the clamped preset count.

4. **Camera FOV Decidegree Clamping**
   - `clamp_camera_fov_ddeg_pure` and `validate_camera_fov_ddeg_pure` enforce
     `200 <= fov_ddeg <= 950` (`20.0..=95.0` degrees, default `45.0`).

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_timeline_duration_and_camera_fov_bounds`
     - `kani_preset_slot_index_bounds_exact`
