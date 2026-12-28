# Viewport WGPU Bridge: Surface & Frame-Pacing Bounds

Pure-integer guards for WebGPU-safe surface dimensions, overflow-safe pixel
count sizing, and frame-pacing FPS / microsecond budgets in
`crates/ef-viewport-wgpu-bridge/src/surface_and_frame_pacing_bounds.rs`.

## Components

- **Surface dimension clamping & pixel counting (`clamp_surface_dim_pure`, `clamp_surface_size_pure`, `validate_surface_size_pure`, `checked_surface_pixel_count_pure`)**:
  Enforces `MIN_SURFACE_DIM..=MAX_SURFACE_DIM` (`1..=8_192`) and exact
  overflow-checked `u64` pixel count (`<= 67_108_864`).
- **Frame-pacing budget clamping (`clamp_target_fps_pure`, `frame_budget_us_for_fps_pure`, `is_frame_within_pacing_budget_pure`)**:
  Bounds target FPS inside `MIN_TARGET_FPS..=MAX_TARGET_FPS` (`15..=240`,
  default `60`) with anti-monotonic integer microsecond budgets.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_surface_dims_and_pixel_count_bounded`
- `proof_frame_pacing_fps_and_us_budget_monotonic`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-viewport-wgpu-bridge -- --check`
- `cargo clippy -p ef-viewport-wgpu-bridge --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-viewport-wgpu-bridge --offline --locked -j 2`
- `cargo test -p ef-viewport-wgpu-bridge --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
