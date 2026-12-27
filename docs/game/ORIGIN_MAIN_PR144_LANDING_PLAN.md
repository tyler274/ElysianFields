# Origin/Main PR #144+ Landing Train Plan

Read-only deterministic audit of protected `origin/main` (`edbe38f`) versus unified branch `HEAD` (`8c9ce44`), produced by `scripts/audit_main_landing_batches.py` (ticket `DAB-1869`).

## 1. Executive Summary

- **Protected base**: `origin/main` at `edbe38f` (`feat(pr143): add ef-scryfall-bulk-ingest and ascii_safe_display_text helper (DAB-1786) (#143)`)
- **Candidate head**: `HEAD` (`feat/g63-unified-desktop-web` / `feat/g100-main-audit`) at `8c9ce44` (`merge(g99.4): Wuthering Waves Phoshco/ww catalog adapter & cross-game benchmark (DAB-1865)`)
- **Merge-base**: `b2939c7` (precedes squash-merged `PR #139..#143` on `origin/main`)
- **Diff skew warning**:
  - Direct two-dot tree diff (`origin/main..HEAD`): **748** changed files.
  - Three-dot merge-base diff (`origin/main...HEAD`): **1,580** changed files (overcounts already-landed `PR #139..#143` content). Always branch landing PRs from `origin/main` and audit with two-dot tree diffs.
- **Workspace members**: `207` on `origin/main` -> `227` on `HEAD` (**+20 added**, `0` removed).
- **Root cause of external `Cargo.lock` churn**: **0** added crates and **0** modified existing crates introduce any brand-new non-Bevy direct external dependency. All **45** brand-new external package names in `HEAD:Cargo.lock` originate from **20** newly enabled `bevy 0.20.1` feature flags (plus **66** version-changed external crate names from lockfile drift).
- **Clean-room & formal readiness**:
  - `scripts/check_wall.py`: **PASS** (`2,088` scanned files, `0` violations).
  - `scripts/check_proof_ratchet.py`: **PASS** (`38` Kani, `76` Verus, `123` Lean, `163` `#![forbid(unsafe_code)]` `ef-*` crates vs baseline `146` in `HEAD` / `79` in `origin/main`, `0` escapes, `0` regressions).
  - All `20/20` newly added crates carry `#![forbid(unsafe_code)]` in `src/lib.rs` (note: `check_proof_ratchet.py` only globs `crates/ef-*/src/lib.rs`, so the 3 non-`ef-` crates are verified directly).

## 2. Exact Crate & Manifest Counts

| Metric | Count | Notes |
| --- | ---: | --- |
| Workspace members (`origin/main`) | 207 | Base `Cargo.toml` |
| Workspace members (`HEAD`) | 227 | `+20` added, `0` removed |
| Added crates total | 20 | `14` original Bevy/WASM (`G60-G80`) + `6` new `G98/G99` |
| - `fast_lane_leaf` | 4 | Zero new external deps, zero new Bevy features, no unlanded deps |
| - `fast_lane_chained` | 3 | Zero new external deps, zero new Bevy features, chained/dev-dep note |
| - `fast_lane_verify_locked` | 2 | `bevy_gizmos` subcrate already in `origin/main:Cargo.lock`; verify `--locked` |
| - `external_lockfile_trigger` | 7 | Directly declares new Bevy lockfile feature(s) (even when `optional = true`) |
| - `blocked_by_unlanded_trigger` | 4 | Clean manifest directly, runtime-depends on an unlanded trigger crate |
| Modified existing crate dirs (`origin/main..HEAD`) | 95 | Excludes the 20 added crates |
| Modified existing `Cargo.toml` files | 61 | Subset of the 95 modified dirs |
| - Adding new Bevy feature(s) | 46 | Trigger or pair with the 20 new Bevy features |
| - Adding new non-Bevy external dep(s) | 0 | All non-Bevy deps already locked on `origin/main` |

Non-Bevy dependencies already present in `origin/main:Cargo.lock`: `avian3d 0.8.0`, `bevy_replicon 0.45.11`, `clap 4.6.10`, `serde 1.0.229`, `serde_json 1.0.157`, `thiserror 1.0.69 / 2.0.21`, `console_error_panic_hook 0.1.7`, `wasm-bindgen 0.2.130`, `web-sys 0.3.107`.

## 3. `scripts/ci_scope.py` Audit & Regression Trap

`origin/main` carries the **newer, stricter** `scripts/ci_scope.py` with path-local root manifest fast-lane rules:

