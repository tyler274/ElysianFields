# G140 Bevy Web WASM App Bootstrap, Mount, and Viewport Bounds QA

Integration QA suite added at
`crates/ef-bevy-web-app/tests/g140_bevy_web_app_qa_tests.rs` exercising
`ef-bevy-web-app` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Config Validation, Mount Selector & ASCII Labels**:
   - Verifies `BevyWebAppConfig::browser_wasm_solo()` mounts
     `#bevy-canvas`, rejects blank or non-ASCII titles, rejects selectors
     missing `#`, rejects zero dimensions and out-of-range `max_dpr_bps`,
     sanitizes non-ASCII HUD labels to ASCII, and checks backend safety
     profiles (`WebGl2`, `WebGpu`, `Headless`).
2. **Responsive Canvas, DPR & Primary Window Mount**:
   - Validates `clamp_dpr_bps`, `clamp_dpr_scale_factor` (including `NaN`,
     negative, and excessive ratios), `compute_responsive_canvas_size` floor
     and ceiling caps, and `configure_primary_window` mount flags across
     browser WASM and mobile touch profiles.
3. **Viewport/Storage Quota Conservation & Headless Bootstrap**:
   - Checks `WebViewportDims` validation/clamping,
     `WebStorageQuotaLedger` `used + free == quota` conservation with
     fail-closed underflow, insufficient-space, overflow, and mismatch errors,
     and clean `build_headless_web_app()` update ticks.
