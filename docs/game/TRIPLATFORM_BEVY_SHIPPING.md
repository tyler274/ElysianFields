# Tri-Platform Bevy Shipping Contract

Build, runtime hardening, and offline QA contract for shipping the **Elysian Fields** Bevy `0.20.1` client across the three target tiers:

1. **Desktop** (Linux / Windows / macOS native windowing via `ef-game-app`)
2. **Browser WASM** (`webgl2` / `webgpu` via `ef-bevy-web-app` on `<canvas id="bevy-canvas">`)
3. **Mobile** (Android `android-game-activity` + iOS wrapper notes via `ef-bevy-web-app` + `ef-mobile-touch-shell`)

This contract extends [`BEVY_MULTIPLATFORM_SHIPPING.md`](./BEVY_MULTIPLATFORM_SHIPPING.md) with the `G86.3` (`DAB-1765`) hardening invariants and offline verification gate.

## Crate Boundaries

| Crate / Artifact | Role | Hardening Guarantees |
| --- | --- | --- |
| [`crates/ef-bevy-web-app`](../../crates/ef-bevy-web-app) | Thin `#![forbid(unsafe_code)]` runner (`cdylib` + `rlib`) for Desktop, Browser WASM, and Mobile. | Adaptive DPR clamping (`1.0x..=2.0x` default, `4.0x` hard cap), bounded responsive canvas resize (`320x240..=3840x2160`), `WebBackendSafetyProfile`, `Tonemapping::AcesFitted`, ASCII-only title/HUD labels. |
| [`crates/ef-mobile-touch-shell`](../../crates/ef-mobile-touch-shell) | Pure-integer `#![forbid(unsafe_code)]` gesture FSM, one-thumb Phase Ring, safe-area layout, thermal frame pacer, and opt-in `bevy-plugin`. | Tap / long-press-zoom / swipe-up-cast / double-tap / two-finger-pinch gesture bridge with live `Tick` forwarding, proportional `SafeAreaInsets::clamped_to`, `PinchZoomCameraState` controller, ASCII-only HUD labels. |
| [`scripts/verify_triplatform_bevy.sh`](../../scripts/verify_triplatform_bevy.sh) | Executable offline gate. | Runs `ef-mobile-touch-shell` tests (default + `bevy-plugin`), `wasm32-unknown-unknown` check on `ef-bevy-web-app`, and scans source string literals for non-ASCII characters. |

## 1. Desktop-First Baseline

Desktop native builds are the primary iteration and determinism reference:

```bash
cargo run --offline -p ef-game-app --features native-window -- --gui
cargo test --offline -p ef-bevy-web-app
```

- Window descriptor uses `resizable: true` with DPR-clamped `WindowResolution`.
- Headless verification runs with `MinimalPlugins` + `StatesPlugin` + `ArenaBevyGuiPlugin` + `MobileShellBridgePlugin`.
- All touch routing and safe-area updates are deterministic pure-integer math, testable without a GPU or display server.

## 2. Browser WASM (`webgl2` / `webgpu`)

Browser builds run `ArenaGuiLaunchConfig::SoloVsBots` on `#bevy-canvas` without requiring `std::net` TCP sockets.

### Adaptive DPR & Responsive Canvas Resize

- `DEFAULT_MIN_DPR_BPS = 10_000` (`1.0x`), `DEFAULT_MAX_DPR_BPS = 20_000` (`2.0x`), `ABSOLUTE_MAX_DPR_BPS = 40_000` (`4.0x`).
- `clamp_dpr_scale_factor` normalizes `NaN`, `Infinity`, and non-positive `window.devicePixelRatio` values safely to `1.0`.
- `compute_responsive_canvas_size` clamps logical dimensions to `320x240..=3840x2160` and caps backing-buffer dimensions so high-DPI mobile/4K displays cannot exhaust WebGL2/WebGPU memory.
- `MobileShellResource::sync_responsive_viewport_size` keeps `MobileTouchShell` breakpoints and Phase Ring geometry aligned with clamped backing dimensions while preserving active `SafeAreaInsets`.