- `analyze_cargo_toml_change(origin/main..HEAD)`: **`ok=True`** (`46` affected dirs; only `[workspace].members` and path-local `[workspace.dependencies]` additions/removals).
- `analyze_cargo_lock_change(origin/main..HEAD)`: **`ok=False`** (fails closed because external `[[package]]` entries were added/version-changed).

> **CRITICAL REGRESSION WARNING**: `HEAD` (`8c9ce44`) still holds the pre-`PR #139..#143` versions of the following 4 CI scripts, which **lack** `analyze_cargo_toml_change` and `analyze_cargo_lock_change`:
> - `scripts/ci_scope.py`
> - `scripts/test_ci_scope.py`
> - `scripts/ci_timings.py`
> - `scripts/test_ci_timings.py`
>
> Landing PRs MUST keep `origin/main`'s copies of these 4 files. Overwriting them with `HEAD`'s copies would silently break the root-manifest fast-lane in CI.

## 4. `Cargo.lock` External Dependency Trigger Table

`Cargo.lock` delta between `origin/main` (`541` external names) and `HEAD` (`586` external names): **+45 brand-new external package names**, **-0 removed**, **~66 version-changed** (drift examples: `wasm-bindgen 0.2.130 -> 0.2.129`, `serde 1.0.229 -> 1.0.230`, `tokio 1.54.1 -> 1.55.0`).

> **Important Cargo resolver invariant**: Cargo resolves ALL optional dependencies and feature edges declared in every workspace member's `Cargo.toml` when writing `Cargo.lock`, even when `default = []` and `optional = true`. Do **not** copy `HEAD:Cargo.lock` onto fast-lane PRs; regenerate with `--offline` only from the clean `origin/main` baseline (and verify `--locked` on fast-lane PRs).

Origin/main enables **26** Bevy features. `HEAD` introduces **20** additional Bevy features:

| New Bevy Feature | Lockfile Impact | Brand-New External Package(s) / Edge | Example Added Crate(s) |
| --- | --- | --- | --- |
| `bevy_feathers` | external trigger | `bevy_feathers`, `bevy_scene`, `bevy_scene_macros` | `ef-arena-onboarding-quests`, `ef-roguelike-bevy-screens`, `ef-table-chat-whispers` |
| `bevy_ui_widgets` | external trigger | `bevy_ui_widgets` | existing HUD crates (`ef-arena-telemetry-hud`, `ef-arena-ux`, `ef-crossplatform-perf-hud`) |
| `bevy_audio` | external trigger | `bevy_audio`, `rodio`, `cpal`, `alsa`, `alsa-sys`, `coreaudio-rs`, `dasp_sample`, `hound`, `mach2`, `num-bigint`, `num-integer`, `num-rational`, `objc2-audio-toolbox`, `objc2-avf-audio`, `objc2-core-audio`, `objc2-core-audio-types` | `ef-card-art-audio-pipeline`, `ef-stem-mixer-hud` |
| `wav` | external trigger | pairs with `bevy_audio` / `rodio` | `ef-card-art-audio-pipeline`, `ef-stem-mixer-hud` |
| `bevy_pbr` | external trigger | `bevy_pbr`, `lz4_flex`, `twox-hash` (plus `bevy_anti_alias`, `bevy_post_process`, `bevy_mikktspace`) | `bevy-wesl-hosiery`, existing 3D/render crates |
| `bevy_gizmos_render` | external trigger | adds `bevy_pbr` edge on `bevy_gizmos_render` | existing `ef-bevy-renderer`, `ef-bevy-table-3d` (`3d-pbr`) |
| `bevy_gltf` | external trigger | `bevy_gltf`, `gltf`, `gltf-derive`, `gltf-json`, `base64`, `inflections` | existing `ef-bevy-renderer`, `ef-bevy-table-3d`, `ef-rig-anim`, `ef-vrm-summon-rig-bridge` |
| `bevy_animation` | external trigger | `bevy_animation`, `bevy_animation_macros`, `bitvec`, `funty`, `radium`, `tap`, `wyz` | existing `ef-combat-choreography-ux`, `ef-rig-anim`, `ef-vfx-timeline`, `ef-vrm-summon-rig-bridge` |
| `gltf_animation` | external trigger | pairs with `bevy_animation` + `bevy_gltf` | existing `ef-rig-anim`, `ef-stage3d-theater-player`, `ef-vrm-stage`, `ef-vrm-summon-rig-bridge` |
| `bevy_solari` | external trigger | `bevy_solari` | existing `ef-neural-render-frontier`, `ef-render-pathtrace`, `ef-solari-lighting` |
| `zstd_rust` | external trigger | `ruzstd`, `twox-hash` (on `bevy_image`; `ktx2` also added on `bevy_image`) | `bevy-wesl-hosiery`, existing render/shader crates |
| `meshlet` | external trigger | feature on `bevy_pbr` | existing `ef-virtual-geometry` |
| `webgpu` | external trigger | `wgpu-core-deps-wasm` (via `wgpu-core`) | `ef-bevy-web-app` |
| `webgl2` | external trigger | `wgpu-core-deps-wasm` (via `wgpu-core`) | `ef-bevy-web-app` |
| `android-game-activity` | external trigger | `jni 0.21.1` -> `cesu8` (Android target edge) | `ef-bevy-web-app` |
| `bevy_gizmos` | verify `--locked` | subcrate already in `origin/main:Cargo.lock` | `ef-interactive-tutorial-flow`, `ef-targeting-arrow-ux` |
| `bevy_image` | verify `--locked` | subcrate already in `origin/main:Cargo.lock` | existing `ef-procedural-card-art` |
| `picking` | verify `--locked` | `bevy_picking` already in `origin/main:Cargo.lock` | existing `ef-bevy-renderer`, `ef-bevy-table-3d` |
| `custom_cursor` | verify `--locked` | no new package name in lockfile | `ef-bevy-web-app`, existing `ef-arena-bevy-gui` |
| `touch` | verify `--locked` | no new package name in lockfile | existing `ef-mobile-touch-shell` |

