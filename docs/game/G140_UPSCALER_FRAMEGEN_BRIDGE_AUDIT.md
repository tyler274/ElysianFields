# G140.532 Audit Report: `ef-upscaler-framegen-bridge`

## Scope

Deep code, logic, security, and clean-room audit of
`crates/ef-upscaler-framegen-bridge`:
- All 8 source files under `src/` inspected (`lib.rs`, `error.rs`,
  `backend.rs`, `framegen.rs`, `jitter.rs`, `report.rs`,
  `streamline_dlss5.rs`, `bevy_plugin.rs`).
- Both existing zero-escape Kani harnesses in `src/streamline_dlss5.rs` left
  intact.
- Pure-Rust, `#![forbid(unsafe_code)]`, default features only.

## Findings and Fixes

1. **HIGH - Incomplete invariant validation in `validate_restir_policy`**
   (`src/jitter.rs`):
   - Previously allowed contradictory combinations: mismatched `dlss_rr_active`
     vs `backend`, `WasmTemporal` with a mode other than `DisabledWebGpu` when
     `restir_enabled == false`, `OptInManyLight` with `restir_enabled == false`,
     and `OptInNonDlssBackend` paired with `DlssRayReconstruction`.
   - Fix: enforced exact consistency across `dlss_rr_active`, `backend`, `mode`,
     and `restir_enabled` while preserving acceptance of all outputs produced by
     `resolve_restir_policy`.

2. **MEDIUM - Non-finite latency overflow in `plan_frame_generation`**
   (`src/framegen.rs`):
   - Extreme finite inputs (such as `base_render_ms = f32::MAX` and
     `upscale_ms = f32::MAX`) passed `validate_timing` and overflowed to `+inf`
     in `estimated_latency_ms`.
   - Fix: reject non-finite `estimated_latency_ms` with
     `UpscalerError::NonFiniteValue` before returning `FrameGenPlan`.

## Non-Blocking Observations

- `validate_common_constants` (`src/streamline_dlss5.rs`) enforces non-zero
  viewport dimensions without a `MAX_DIMENSION_PX` upper bound; left unchanged
  to avoid altering the `Copy` `StreamlineBridgeError` enum surface.
- `report.rs` uses `.expect(...)` strictly inside the deterministic showcase
  builder; `bevy_plugin.rs` uses `.expect(...)` strictly in `Default`.
- All 8 `src/*.rs` files are pure ASCII with crate-root
  `#![forbid(unsafe_code)]` and zero forbidden tokens.

## Verification

- Regression tests added in
  `tests/g140_upscaler_framegen_bridge_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
