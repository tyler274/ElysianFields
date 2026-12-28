# Desktop Vulkan QA Pass #12 & Chrome WASM Visual QA Pass #9 Prep

This report records exact, offline-verified compilation, bundle, memory, and
headless Bevy `0.20.1` QA results on `feat/g115-qa-pass-12-9` (base commit
`a04305f`). No GPU frame renders or interactive browser screenshots are claimed
in this prep pass; hardware rendering and live Chrome inspection remain gated
to their dedicated interactive runners.

## 1. Environment & Hardware Notes

- **OS / CPU**: Linux x86_64, `32` logical CPUs
- **Memory**: `61,879 MiB` total RAM (`4,954 MiB` - `11,951 MiB` available during concurrent swarm builds)
- **GPU Device Nodes Present**: `/dev/nvidia0`, `/dev/dri/renderD128`, `/dev/dri/renderD129` (not invoked by headless checks in this pass)
- **Build Guard**: `CARGO_BUILD_JOBS=2 -j 2` enforced on every Cargo invocation
- **Tooling Observations**:
  - `nix develop` shell provides `cargo 1.99.1`, `rustc 1.99.1`, `python3 3.12.16`, and `wasm-bindgen`, but lacks `lld` / `wasm-ld` and `wasm-opt`.
  - `~/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin` provides `rust-lld` and `wasm-ld`, which cleanly linked the release WASM bundle.
  - `/usr/bin/time` is absent in the `nix develop` shell; available RAM was sampled via `free -m` before and after each build phase.

## 2. Unified Compilation Matrix (Base `a04305f`)

| Target / Command | Result | Duration | Errors / Warnings |
| --- | --- | ---: | --- |
| `cargo check --offline -j 2 -p ef-arena-bevy-gui` | PASS | `6m 03s` | `0` errors |
| `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui` | PASS | `3m 33s` | `0` errors |
| `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-wasm-web-client` | PASS | `16.22s` | `0` errors |
| `cargo build --offline -j 2 --release --target wasm32-unknown-unknown -p ef-wasm-web-client` (`rustup 1.99.1`) | PASS | `1m 19s` | `0` errors |
| `cargo build --offline -j 2 --release --target wasm32-unknown-unknown -p ef-wasm-web-client` (`nix develop`) | FAIL (tooling) | `~2m 21s` | Compile succeeded; link failed with `linker lld not found` |

## 3. Chrome WASM Visual QA Pass #9 Bundle Artifact

- **Bundle Path (uncommitted / gitignored)**: `crates/ef-wasm-web-client/web/pkg/ef_wasm_web_client.wasm`
- **Size**: `3.4 MiB`
- **SHA-256**: `779b47ff585f647d4a466be3fc27336d1a64c61f2fa696aafa39291fc0218735`
- **Note**: `wasm-opt` is not installed in the shell, so this is a direct
  `rustc --release` stripped (`strip = "symbols"`) ThinLTO binary ready for
  `WebAssembly.instantiateStreaming()` with zero JS bundler or external CDN URLs.

## 4. Test Execution Results

### 4.1 Browser WASM Controller (`ef-wasm-web-client`, native `cargo test`)

- Compile duration (`test` profile): `1m 42s`
- **`g73_arena_features_tests`**: `9 passed, 0 failed, 0 ignored` (`0.31s`)
- **`g76_mount_tests`**: `3 passed, 0 failed, 0 ignored` (`0.06s`)
- **`g77_g78_mount_tests`**: `3 passed, 0 failed, 0 ignored` (`0.05s`)
- **`wasm_controller_tests`**: `33 passed, 0 failed, 0 ignored` (`1.03s`)
- **Total**: **`48 passed, 0 failed, 0 ignored`**

### 4.2 Unified Desktop Bevy `0.20.1` Headless QA (`ef-arena-bevy-gui`)

- Compile duration (`test` profile, cold `wgpu`/`wesl`/`bevy_gizmos`/`bevy_material` rebuild): `25m 03s`
- **`arena_bevy_gui_tests`**: `20 passed, 0 failed, 0 ignored` (`1.84s`)
  - Includes 1024-token cluster collapse, zero-leak 4-seat hidden-info TCP check, commander `+2` tax, target mode/Escape cancel, Space primary pass, and full screen flow (`main_menu -> mulligan -> tabletop -> summary -> return`).
- **`desktop_headless_frame_harness`**: `3 passed, 0 failed, 0 ignored` (`2.46s`)
  - Covers every screen & hub tab, per-seat smart auto-pass + reset, and deterministic replay digest.