Note on `Cargo.lock` version-changed names: the `66` version-changed existing crates are unrelated to adding the 20 new crates; isolating them prevents accidental downgrade/churn (`wasm-bindgen 0.2.130 -> 0.2.129`, etc.) on fast-lane PRs.

## 5. Complete Classification of All 20 Unlanded Crates

| Batch | Crate | Cohort | Classification | `forbid(unsafe)` | Direct Trigger / Dependency Note |
| --- | --- | --- | --- | --- | --- |
| `PR-144` | `avian-avbd-cloth` | `g98_g99` | `fast_lane_leaf` | Yes | Zero new external deps, zero new Bevy features |
| `PR-144` | `avian-fluid-sim` | `g98_g99` | `fast_lane_leaf` | Yes | Zero new external deps, zero new Bevy features |
| `PR-144` | `ef-asset-prompt-forge` | `g98_g99` | `fast_lane_leaf` | Yes | Zero new external deps, zero new Bevy features |
| `PR-144` | `ef-hoyo-model-catalog` | `g98_g99` | `fast_lane_leaf` | Yes | Zero new external deps, zero new Bevy features |
| `PR-144` | `ef-hoyo-import` | `g98_g99` | `fast_lane_chained` | Yes | Depends on `ef-hoyo-model-catalog` (same batch) |
| `PR-145` | `ef-commander-smart-bots` | `original_14` | `fast_lane_chained` | Yes | Omit/gate dev-dep `ef-interactive-tutorial-flow` until PR #147 |
| `PR-145` | `ef-oracle-ability-synthesizer` | `original_14` | `fast_lane_chained` | Yes | Omit/gate dev-dep `ef-card-art-audio-pipeline` until PR #150 |
| `PR-147` | `ef-interactive-tutorial-flow` | `original_14` | `fast_lane_verify_locked` | Yes | `bevy_gizmos` (optional) - verify `--locked` |
| `PR-147` | `ef-targeting-arrow-ux` | `original_14` | `fast_lane_verify_locked` | Yes | `bevy_gizmos` (optional) - verify `--locked` |
| `PR-148` | `ef-arena-onboarding-quests` | `original_14` | `external_lockfile_trigger` | Yes | `bevy_feathers` (optional, still resolved in lockfile) |
| `PR-148` | `ef-roguelike-bevy-screens` | `original_14` | `external_lockfile_trigger` | Yes | `bevy_feathers` (optional, still resolved in lockfile) |
| `PR-148` | `ef-table-chat-whispers` | `original_14` | `external_lockfile_trigger` | Yes | `bevy_feathers` (optional, still resolved in lockfile) |
| `PR-149` | `ef-replicon-commander-sync` | `original_14` | `blocked_by_unlanded_trigger` | Yes | Runtime-depends on `ef-table-chat-whispers` (PR #148) |
| `PR-149` | `ef-bevy-rules-ecs` | `original_14` | `blocked_by_unlanded_trigger` | Yes | Runtime-depends on `ef-replicon-commander-sync`; gate dev-dep `ef-bevy-table-3d/3d-pbr` until PR #151 |
| `PR-149` | `ef-ws-multiplayer-gateway` | `original_14` | `blocked_by_unlanded_trigger` | Yes | Runtime-depends on `ef-replicon-commander-sync` (dev-dep `ef-table-chat-whispers`) |
| `PR-150` | `ef-card-art-audio-pipeline` | `original_14` | `external_lockfile_trigger` | Yes | `bevy_audio`, `wav` (optional, still resolved in lockfile) |
| `PR-150` | `ef-stem-mixer-hud` | `original_14` | `external_lockfile_trigger` | Yes | `bevy_audio`, `wav` (optional, still resolved in lockfile) |
| `PR-150` | `ef-wasm-web-client` | `original_14` | `blocked_by_unlanded_trigger` | Yes | Runtime-depends on onboarding, stem-mixer, chat, targeting (all landed by PR #150) |
| `PR-151` | `bevy-wesl-hosiery` | `g98_g99` | `external_lockfile_trigger` | Yes | Unconditional `bevy_pbr`, `zstd_rust` |
| `PR-152` | `ef-bevy-web-app` | `original_14` | `external_lockfile_trigger` | Yes | `android-game-activity`, `custom_cursor`, `webgl2`, `webgpu` (optional) |

### Horizon (NOT yet in `HEAD` `8c9ce44`)

- `ef-wiki-voice-catalog` (`DAB-1864`, branch `feat/g99-wiki-voices`, commit `c5c51ed`): zero external crate churn (`clap`, `serde`, `serde_json`, `thiserror`), `#![forbid(unsafe_code)]`, eligible for fast-lane follow-up (`PR #153` or appended to `PR #144` after merging to unified head).
- Active `G100` worktrees (`feat/g100-gpu-scenes` `DAB-1866`, `feat/g100-cmdr-e2e` `DAB-1868`): re-audit with `scripts/audit_main_landing_batches.py` after they merge into the integration branch.

## 6. Ordered `PR #144..#152` Landing Train Plan

| PR | Lane | Title | Added Crates | New Bevy Trigger(s) | Expected CI Scope |
| --- | --- | --- | --- | --- | --- |
| **PR #144** | `fast_lane` | G98/G99 zero-churn leaf & chained crates | `avian-avbd-cloth`, `avian-fluid-sim`, `ef-asset-prompt-forge`, `ef-hoyo-model-catalog`, `ef-hoyo-import` | none | targeted `-p <crates> -p ef-boundaries` |
| **PR #145** | `fast_lane` | Headless G61-G62 smart-bots & oracle synthesizer | `ef-commander-smart-bots`, `ef-oracle-ability-synthesizer` | none | targeted `-p <crates> -p ef-boundaries` (dev-deps gated) |
| **PR #146** | `fast_lane` | Formal ratchets, non-`ci_scope` tooling, pure-ASCII docs | *(docs/formal/tooling only)* | none | `lightweight` + `docs_only` (preserve `origin/main` `ci_scope.py`!) |
| **PR #147** | `verify_locked` | `bevy_gizmos` UX overlays | `ef-interactive-tutorial-flow`, `ef-targeting-arrow-ux` | `bevy_gizmos` | targeted `-p` if `--locked` keeps external lockfile unchanged |
| **PR #148** | `external_lockfile` | Batch A: `bevy_feathers` + `bevy_ui_widgets` UI wave | `ef-arena-onboarding-quests`, `ef-roguelike-bevy-screens`, `ef-table-chat-whispers` (+ existing HUD crates) | `bevy_feathers`, `bevy_ui_widgets` | full `--workspace` (+4 external names) |
| **PR #149** | `fast_lane` | Replicon commander sync, ECS rules & WS gateway | `ef-replicon-commander-sync`, `ef-bevy-rules-ecs`, `ef-ws-multiplayer-gateway` | none (post-PR #148) | targeted `-p` (gate `ef-bevy-table-3d/3d-pbr` dev-dep until PR #151) |
| **PR #150** | `external_lockfile` | Batch B: `bevy_audio` + `wav` & `ef-wasm-web-client` | `ef-card-art-audio-pipeline`, `ef-stem-mixer-hud`, `ef-wasm-web-client` (+ existing audio crates) | `bevy_audio`, `wav` | full `--workspace` (+16 external audio names) |
| **PR #151** | `external_lockfile` | Batch C: 3D PBR, GLTF, animation, Solari, `zstd_rust` | `bevy-wesl-hosiery` (+ existing 3D/VRM/shader/Solari/meshlet crates incl. `ef-vrm-summon-rig-bridge`) | `bevy_pbr`, `bevy_gizmos_render`, `bevy_gltf`, `bevy_animation`, `gltf_animation`, `bevy_solari`, `zstd_rust`, `meshlet` | full `--workspace` |
| **PR #152** | `external_lockfile` | Batch D: Web/mobile runner & unified desktop/MCP shell | `ef-bevy-web-app` (+ unified `ef-arena-bevy-gui`, `ef-game-app`, `ef-engine-mcp`, `ef-mobile-touch-shell`) | `webgpu`, `webgl2`, `android-game-activity`, `custom_cursor`, `touch` | full `--workspace` |

## 7. `check_wall.py` & `proof-ratchet` Readiness

- **`scripts/check_wall.py --json`**:
  - Status: **PASS** (exit code `0`)
  - Scanned files: `2,088`
  - Violations: `0`
- **`scripts/check_proof_ratchet.py --json`**:
  - Status: **PASS** (exit code `0`)
  - `kani_harnesses`: `38` (baseline `38` on both `origin/main` and `HEAD`)
  - `verus_proof_fns`: `76` (baseline `76` on both `origin/main` and `HEAD`)
  - `lean_theorems`: `123` (baseline `123` on both `origin/main` and `HEAD`)
  - `forbid_unsafe_game_crates`: `163` observed vs `146` baseline in `HEAD` (`79` in `origin/main`). `+17` protected `ef-*` crates are ready for monotonic `--update` during PR #146.
  - `escapes`: `0`
  - `missing_protected_crates`: `0`
  - `regressions`: `0`

## 8. Step-by-Step `@verifier` Merge-Train Checklist (`PR #144+`)

1. **Branch hygiene**:
   - Create each PR branch cleanly from current `origin/main` (`git checkout -b feat/pr144-... origin/main`).
   - Do **not** merge `HEAD` wholesale and do **not** push/stage `assets/rules/MagicCompRules-20261106.txt`.
   - Confirm zero AI attribution in commits, PR bodies, code, and docs.
2. **Protect `origin/main` CI scripts**:
   - Verify `git diff origin/main..HEAD -- scripts/ci_scope.py scripts/test_ci_scope.py scripts/ci_timings.py scripts/test_ci_timings.py` is empty unless a dedicated CI-infra PR intentionally modifies them.
3. **Run deterministic landing audit**:
   - `python3 scripts/audit_main_landing_batches.py --base origin/main --head HEAD`
   - For fast-lane PRs (`PR #144`, `#145`, `#147`, `#149`): confirm `analyze_cargo_toml_change` is `ok=True` and `analyze_cargo_lock_change` is `ok=True` (zero external `[[package]]` entries added, removed, or version-bumped).
4. **Offline Cargo gates (with RAM guard `CARGO_BUILD_JOBS=2`, `-j 2`)**:
   - `cargo fmt --check` on touched crates
   - `cargo clippy --offline --locked -j 2 <touched -p flags> --all-targets -- -D warnings`
   - `cargo test --offline --locked -j 2 <touched -p flags>`
   - `cargo check --offline --locked -j 2 --target wasm32-unknown-unknown --lib <wasm-clean -p flags>`
5. **Wall, ratchet, ASCII, and spoiler checks**:
   - `python3 scripts/check_wall.py` (expect `0` violations)
   - `python3 scripts/check_proof_ratchet.py` (expect `PASS`, `0` escapes, `0` regressions)
   - Verify pure ASCII and zero spoiler leaks on all added/modified docs and manifests.
6. **External-lockfile PRs (`PR #148`, `#150`, `#151`, `#152`)**:
   - Confirm only the expected Bevy feature trigger family from Section 4 entered `Cargo.lock` and no unrelated crate versions drifted.
   - Wait for full `--workspace` CI green (`rust-native`, `rust-wasm`, `cargo-deny`, `lightweight`) before squash-merging to `origin/main`.
   - Rebase the next PR in the train onto the updated `origin/main` SHA before opening it.