### WebGL2 / WebGPU Safe Configuration

| Backend | `requires_aces_fitted_tonemapping` | `allows_storage_textures` | `max_texture_dimension_2d` | `prefer_low_power_adapter` |
| --- | --- | --- | --- | --- |
| `WebGl2` | `true` | `false` | `4096` | `true` |
| `WebGpu` | `true` | `true` | `8192` | `false` |
| `Headless` | `false` | `false` | `2048` | `true` |

`WebTabletop3dPlugin` forces built-in shader `Tonemapping::AcesFitted` on every `Tabletop3dCamera` so unbundled `tonemapping_luts` ktx2 assets never render magenta.

### Build & Serve

```bash
# Broad-compatibility WebGL2 (default)
./scripts/build_bevy_wasm.sh

# Modern WebGPU
BEVY_WASM_BACKEND=webgpu ./scripts/build_bevy_wasm.sh

# Type-check offline
cargo check --offline --target wasm32-unknown-unknown -p ef-bevy-web-app
```

Serve `crates/ef-wasm-web-client/web` with Cross-Origin Isolation headers (`Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp`).

## 3. Mobile (`android-game-activity`)

Enable the `mobile` feature on `ef-bevy-web-app` to activate Bevy's `android-game-activity` backend with borderless fullscreen touch-first windowing and `prevent_default_event_handling: true`:

```bash
cargo check --offline -p ef-bevy-web-app --target aarch64-linux-android --no-default-features --features mobile
```

### Gesture Bridge, Safe Areas & Pinch-Zoom Camera

- **Gestures**: `TapInspect`, `LongPressZoom`, `SwipeUpCast`, `DoubleTapTapLand`, and `TwoFingerPinchZoom` are routed from `bevy::input::touch::TouchInput` through `bevy_touch_to_shell_event` into `MobileTouchShell`. Stationary holds emit `TouchEvent::Tick` when elapsed time advances so `LongPressZoom` activates prior to finger release and restores zoom cleanly on release/cancel.
- **Thumb-Zone Safe Areas**: `SafeAreaInsets::clamped_to` scales oversized opposing inset pairs proportionally in integer arithmetic so `left + right <= width_px` and `top + bottom <= height_px`. `ResponsiveLayout::is_in_thumb_zone` and `clamp_point_to_safe_area` keep Phase Ring and hand tray controls clear of notches, home indicators, and foldable hinges.
- **Pinch-Zoom Camera Controller**: `PinchZoomCameraState` tracks active layer (`Battlefield` / `Stack`), clamped zoom scale (`7_500..=25_000` bps), damped interpolation (`step_towards_target`), clamped pan offsets, inverse camera distance factor, and `LongPressZoom` restore state.

## 4. ASCII-Only HUD Policy

Default embedded fonts lack full Unicode punctuation and symbol coverage, which causes tofu boxes across browsers and mobile WebViews. All HUD labels, window titles, and badge strings in `ef-bevy-web-app` and `ef-mobile-touch-shell` must be strictly ASCII:

- `DEFAULT_WINDOW_TITLE` uses `"Elysian Fields - Bevy Arena Commander"` (ASCII hyphen).
- `assert_ascii_hud_label` validates titles/labels and `sanitize_ascii_hud_label` replaces non-ASCII dashes (`U+2013`/`U+2014`) with `'-'` and other non-ASCII characters with `'?'`.
- `scripts/verify_triplatform_bevy.sh` fails closed on any non-ASCII byte inside Rust string literals in either crate.

## 5. Offline Verification Contract

Run the full offline gate before merging changes affecting desktop, browser WASM, or mobile shipping:

```bash
cargo fmt --check
cargo test --offline -p ef-mobile-touch-shell
cargo test --offline -p ef-mobile-touch-shell --features bevy-plugin
cargo check --offline --target wasm32-unknown-unknown -p ef-bevy-web-app
cargo clippy --offline -p ef-mobile-touch-shell --all-targets -- -D warnings
bash scripts/verify_triplatform_bevy.sh
```