- **`g115_unified_mount_tests`**: `3 passed, 0 failed, 0 ignored` (`0.46s`)
  - Verifies zero-collision ticking of `LiveSettingsBevyPlugin`, `LapidaryBevyUiPlugin`, `WeatherCorePlugin`, `RaytracedAudioPlugin`, live `reduced_motion` + `SpeakersStereo` zero-restart propagation, weather-thunder -> audio-compass -> offline-banter pipeline, and lobby privacy / card anatomy / starter lock / mobile drawer adapters.
- **`visual_qa_tests`**: `0 tests run` (default headless feature gates out `native-window` pixel-capture tests cleanly).
- **Total**: **`26 passed, 0 failed, 0 ignored`**

## 5. `CARGO_BUILD_JOBS=2` RAM Observations

| Phase | Available RAM (MiB) | Swap Used (MiB) |
| --- | ---: | ---: |
| Initial baseline | `11,639` | `71,851` |
| After `ef-wasm-web-client` check + test | `6,650` | `72,504` |
| Before `ef-arena-bevy-gui` native check | `4,954` | `74,811` |
| Mid `ef-arena-bevy-gui` native check | `3,190` | `70,781` |
| After `ef-arena-bevy-gui` native check | `11,951` | `70,402` |
| After `ef-arena-bevy-gui` wasm32 check | `4,124` | `68,865` |
| Mid `ef-arena-bevy-gui` test build | `3,117` | `67,995` |
| After `ef-arena-bevy-gui` tests | `10,457` | `71,961` |

Minimum observed available RAM during concurrent swarm execution was `3,117 MiB` with zero OOM kills.

## 6. Unified `G115` + `G122` + `G123` + `G124` Mount Status & Findings

- **Mounted & Verified Headless**: `LiveSettingsBevyPlugin`, `LapidaryBevyUiPlugin`, `WeatherCorePlugin`, `RaytracedAudioPlugin`, `ef-commander-lobby`, `ef-arena-ux`, `ef-arena-deckbuilder-ui`, `ef-mobile-touch-shell`, `ef-combat-choreography-ux`, `ef-quests-mastery-pass`, `ef-match-stats-profile-ux`, `ef-stack-trigger-ux`, `ef-card-search-filter`, `ef-rich-card-text`.
- **Finding `QA-12-01` (Tooling / Low)**: `nix develop` shell omits `lld`/`wasm-ld` and `wasm-opt`, causing `scripts/build_wasm_web.sh` to fail at the final link step unless run with `rustup 1.99.1` on `PATH` (consistent with `CARD_RENDERING_AND_BROWSER_WASM.md`).
- **Finding `QA-12-02` (Harness naming)**: The repository has `ef-diff-triad-harness`, `ef-harness`, `ef-qa-corpus-extended`, and `ef-qa-soak`; desktop Bevy frame QA lives in `crates/ef-arena-bevy-gui/tests/desktop_headless_frame_harness.rs` (no standalone `ef-desktop-bevy-harness` crate exists).
- **Finding `QA-12-03` (Follow-up)**: Run interactive Desktop Vulkan `native-window` capture tests in a dedicated window runner. (Chrome WASM Pass #9 live browser check completed below.)

## 7. Chrome WASM Visual QA Pass #9 (Live Browser Results)

- **Host-Verified Origin**: `http://127.0.0.1:8789` (no blocked origins)
- **Screenshot Evidence**: `final_step_433.png` (saved in session browser evidence store; not committed to repo)
- **`/index.html` (`ef-wasm-web-client`)**: **PASS**
  - `HTTP 200` on HTML, CSS, JS, and the `3.4 MiB` WASM bundle; status badge displayed `ELYSIAN FIELDS · WASM Ready v0.1.0`.
  - `0` console errors and `0` failed network requests.
  - Interactive checks passed across Main Menu, Deckbuilder (`Sample Moxfield` -> `10` cards `moxfield_text 98%`, Scryfall search `12/12`, Vault/Goldfish, CRC-32 share/diff), and Tabletop (`Auto-Pass: ON`, `Full Control` toggle, 11-step phase rail, 2x2 seats, `Auto-Tap`, `18` SVG hand cards).
  - **Finding `QA-W9-01` (UX / Low)**: Clicking `Play Land` immediately before toggling `Full Control` left `Land drops: 0/1` unchanged (`hasPlainsOnBoard: false`). Investigate turn-phase / priority gating vs button state in a follow-up ticket.
- **`/bevy_app.html`**: **Expected 404 on `bevy_pkg/bevy_app.js`**
  - **Finding `QA-W9-02` (Tooling / Medium)**: Dedicated Bevy WASM bundle (`build_bevy_wasm.sh`) and COOP/COEP headers were not built or served on port `8789` during this `index.html`-only pass. Track as a dedicated follow-up bundle/server QA step.
