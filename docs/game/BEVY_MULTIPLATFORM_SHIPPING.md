# Bevy Multi-Platform Shipping Guide

Build, run, and packaging commands for shipping the real **Bevy `0.20.1`** game client (`ef-arena-bevy-gui`) via the thin runner crate [`crates/ef-bevy-web-app`](../../crates/ef-bevy-web-app) across **Desktop**, **Browser WASM**, and **Mobile**.

## Crate Layout

| Artifact | Purpose |
| --- | --- |
| [`crates/ef-bevy-web-app`](../../crates/ef-bevy-web-app) | Thin `#![forbid(unsafe_code)]` runner (`cdylib` + `rlib`) mounting `DefaultPlugins`, `ArenaBevyGuiPlugin`, `WebTabletop3dPlugin` (`EfTabletop3dScenePlugin` + `Tonemapping::AcesFitted`), and `MobileShellBridgePlugin`. |
| [`scripts/build_bevy_wasm.sh`](../../scripts/build_bevy_wasm.sh) | Builds `ef-bevy-web-app` for `wasm32-unknown-unknown` and emits `bevy_app.wasm` + JS glue into `crates/ef-wasm-web-client/web/bevy_pkg/`. |
| [`crates/ef-wasm-web-client/web/bevy_app.html`](../../crates/ef-wasm-web-client/web/bevy_app.html) | Full-viewport `<canvas id="bevy-canvas">` host with safe-area padding, loading overlay, and WebGL2/WebGPU error banner. |

## 1. Desktop (Linux, Windows, macOS)

Run the native windowed Bevy `0.20.1` client directly via `ef-game-app`:

```bash
# Linux (X11 / Wayland), Windows, or macOS — Solo vs smart Commander bots
cargo run --offline -p ef-game-app --features native-window -- --gui

# Connect to a dedicated multi-room server
cargo run --offline -p ef-game-app --features native-window -- \
  --connect-server 127.0.0.1:7788
```

Headless runner smoke tests (no display server required):

```bash
cargo test --offline -p ef-bevy-web-app
cargo clippy --offline -p ef-bevy-web-app --all-targets -- -D warnings
```

For full desktop playtest options (deck imports, EFNT pods, dedicated server relay), see [`DESKTOP_AND_WEB_PLAYTEST_GUIDE.md`](./DESKTOP_AND_WEB_PLAYTEST_GUIDE.md).

## 2. Browser WASM (`webgl2` / `webgpu` + COOP/COEP)

`ef-bevy-web-app` runs `ArenaGuiLaunchConfig::SoloVsBots` directly in the browser on `<canvas id="bevy-canvas">`. TCP multiplayer (`std::net`) is not exposed on `wasm32-unknown-unknown`; browser builds validate and enforce `SoloVsBots` at startup.

### Prerequisites

- Rust target: `rustup target add wasm32-unknown-unknown`
- `wasm-bindgen` CLI aligned with `Cargo.lock` (currently `0.2.129`), or `wasm-pack` fallback.
- Real upstream Bevy `0.20.1` browser backends (`bevy/webgl2`, `bevy/webgpu`) and `ef-bevy-table-3d/3d-pbr` are hydrated in `Cargo.lock` (`bevy_dev_tools 0.20.1`, `wgpu-core-deps-wasm 30.0.2`, `bevy_post_process 0.20.1`, `bevy_scene 0.20.1`, `bevy_ui_widgets 0.20.1`, `bevy_feathers 0.20.1`). `WebTabletop3dPlugin` enforces `Tonemapping::AcesFitted` on `Camera3d` so WebGL2/WebGPU builds never reference an unbundled `tonemapping_luts` ktx2 placeholder texture.

### Build

```bash
# Default WebGL2 backend (broadest browser support)
./scripts/build_bevy_wasm.sh

# Modern WebGPU backend
BEVY_WASM_BACKEND=webgpu ./scripts/build_bevy_wasm.sh

# Fast unoptimized iteration build
BEVY_WASM_PROFILE=dev ./scripts/build_bevy_wasm.sh
```

Type-check without running JS glue generation:

```bash
cargo check --offline -p ef-bevy-web-app --target wasm32-unknown-unknown
```

### Serve with COOP/COEP Headers

Serve `crates/ef-wasm-web-client/web` with Cross-Origin Isolation headers (`Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`):

```bash
cargo run --offline -p ef-game-app -- \
  --serve-web 127.0.0.1:8080 \
  --web-root crates/ef-wasm-web-client/web
```

Open `http://127.0.0.1:8080/bevy_app.html` (or mount the same directory under `/elysianfields/` — all asset imports in `bevy_app.html` are relative).

### Note on Existing Pure-WASM DOM Client

The lightweight DOM/SVG client built by [`scripts/build_wasm_web.sh`](../../scripts/build_wasm_web.sh) (`crates/ef-wasm-web-client/web/index.html`) remains unchanged alongside `bevy_app.html`.

## 3. Mobile (Android `android-game-activity` & iOS Notes)

Enable the `mobile` feature to turn on Bevy's `android-game-activity` backend, borderless fullscreen touch-first windowing, `TouchInput` message routing into `ef-mobile-touch-shell::MobileTouchShell`, and `SafeAreaInsetsResource`:

```bash
# Compile-check mobile feature integration on Android target (requires Android NDK toolchain)
cargo check --offline -p ef-bevy-web-app --target aarch64-linux-android --no-default-features --features mobile
```

### Android (`android-game-activity`)

1. Install the Android NDK and targets:
   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi
   ```
2. Provide a thin Android entrypoint crate (kept separate from `ef-bevy-web-app` so `ef-bevy-web-app` retains `#![forbid(unsafe_code)]`) invoking `ef_bevy_web_app::run_mobile_arena_app(BevyWebAppConfig::mobile_touch_default())` from `#[bevy::prelude::bevy_main]`.
3. Package and run with `cargo-apk` or `xbuild` targeting `GameActivity` (`minSdkVersion >= 26`, Vulkan / GLES3 renderer).
4. Forward display cutout insets from Android `WindowInsets` into `SafeAreaInsetsResource` so `MobileTouchShell` recomputes responsive breakpoints (`PhonePortrait`, `PhoneLandscape`, `Tablet`, `FoldableUnfolded`) and the one-thumb Phase Ring layout automatically.

### iOS Notes

1. Install Apple targets on macOS with Xcode command-line tools:
   ```bash
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   ```
2. Link the static library (`staticlib`) produced by a thin iOS wrapper crate calling `run_mobile_arena_app(BevyWebAppConfig::mobile_touch_default())` inside a `UIViewController` / Metal-backed view.
3. Update `SafeAreaInsetsResource` from `UIWindow.safeAreaInsets` (scaled by `UIScreen.scale`) on orientation and multitasking split-view transitions.
4. Keep `prevent_default_event_handling: true` and `user-scalable=no` when running inside WebView/PWA fallback shells.
