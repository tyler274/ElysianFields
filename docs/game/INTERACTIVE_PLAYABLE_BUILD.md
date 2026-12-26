# Interactive Playable Build & Live Window Bridge

Architecture, build guide, platform matrix, and launch reference uniting the deterministic duel loop ([`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs)), the Bevy `0.20.1` window/HUD/input bridge ([`ef-live-window-bridge`](../../crates/ef-live-window-bridge/src/lib.rs)), AccessKit `0.24.1` accessibility snapshots, and the 6-scene offscreen GPU harness ([`ef-gpu-offscreen`](../../crates/ef-gpu-offscreen/src/lib.rs)).

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [CLAP_CLI_AND_PLAYABLE_SHELL.md](CLAP_CLI_AND_PLAYABLE_SHELL.md)
- [BEVY_3D_TABLETOP_RUNTIME.md](BEVY_3D_TABLETOP_RUNTIME.md)
- [BEVY_LIVE_RENDERER_ARCHITECTURE.md](BEVY_LIVE_RENDERER_ARCHITECTURE.md)
- [PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md](PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)

---

## 1. End-to-End Interactive Architecture

`ef-live-window-bridge` decouples the interactive windowing, HUD, and accessibility layer from upstream rules engines via clean bridge DTOs (`BridgeMode`, `BridgeFrameState`, `BridgeInputEvent`, `BridgeActionIntent`, `WindowBridgeReport`). Both `Tabletop3dRuntimePlugin` and `EfRendererPlugin` mount cleanly in headless CI (`App::new()` with `MinimalPlugins` + `StatesPlugin`) as well as windowed desktop and browser WebGPU hosts.

```mermaid
flowchart LR
    subgraph CLI["ef-game-app (clap 4.6 derive)"]
        PLAY["--play-mode &lt;mode&gt;\n--script &lt;actions.json&gt;"]
        OFF["--render-offscreen"]
        VS["--headless-vertical-slice"]
    end

    subgraph CORE["Deterministic Duel &amp; Shell Layer"]
        DUEL["ef-interactive-duel\n(InteractiveSession, 6 modes)"]
        SHELL["ef-playable-shell\n(SaveProfileV1, InputRouter,\n0 ms Skip Guarantee)"]
    end

    subgraph BRIDGE["ef-live-window-bridge (Bevy 0.20.1, #![forbid(unsafe_code)])"]
        DTO["BridgeFrameState &amp; BridgeInputQueue"]
        ROUTER["BridgeInputRouter\n(Keyboard / Gamepad / Pointer /\nTouch / Assist WCAG)"]
        INTENT["BridgeActionIntent Bus\n(0 ms Instant Skip)"]
        A11Y["AccessKitHudSnapshot\n(accesskit 0.24.1 TreeUpdate,\n5 WCAG Profiles)"]
        MAT["Target Platform Matrix\n(Linux / macOS / Windows / Wasm)"]
    end

    subgraph BEVY["Bevy 0.20.1 Runtime Plugins"]
        TABLE["Tabletop3dRuntimePlugin\n(ef-bevy-table-3d)"]
        RENDER["EfRendererPlugin\n(ef-bevy-renderer,\nDoubleBufferedExtractor)"]
    end

    subgraph GPU["ef-gpu-offscreen (wgpu 30.0.2, 6 Scenes)"]
        S14["Scenes 1-4: 512x512 Optical Diff\n(PSNR / SSIM / OKLab)"]
        S5["Scene 5: GPU ECS Swarm Compute\n(1,024 entities, 48 B FrameStatGpu)"]
        S6["Scene 6: Sheer/Fishnet Hosiery\n&amp; Foil Optical Render"]
    end

    PLAY --> DUEL
    VS --> SHELL
    DUEL --> SHELL
    DUEL -. "G36.4 adapter" .-> DTO
    SHELL --> ROUTER
    DTO --> ROUTER
    ROUTER --> INTENT
    INTENT -. "action dispatch" .-> DUEL
    DTO --> A11Y
    BRIDGE --> TABLE
    BRIDGE --> RENDER
    TABLE --> RENDER
    OFF --> GPU
    GPU --> S14
    GPU --> S5
    GPU --> S6
```

### Bridge Responsibilities

| Component | Source Module | Responsibility |
| --- | --- | --- |
| `LiveWindowBridgePlugin` | [`src/plugin.rs`](../../crates/ef-live-window-bridge/src/plugin.rs) | Idempotently mounts `Tabletop3dRuntimePlugin` and `EfRendererPlugin`, registers chained `Update` systems (`drain_bridge_inputs`, `sync_bridge_clarity_to_tabletop`, `rebuild_accesskit_hud_snapshot`, `update_bridge_telemetry`) |
| `BridgeFrameState`, `BridgeInputEvent`, `BridgeActionIntent` | [`src/dto.rs`](../../crates/ef-live-window-bridge/src/dto.rs) | Decoupled DTOs, FIFO input queue, bounded intent history queue, pointer hitbox table, and telemetry counters |
| `BridgeInputRouter` | [`src/input.rs`](../../crates/ef-live-window-bridge/src/input.rs) | Unifies keyboard, gamepad, pointer hover/click/wheel, touch, and assistive WCAG actions via `ef-playable-shell` while guaranteeing `0 ms` instant tactical skip |
| `AccessKitHudSnapshot` | [`src/a11y.rs`](../../crates/ef-live-window-bridge/src/a11y.rs) | Emits valid `accesskit 0.24.1` `TreeUpdate` snapshots with root window, polite status banner, WCAG contrast profile (`Standard`, `Protanopia`, `Deuteranopia`, `Tritanopia`, `HighContrast`), `0 ms` skip readout, legal-action buttons, and active focus `NodeId` |
| `target_platform_matrix()` | [`src/platform.rs`](../../crates/ef-live-window-bridge/src/platform.rs) | Authoritative capability matrix for Linux (`x11`/`wayland` feature notes), macOS, Windows, and WebAssembly (`/elysianfields`) |
| `run_live_window_bridge_showcase()` | [`src/lib.rs`](../../crates/ef-live-window-bridge/src/lib.rs) | Executes a deterministic 6-frame headless Bevy `App` loop across all 5 input families, AccessKit focus moves, mode switching, and `0 ms` skips |

---

## 2. Target Platform Matrix

`ef-live-window-bridge` itself intentionally carries **zero** platform-only windowing features so it stays `wasm32-unknown-unknown`-clean and compiles headlessly in CI. Final native host binaries opt into platform display backends as documented below.

| Target | Triple | GPU Backends (`wgpu 30.0.2`) | Windowing Backends | Streaming Cap | Render Target | AccessKit Bridge |
| --- | --- | --- | --- | ---: | --- | --- |
| Linux Desktop | `x86_64-unknown-linux-gnu` | Vulkan, GL (fallback) | `x11`, `wayland` | `4 MiB/frame` | `DesktopHardwareRt` | AT-SPI (`accesskit_unix`) |
| macOS Desktop | `aarch64-apple-darwin` | Metal | AppKit (`winit`) | `4 MiB/frame` | `DesktopHardwareRt` | VoiceOver (`accesskit_macos`) |
| Windows Desktop | `x86_64-pc-windows-msvc` | DX12, Vulkan | Win32 (`winit`) | `4 MiB/frame` | `DesktopHardwareRt` | UI Automation (`accesskit_windows`) |
| WebAssembly | `wasm32-unknown-unknown` | WebGPU, WebGL2 (fallback) | HTML5 Canvas | `1.5 MiB/frame` | `BrowserWebGpuPbr` | ARIA DOM ([`a11y-bridge.js`](../../web/elysianfields/a11y-bridge.js)) |

### Linux `x11` / `wayland` Backend Feature Note

Follow the established workspace desktop convention (see [`crates/ef-clinic-desktop/Cargo.toml`](../../crates/ef-clinic-desktop/Cargo.toml)): enable Linux display backends **only** in the final native desktop host crate, never inside `ef-live-window-bridge`:

```toml
# Host desktop binary Cargo.toml (Linux target section only)
[target.'cfg(target_os = "linux")'.dependencies]
bevy = { workspace = true, features = [
    "x11",
    "wayland",
    "wayland-dlopen",
    "wayland-csd-adwaita-notitle",
] }
```

Using `wayland-csd-adwaita-notitle` avoids `wayland-csd-adwaita`, which pulls unmaintained `ttf-parser` through `sctk-adwaita/ab_glyph`.

---

## 3. Desktop Launch Guide (`ef-game-app`)

All commands execute offline with toolchain `1.99.1` (`CARGO_NET_OFFLINE=true`). The declarative `clap 4.6` CLI entrypoint lives in [`crates/ef-game-app/src/main.rs`](../../crates/ef-game-app/src/main.rs).

### Interactive Play Modes (`--play-mode`)

Supported mode slugs: `tutorial`, `story`, `commander`, `roguelike`, `pvpve`, `stage3d`.

```sh
# Launch an interactive tutorial session and print JSON InteractiveSessionReport
CARGO_NET_OFFLINE=true cargo run --offline -p ef-game-app -- --play-mode tutorial

# Launch a 4-player Commander pod session
CARGO_NET_OFFLINE=true cargo run --offline -p ef-game-app -- --play-mode commander

# Replay a scripted action sequence deterministically
CARGO_NET_OFFLINE=true cargo run --offline -p ef-game-app -- --play-mode tutorial --script actions.json
```

### Offscreen GPU Verification (`--render-offscreen`)

Runs the `ef-gpu-offscreen` `wgpu 30.0.2` harness (with deterministic headless fallback if no GPU adapter is present):

```sh
CARGO_NET_OFFLINE=true cargo run --offline -p ef-game-app -- --render-offscreen
```

On hardware with a Vulkan/DX12/Metal adapter (e.g., local RTX 4090), verify `all_passed: true`, zero leaked GPU bytes, exact 1,024-entity GPU ECS swarm conservation with `48 B` `FrameStatGpu` readback, and hosiery/foil PSNR against the deterministic CPU reference.

### Headless Vertical Slice (`--headless-vertical-slice`)

```sh
CARGO_NET_OFFLINE=true cargo run --offline -p ef-game-app -- --headless-vertical-slice
```

---

## 4. WebAssembly Launch Guide (`/elysianfields`)

The browser client mounts statically under `/elysianfields` using [`web/elysianfields/index.html`](../../web/elysianfields/index.html), [`web/elysianfields/wasm-bridge.js`](../../web/elysianfields/wasm-bridge.js), and [`web/elysianfields/a11y-bridge.js`](../../web/elysianfields/a11y-bridge.js).

```sh
# 1. Verify wasm32 cleanliness offline for the interactive shell and bridge
CARGO_NET_OFFLINE=true cargo clippy -p ef-playable-shell --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-live-window-bridge --target wasm32-unknown-unknown --offline -- -D warnings

# 2. Release build configuration (from workspace Cargo.toml)
#    [profile.release] uses strip = "symbols" and lto = "thin"
CARGO_NET_OFFLINE=true cargo build --release --offline -p ef-live-window-bridge --target wasm32-unknown-unknown
```

Browser runtime invariants:

- **Streaming budget:** `<= 1.5 MiB/frame` (`RenderBudgetTier::MobileWebGpu`).
- **Graphics fallback:** WebGPU primary with WebGL2 fallback.
- **Accessibility:** `AccessKitHudSnapshot::tree_update` maps directly onto DOM ARIA nodes managed by `web/elysianfields/a11y-bridge.js`.
- **Instant skip:** Touch `DoubleTapSkip`, keyboard `S`, gamepad `West`, and assistive `InstantSkipNow` all guarantee `0 ms` blocking latency.

---

## 5. Offline Verification Checklist

```sh
CARGO_NET_OFFLINE=true cargo fmt -p ef-live-window-bridge -- --check
CARGO_NET_OFFLINE=true cargo clippy -p ef-live-window-bridge --all-targets --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-live-window-bridge --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo test --offline -p ef-live-window-bridge
```
