# G140.349 Audit and Hardening: `ef-bevy-renderer`

Pure-ASCII audit and hardening of `crates/ef-bevy-renderer/src/` covering camera/projection non-finite guards, profiler overflow/NaN safety, zero-viewport plugin initialization, tier fallback invariants, and pure-ASCII source hygiene.

## Findings & Fixes

1. **Non-finite camera & aspect-ratio guards (`src/extraction.rs`, FIXED)**:
   - Previously `build_camera_view_proj` only called `aspect.max(0.1)` (letting `f32::INFINITY` produce a zero-scale projection matrix) and passed non-finite `eye`/`look_at` coordinates into `dot3`, propagating `NaN`/`Inf` into `camera_view_proj`.
   - Added `sanitize_vec3` and finite `aspect` clamping (falling back to `CommanderCameraRig::default()` coordinates and `16.0 / 9.0` aspect) in both `build_camera_view_proj` and `extract_frame_to_double_buffer`.
2. **Profiler frame-sum overflow & `NaN` quantile (`src/profiler.rs`, FIXED)**:
   - `GpuTimestampProfiler::record_frame` validated individual samples but let `total_ms += value_ms` overflow to `f32::INFINITY`; it now rejects non-finite sums with `RendererError::InvalidTimingSample` before mutating frame counts.
   - `percentile_sorted` previously let `f32::NAN` bypass `.clamp(0.0, 1.0)`; it now explicitly maps non-finite quantiles to `0.0`.
3. **Zero-viewport aspect ratio (`src/plugin.rs`, FIXED)**:
   - Clamped both `self.width` and `self.height` via `.max(1)` in `EfRendererPlugin::build` before computing `RendererFrameConfig::aspect_ratio` so zero-width configs never store `0.0` aspect ratio.
4. **Pure-ASCII source hygiene (`src/extraction.rs`, `src/graph.rs`, `src/restir.rs`, FIXED)**:
   - Replaced 5 non-ASCII comment characters (`U+00D7`, `U+00E9`, `U+00B1`) with pure ASCII equivalents (`x`, `e`, `+/-`). All 10 `src/*.rs` files are now 100% pure ASCII with `#![forbid(unsafe_code)]`.
5. **Fallback & ReSTIR clamping verified (PASS)**:
   - `select_upscaler_for_platform` forces `ActiveUpscalerKind::SvgfTaaFallback` on `HeadlessCi`, `SoftwareWebGpu`, and `BrowserWebGpuPbr` with ray reconstruction and frame generation disabled.
   - `RestirPtEnhancedConfig::clamp_jacobian` fails closed to `0.0` on `NaN`/`Inf` and bounds finite values to `max_jacobian_clamp`.

## Files Changed

- `crates/ef-bevy-renderer/src/extraction.rs`: `sanitize_vec3`, finite `aspect` guard, ASCII doc comments.
- `crates/ef-bevy-renderer/src/profiler.rs`: frame-sum finiteness check in `record_frame`, `NaN` quantile guard in `percentile_sorted`.
- `crates/ef-bevy-renderer/src/plugin.rs`: `self.width.max(1)` / `self.height.max(1)` for initial `aspect_ratio`.
- `crates/ef-bevy-renderer/src/graph.rs` & `src/restir.rs`: ASCII doc comments.
- `crates/ef-bevy-renderer/tests/g140_bevy_renderer_audit_tests.rs`: 3 regression tests covering all fixes and fallback invariants.
- `docs/game/G140_BEVY_RENDERER_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-bevy-renderer -- --check`: PASS
- `cargo clippy -j 2 -p ef-bevy-renderer --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 35.26s)
- `cargo test -j 2 -p ef-bevy-renderer --lib --test g140_bevy_renderer_audit_tests --test g140_bevy_renderer_qa_tests --offline --locked`: PASS (6/6: lib 0/0, `g140_bevy_renderer_audit_tests` 3/3 [0.01s], `g140_bevy_renderer_qa_tests` 3/3 [0.02s]; build 3m 46s)
- `python3 scripts/check_wall.py`: PASS (`3292 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=126 src_all_ascii=True`)
