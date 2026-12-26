# Release Packaging, 28,000-Card Catalog Scale, and Desktop/Wasm Runner

Architecture overview, packaging contract, Nix build-root layout, and offline verification guide uniting the 28,000-card catalog scale audit ([`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs)), reproducible `crane` Nix packages ([`flake.nix`](../../flake.nix)), deterministic SHA-256/SBOM release packaging ([`ef-release-packager`](../../crates/ef-release-packager/src/lib.rs)), and the unified desktop & WebAssembly (`/elysianfields`) launch harness ([`ef-desktop-wasm-runner`](../../crates/ef-desktop-wasm-runner/src/lib.rs)).

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [INTERACTIVE_PLAYABLE_BUILD.md](INTERACTIVE_PLAYABLE_BUILD.md)
- [CLAP_CLI_AND_PLAYABLE_SHELL.md](CLAP_CLI_AND_PLAYABLE_SHELL.md)
- [MTG_IMPORTER_AND_LFS_ASSETS.md](MTG_IMPORTER_AND_LFS_ASSETS.md)
- [UNIVERSAL_MTG_ENGINE_AND_MCP.md](UNIVERSAL_MTG_ENGINE_AND_MCP.md)

---

## 1. End-to-End Architecture

```mermaid
flowchart LR
    subgraph SCALE["ef-mtg-catalog-scale (#![forbid(unsafe_code)])"]
        GEN["Streaming AtomicCards Loader\n&amp; 28,000-Card Generator\n(chunk_size = 512)"]
        AUD["23-Layout &amp; 12-Family Audit\n(ef-mtg-oracle / card-factory)"]
        OUT["Prioritized Outlier Worklist\n(P0-P3, cap = 8)"]
        RAT["Monotonic Ratchet\n(mtg-catalog-ratchet.json)"]
    end

    subgraph NIX["flake.nix (crane separated roots)"]
        DEPS_N["deps-native\n(buildDepsOnly)"]
        DEPS_W["deps-wasm\n(wasm32-unknown-unknown)"]
        PKG_APP["ef-game-app\n(-p ef-game-app)"]
        PKG_CLI["ef-cli\n(-p ef-engine-mcp --bin ef-cli)"]
    end

    subgraph PKG["ef-release-packager (#![forbid(unsafe_code)])"]
        SHA["FIPS 180-4 SHA-256\n(NIST Vector Verified)"]
        MAN["Multi-Platform Bundle Manifest\n(Linux / macOS / Windows / Wasm)"]
        SBOM["Offline SPDX-Allowlisted SBOM\n(CycloneDX 1.5 JSON)"]
    end

    subgraph RUN["ef-desktop-wasm-runner (#![forbid(unsafe_code)])"]
        VAL["Fail-Closed Argv / Env Validator\n(/elysianfields, bounds, 0 ms skip)"]
        PROF["5 Launch Profiles\n(Native, Headless, Offscreen,\nWasm, PlayModeScripted)"]
        SMK["Deterministic Smoke Runner\n(run_desktop_wasm_runner_showcase)"]
    end

    subgraph HOST["Host Runtimes &amp; Bridges"]
        GAME["ef-game-app\n(native-window: x11 / wayland)"]
        SHELL["ef-playable-shell\n(4 MiB / 1.5 MiB budgets)"]
        DUEL["ef-interactive-duel\n(6 deterministic play modes)"]
        BRIDGE["ef-live-window-bridge\n(Bevy 0.20.1, AccessKit 0.24.1)"]
        WEB["Static Browser Bundle\n(/elysianfields)"]
    end

    GEN --> AUD
    AUD --> OUT
    AUD --> RAT

    DEPS_N --> PKG_APP
    DEPS_N --> PKG_CLI
    DEPS_W --> WEB

    PKG_APP --> MAN
    PKG_CLI --> MAN
    WEB --> MAN
    SHA --> MAN
    SBOM --> MAN

    VAL --> PROF
    PROF --> SMK
    SMK --> SHELL
    SMK --> DUEL
    SMK --> BRIDGE
    PROF --> GAME
    PROF --> WEB
```

---

## 2. 28,000-Card Catalog Scale (`ef-mtg-catalog-scale`)

[`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs) audits the full offline card ingestion and factory synthesis pipeline without loading unbounded JSON trees into memory.

| Module | Responsibility |
| --- | --- |
| [`src/streaming.rs`](../../crates/ef-mtg-catalog-scale/src/streaming.rs) | Chunked streaming parser for offline `AtomicCards.json` inputs (`parse_atomic_cards_reader`, `parse_atomic_cards_slice`, native file helpers gated off `wasm32`) |
| [`src/generator.rs`](../../crates/ef-mtg-catalog-scale/src/generator.rs) | Deterministic `28,000`-card (`CANONICAL_AUDIT_CARD_COUNT`) generator in `512`-card chunks (`CANONICAL_CHUNK_SIZE`) spanning all `23` official card layouts and `12` mechanic binding families |
| [`src/audit.rs`](../../crates/ef-mtg-catalog-scale/src/audit.rs) | Computes per-layout and per-family coverage statistics, chunk digests, and `run_28k_catalog_audit_showcase()` / `run_28k_catalog_audit_showcase_json()` |
| [`src/outliers.rs`](../../crates/ef-mtg-catalog-scale/src/outliers.rs) | Prioritized outlier aggregator emitting bounded `P0`–`P3` remediation worklists (`OutlierWorklist`) |
| [`src/ratchet.rs`](../../crates/ef-mtg-catalog-scale/src/ratchet.rs) | Fail-closed monotonic coverage ratchet enforcing [`formal/mtg-catalog-ratchet.json`](../../formal/mtg-catalog-ratchet.json) |

### Committed Ratchet Baseline

From [`formal/mtg-catalog-ratchet.json`](../../formal/mtg-catalog-ratchet.json):

| Metric | Committed Floor / Cap |
| --- | ---: |
| `total_cards_audited` | `28,000` |
| `layouts_covered` | `23` |
| `families_covered` | `12` |
| `min_clean_parse_bps` | `8,335` (`83.35%`) |
| `min_synthesized_bps` | `8,663` (`86.63%`) |
| `outlier_worklist_cap` | `8` |

---

## 3. Reproducible Nix Build Roots (`flake.nix`)

[`flake.nix`](../../flake.nix) uses `crane` with separated dependency build roots so workspace edits do not invalidate third-party crate compilation (including Bevy and `wgpu`):

| Output Package | Build Root (`cargoArtifacts`) | Cargo Invocation | Purpose |
| --- | --- | --- | --- |
| `deps-native` | `craneLib.buildDepsOnly nativeCommon` | Workspace native deps | Cached third-party dependency root for native Linux/macOS targets |
| `deps-wasm` | `craneLib.buildDepsOnly wasmCommon` | `--target wasm32-unknown-unknown` | Cached third-party dependency root for browser Wasm builds (`doCheck = false`) |
| `elysian-smoke` | `deps-native` | `-p elysian-smoke` | Default lightweight workspace smoke binary |
| `ef-game-app` | `deps-native` | `-p ef-game-app` | Game vertical-slice and interactive CLI application |
| `ef-cli` | `deps-native` | `-p ef-engine-mcp --bin ef-cli` | Engine CLI / MCP operator binary |

Linux GUI runtime libraries (`fontconfig.lib`, `libxkbcommon`, `wayland`, `xorg.libX11`, `xorg.libXcursor`, `xorg.libXi`, `xorg.libXrandr`, `vulkan-loader`) are provided through the default `devShell` via `LD_LIBRARY_PATH`.

---

## 4. Release Bundle Manifests & SBOM (`ef-release-packager`)

[`ef-release-packager`](../../crates/ef-release-packager/src/lib.rs) builds and verifies deterministic multi-platform release artifacts completely offline with `#![forbid(unsafe_code)]` and zero new external crates.

| Module | Responsibility |
| --- | --- |
| [`src/sha256.rs`](../../crates/ef-release-packager/src/sha256.rs) | Pure-Rust FIPS 180-4 SHA-256 implementation verified against NIST test vectors (`NIST_SHA256_EMPTY`, `NIST_SHA256_ABC`), plus `CHECKSUMS.txt` formatting and digest verification |
| [`src/manifest.rs`](../../crates/ef-release-packager/src/manifest.rs) | Deterministic `BundleManifest` generator with strict relative-path hygiene (`MAX_ARCHIVE_PATH_LEN = 240`), version validation, and `/elysianfields` static mount enforcement for Wasm bundles |
| [`src/sbom.rs`](../../crates/ef-release-packager/src/sbom.rs) | Offline SPDX-allowlisted SBOM auditor (`MIT`, `Apache-2.0`, `BSD-3-Clause`, `BSD-2-Clause`, `ISC`, `MPL-2.0`, `Zlib`, `Unicode-3.0`), pinned semver validation, and CycloneDX JSON emission |
| [`src/report.rs`](../../crates/ef-release-packager/src/report.rs) | Consolidated `ReleasePackagerReport` via `run_release_packager_showcase()` and `run_release_packager_showcase_json()` |
| [`src/error.rs`](../../crates/ef-release-packager/src/error.rs) | Typed fail-closed `PackagerError` diagnostics |

Supported release bundle targets:

| Platform | Target Triple | Bundle Slug | Container | Required Mount Path |
| --- | --- | --- | --- | --- |
| Linux | `x86_64-unknown-linux-gnu` | `linux-x86_64` | `tar.gz` | None |
| macOS | `aarch64-apple-darwin` | `macos-arm64` | `tar.gz` | None |
| Windows | `x86_64-pc-windows-msvc` | `windows-x86_64` | `zip` | None |
| WebAssembly | `wasm32-unknown-unknown` | `wasm32-web` | `tar.gz` | `/elysianfields` |

---

## 5. Desktop & Wasm Entry Harness (`ef-desktop-wasm-runner`)

[`ef-desktop-wasm-runner`](../../crates/ef-desktop-wasm-runner/src/lib.rs) unifies launch profile definitions, strict argument/environment validation, and deterministic smoke execution across [`ef-playable-shell`](../../crates/ef-playable-shell/src/lib.rs), [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs), and [`ef-live-window-bridge`](../../crates/ef-live-window-bridge/src/lib.rs).

### Launch Profiles

| Profile Variant | CLI Slug | Budget Tier | Upload Cap | Default Platform / Backend | Default Resolution |
| --- | --- | --- | ---: | --- | --- |
| `DesktopNativeWindow` | `desktop-native-window` | `Desktop` | `4 MiB/frame` | Host OS (`Auto`, `x11`/`wayland` on Linux) | `1280x720` |
| `DesktopHeadlessSlice` | `desktop-headless-slice` | `Desktop` | `4 MiB/frame` | Host OS (`Headless`) | `1280x720` |
| `DesktopRenderOffscreen` | `desktop-render-offscreen` | `Desktop` | `4 MiB/frame` | Host OS (`Headless`, flat clarity on) | `512x512` |
| `WasmBrowserElysianFields` | `wasm-browser-elysianfields` | `MobileWebGpu` | `1.5 MiB/frame` | `WebAssembly` (`WebCanvas`, `/elysianfields`) | `1280x720` |
| `PlayModeScripted` | `play-mode-scripted` | `Desktop` | `4 MiB/frame` | Host OS (`Headless`, non-empty script) | `1280x720` |

### Fail-Closed Validation Invariants ([`src/validation.rs`](../../crates/ef-desktop-wasm-runner/src/validation.rs))

- **Subpath isolation:** `WasmBrowserElysianFields` requires a subpath equal to or strictly nested under `/elysianfields`; rejects traversal (`.`, `..`), backslashes, `?`, `#`, `%` encoding, duplicate slashes (`//`), whitespace, control characters, and foreign prefixes. Non-Wasm profiles reject any browser subpath.
- **Resolution bounds:** Width constrained to `320..=7680` and height to `240..=4320`.
- **Frame & streaming caps:** `max_frames` constrained to `1..=3600`; `frame_upload_budget_bytes` constrained to `1..=tier.max_upload_bytes_per_frame()` (`4 MiB` Desktop, `1.5 MiB` Mobile/WebGPU).
- **Instant skip guarantee:** `skip_latency_ms` must equal `0`; any non-zero override fails closed with `RunnerError::SkipLatencyViolation`.
- **CLI & env hygiene:** Unknown flags, unknown `EF_*` environment variables, conflicting profile selectors, missing flag values, and argument counts above `64` fail closed. CLI flags override `EF_*` environment defaults.
- **Backend compatibility:** `X11`/`Wayland` require Linux, `AppKit` requires macOS, `Win32` requires Windows, `WebCanvas` requires WebAssembly, and `DesktopNativeWindow` rejects `Headless`.

### Linux `native-window` Feature (`ef-game-app`)

[`crates/ef-game-app/Cargo.toml`](../../crates/ef-game-app/Cargo.toml) enables both `"bevy/x11"` and `"bevy/wayland"` inside its `native-window` feature so Linux desktop builds support both display servers while default headless CI and `wasm32-unknown-unknown` builds remain decoupled:

```toml
native-window = [
    "bevy/multi_threaded",
    "bevy/bevy_winit",
    "bevy/bevy_render",
    "bevy/bevy_core_pipeline",
    "bevy/bevy_ui_render",
    "bevy/default_font",
    "bevy/png",
    "bevy/x11",
    "bevy/wayland",
]
```

> **Note:** Enabling `"bevy/wayland"` directly in `ef-game-app`'s optional `native-window` feature pulls `sctk-adwaita` (`ab_glyph` / `ttf-parser v0.25.1`) from the offline cache on Linux. Host crates that require avoiding `ab_glyph`/`ttf-parser` may alternatively configure `winit` directly with `wayland-csd-adwaita-notitle` as demonstrated in [`crates/ef-clinic-desktop/Cargo.toml`](../../crates/ef-clinic-desktop/Cargo.toml).

Static browser assets serving `/elysianfields` live under [`web/elysianfields/index.html`](../../web/elysianfields/index.html), [`web/elysianfields/wasm-bridge.js`](../../web/elysianfields/wasm-bridge.js), and [`web/elysianfields/a11y-bridge.js`](../../web/elysianfields/a11y-bridge.js).

---

## 6. Offline Verification Commands

All commands run offline (`CARGO_NET_OFFLINE=true`, Rust toolchain `1.99.1`):

```sh
# Linux native-window compilation gate
CARGO_NET_OFFLINE=true cargo check --offline -p ef-game-app --features native-window

# Desktop & Wasm runner formatting, lints, wasm32 cleanliness, and tests
CARGO_NET_OFFLINE=true cargo fmt -p ef-desktop-wasm-runner -- --check
CARGO_NET_OFFLINE=true cargo clippy -p ef-desktop-wasm-runner --all-targets --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-desktop-wasm-runner --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo test --offline -p ef-desktop-wasm-runner

# Companion G38 crates
CARGO_NET_OFFLINE=true cargo test --offline -p ef-mtg-catalog-scale
CARGO_NET_OFFLINE=true cargo test --offline -p ef-release-packager
```
