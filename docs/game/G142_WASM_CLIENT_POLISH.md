# Wave G142 Browser WASM Client Polish (`DAB-3017`)

Targeted audit and polish of `ef-wasm-web-client` on branch
`feat/g142-wasm-client-polish` (base `a48193a7`). Zero `Cargo.toml` or
`Cargo.lock` edits were made.

## Summary of Changes

1. `crates/ef-wasm-web-client/src/web_runtime_polish.rs` (re-exported via
   `src/lib.rs`, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII):
   - `WebIsolationStatus` and `evaluate_isolation_status`: reports COOP/COEP
     `crossOriginIsolated` and `SharedArrayBuffer` readiness with explicit
     header remediation when degraded.
   - `GraphicsBackendChoice` and `select_graphics_backend`: distinguishes
     `WebGpu`, `WebGl2FallbackFromWebGpu`, `WebGl2Only`, and `Unavailable` with
     ASCII status messages.
   - `clamp_device_pixel_ratio`: fails safe to `1.0` on non-finite or
     non-positive values, clamping mobile DPR to `1.0..=2.0` and desktop DPR to
     `1.0..=2.5`.
   - `normalize_subpath_base`: normalizes `/elysianfields`,
     `//elysianfields//`, and file paths such as `/elysianfields/bevy_app.html`
     to `/elysianfields/`, rejecting traversal (`..`), backslashes, ASCII
     control characters (before trimming), and non-ASCII bytes.
   - `normalize_ws_gateway_url`: enforces ASCII-only `ws://` / `wss://` URLs
     with non-empty host authority (minimum length 2, blocking `ws://a` and
     `wss:///elysianfields/ws`), rejects control bytes (before trimming),
     embedded whitespace, backslashes, and `..` traversal segments, and
     collapses repeated path slashes while preserving query strings.

2. `crates/ef-wasm-web-client/src/controller.rs`:
   - Wired `WasmCommand::ConnectWebSocket` through `normalize_ws_gateway_url`
     (closing prior gaps where `wss://a`, `wss:///path`, embedded whitespace,
     and unnormalized duplicate slashes could pass).

3. `crates/ef-wasm-web-client/web/bevy_app.html`:
   - Added `normalizeSubpathBase`, `checkCrossOriginIsolation`,
     `computeClampedDpr`, async `navigator.gpu.requestAdapter()` probing with
     clean WebGL2 fallback status text, `webglcontextlost` recovery banner, and
     `unhandledrejection` handling (zero `console.error` / `console.warn`).

4. `crates/ef-wasm-web-client/web/app.js`:
   - Added `resolveClientSubpathBase` for trailing-slash-safe
     `/elysianfields` WASM bundle resolution, checked `response.ok` before
     `instantiateStreaming`, reused `response.clone()` cleanly for fallback
     instantiation, and surfaced `window.crossOriginIsolated` status on load
     failure (zero `console.error` / `console.warn`).

5. `crates/ef-wasm-web-client/tests/g142_wasm_client_polish_qa.rs`
   (`#![forbid(unsafe_code)]`, 4 tests):
   - `coop_coep_isolation_and_backend_fallback_diagnostics`
   - `dpr_clamping_and_elysianfields_subpath_normalization`
   - `websocket_url_normalization_and_controller_rejection_hardening`
   - `web_assets_guarantee_no_console_errors_and_runtime_guards`

## Real Edge Cases Caught & Fixed

- `ConnectWebSocket` previously accepted `wss://a`, empty-host
  `wss:///elysianfields/ws`, embedded whitespace/control bytes, and duplicate
  slashes in the subpath.
- `normalize_subpath_base` originally called `.trim()` before scanning for
  ASCII control bytes, allowing trailing `\n` to pass; fixed by checking
  `is_ascii()` and control/backslash bytes on the untrimmed input (and checking
  control bytes before trimming in `normalize_ws_gateway_url`).
- `web/bevy_app.html` previously treated `typeof navigator.gpu !== "undefined"`
  as WebGPU availability without probing `requestAdapter()`, and lacked
  `webglcontextlost` / `unhandledrejection` handling.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-wasm-web-client -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-wasm-web-client --all-targets -- -D warnings`: pass (`0` warnings)
- `cargo test -j 2 --offline --locked -p ef-wasm-web-client --lib --tests`: pass (`88/88` total, `0` failed, `0` ignored)
  - lib `0`, `browser_live_hud_adapters_tests` `3`, `g133_odds_settings_hud_tests` `3`, `g134_lapidary_forge_ui_tests` `3`, `g135_draft_story_weather_ui_tests` `3`, `g136_politics_monarch_ui_tests` `3`, `g136_replay_theater_ui_tests` `3`, `g140_keyword_inspector_parity_tests` `3`, `g140_wasm_web_client_audit_tests` `3`, `g140_wasm_web_client_qa_tests` `3`, `g142_wasm_client_polish_qa` `4`, `g73_arena_features_tests` `9`, `g76_mount_tests` `3`, `g77_g78_mount_tests` `3`, `play_land_autopass_regression_tests` `2`, `qa_w10_web_fixes_tests` `3`, `qa_w11_web_fixes_tests` `4`, `wasm_controller_tests` `33`
- `python3 scripts/check_wall.py`: pass (`3658 file(s) scanned, 0 violations`)
