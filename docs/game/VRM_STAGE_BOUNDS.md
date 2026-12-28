# VRM Stage Camera & Light Cap Bounds

Module: `ef_vrm_stage::stage_camera_and_light_bounds`

## Invariants

1. **Camera distance bounds (`500..=30_000` mm)**:
   - `clamp_stage_camera_distance_mm_pure` idempotently clamps camera distance between `0.5 m` and `30.0 m` (`DEFAULT_STAGE_CAMERA_DISTANCE_MM = 4_500`).
2. **Camera FOV bounds (`200..=950` decidegrees)**:
   - `clamp_stage_camera_fov_ddeg_pure` idempotently clamps vertical FOV between `20.0 deg` and `95.0 deg` (`DEFAULT_STAGE_CAMERA_FOV_DDEG = 450`).
   - `validate_stage_camera_params_pure` fails closed on any out-of-bounds parameter.
3. **Active stage-light cap bounds (`active <= MAX_STAGE_LIGHTS`)**:
   - `clamp_stage_light_cap_pure` clamps light caps into `1..=16` (`DEFAULT_STAGE_LIGHT_CAP = 8`).
   - `StageLightPoolState::{acquire_one_pure, release_one_pure}` enforce cap and zero-underflow invariants atomically.

## Verification

- Integration tests cover distance/FOV clamping, validation failures, and full light-pool acquire/release cycles.
- `VRM_STAGE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify camera idempotence and light-pool bounds.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
