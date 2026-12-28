# G144 Solari, Shader Lab, Scene Studio, and Upscaler Deep Audit

Scope: `ef-scene-studio`, `ef-shader-lab`, `ef-solari-lighting`, and
`ef-upscaler-framegen-bridge`.

## Findings and Targeted Fixes

1. **`ef-upscaler-framegen-bridge/src/framegen.rs` (`estimate_end_to_end_latency_ms`)**
   - Sanitized direct-caller `base_render_ms` and `upscale_ms` inputs so
     non-finite or negative timings clamp to `0.0`, while preserving `inf`
     propagation on finite arithmetic overflow so `plan_frame_generation`
     continues to fail closed with `UpscalerError::NonFiniteValue`.

2. **Audit-clean crates**
   - `ef-scene-studio`: pure-integer timeline/preset/FOV bounds, gizmo
     non-finite delta & negative snap-step rejection, quaternion collapse
     guard, and `MIN_GIZMO_SCALE` floor verified.
   - `ef-shader-lab`: DLSS 5 16-byte uniform alignment, semantic class bounds,
     style-lock BPS cap, spatial halving ban, and embedded shader catalog
     validation verified.
   - `ef-solari-lighting`: DLSS 5 policy scalar validator, mobile/WebGPU
     `NativePbrFallback`, and PSR guide-buffer finiteness/depth validation
     verified.

## Added QA Suites

- `crates/ef-scene-studio/tests/g144_scene_studio_audit_qa.rs`
- `crates/ef-shader-lab/tests/g144_shader_lab_audit_qa.rs`
- `crates/ef-solari-lighting/tests/g144_solari_lighting_audit_qa.rs`
- `crates/ef-upscaler-framegen-bridge/tests/g144_upscaler_framegen_audit_qa.rs`

## Verification

Offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):

- `cargo fmt -p ef-scene-studio -p ef-shader-lab -p ef-solari-lighting -p ef-upscaler-framegen-bridge -- --check`: PASS
- `cargo clippy --offline --locked -j 2 -p ef-scene-studio -p ef-shader-lab -p ef-solari-lighting -p ef-upscaler-framegen-bridge --all-targets -- -D warnings`: PASS (0 warnings, `1.62s`)
- `cargo test --offline --locked -j 2 -p ef-scene-studio -p ef-shader-lab -p ef-solari-lighting -p ef-upscaler-framegen-bridge --lib --tests`: PASS (`178/178`)
  - `ef-scene-studio`: `28/28`
  - `ef-shader-lab`: `60/60`
  - `ef-solari-lighting`: `50/50`
  - `ef-upscaler-framegen-bridge`: `40/40`
- `python3 scripts/check_wall.py`: PASS (`4025 file(s) scanned, 0 violations`)
- Clean-room and pure-ASCII scan: PASS (`6 files, 0 violations`)
