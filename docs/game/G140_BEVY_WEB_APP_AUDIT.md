# G140.398 `ef-bevy-web-app` Audit Report

## Scope
Audited all 6 source modules in `crates/ef-bevy-web-app/src/` with zero `Cargo.toml`/`Cargo.lock` edits, zero changes to existing zero-escape Kani harnesses (`web_viewport_and_storage_bounds.rs`), and default features (no `webgl2`/`webgpu`/`tabletop-3d` feature builds).

## Findings & Fixes
1. **`src/config.rs` (`BevyWebAppConfig::validate`)**:
   - **Weak `canvas_selector` check**: Previously verified only `starts_with('#')`, allowing empty `"#"` and arbitrary whitespace/HTML/selector characters. **Fix**: require a non-empty ASCII DOM element ID matching `[A-Za-z0-9_-]+`.
2. **`src/mobile.rs`**:
   - **Unbounded default `MobileTouchActionQueue::push`**: `Default::default()` initialized `capacity: 0`, so `if self.actions.len() >= self.capacity` popped from an empty queue and pushed without bound. **Fix**: clamp effective capacity via `self.capacity.max(1)` and drain with `while`.
   - **Non-finite / extreme touch coordinates in `bevy_touch_to_shell_event` and `route_bevy_touch_inputs`**: Added `sanitize_touch_coord_px` (`!is_finite -> 0`, clamped to `[-100_000.0, 100_000.0]`) and guarded `elapsed_secs_f64() * 1000.0` against non-finite values.

## Clean Modules Verified
- `src/web_viewport_and_storage_bounds.rs`: Pure integer, zero floats, `#![forbid(unsafe_code)]`, 2 intact zero-escape Kani harnesses (left untouched).
- `src/app.rs` & `src/lib.rs`: Pure ASCII, `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!`.
- `src/tabletop_web.rs` (`#[cfg(feature = "tabletop-3d")]`): Pure ASCII, zero `.unwrap()`/`.expect()`/`panic!` (left unedited).

## Tests Added
- `crates/ef-bevy-web-app/tests/g140_bevy_web_app_audit_tests.rs` (3 tests covering `canvas_selector` validation, `MobileTouchActionQueue::default()` capacity bound, and non-finite/extreme touch coordinate sanitization).
