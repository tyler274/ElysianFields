# G136 Headless-Crate Bevy Boundary Audit

Read-only architectural audit of the 3 `HeadlessCrateDependsOnBevy` violations
reported by `ef-boundaries::workspace_boundaries`.

## Root Cause Summary

All three flagged crates are **already properly feature-gated** with
`default = []` and `optional = true` on their `bevy` dependencies. They fail
`scn_m3_0020_workspace_manifests_satisfy_all_architecture_boundaries` because:

1. `is_headless_crate` (`crates/ef-boundaries/src/lib.rs:193-216`) classifies
   every crate ending in `-server` or `-core` as headless.
2. `parse_dependency_names` (`crates/ef-boundaries/src/lib.rs:412-435`) collects
   every key under `[dependencies]` without distinguishing `optional = true`
   plugin dependencies from unconditional default dependencies.

## Per-Crate Findings

### 1. `ef-multiplayer-pod-server`
- **Manifest**: `crates/ef-multiplayer-pod-server/Cargo.toml`
  - Line 13: `default = []`
  - Lines 14-20: `bevy-replicon-plugin = ["dep:bevy", "dep:bevy_replicon", ...]`
  - Lines 23-28: `bevy = { workspace = true, optional = true, features = ["std", "async_executor", "bevy_state"] }` and `bevy_replicon = { workspace = true, optional = true }`
- **Source gating**: `src/lib.rs:11,35` gates `replicon_plugin` behind
  `#[cfg(feature = "bevy-replicon-plugin")]`.
- **Classification**: **Legitimate opt-in server plugin** (zero Bevy in default
  build). Do not remove the feature-gated plugin; recognize `optional = true`
  non-default deps in `ef-boundaries` (or extract the plugin into a separate
  `ef-multiplayer-pod-replicon` crate if strict manifest purity is preferred).

### 2. `ef-commander-dedicated-server`
- **Manifest**: `crates/ef-commander-dedicated-server/Cargo.toml`
  - Line 13: `default = []`
  - Lines 14-20: `bevy-replicon-plugin = ["dep:bevy", "dep:bevy_replicon", ...]`
  - Lines 24-29: `bevy = { workspace = true, optional = true, features = ["std", "async_executor", "bevy_state"] }` and `bevy_replicon = { workspace = true, optional = true }`
- **Source gating**: `src/lib.rs:15,56` gates `replicon_plugin` behind
  `#[cfg(feature = "bevy-replicon-plugin")]`.
- **Classification**: **Legitimate opt-in server plugin** (zero Bevy in default
  build). Same remediation as `ef-multiplayer-pod-server`.

### 3. `bevy-weather-core`
- **Manifest**: `crates/bevy-weather-core/Cargo.toml`
  - Line 13: `default = []`
  - Line 14: `bevy-plugin = ["dep:bevy"]`
  - Lines 17-26: `bevy = { workspace = true, optional = true, features = ["std", "bevy_asset", "bevy_color", "bevy_core_pipeline", "bevy_light", "bevy_pbr", "bevy_render", "zstd_rust"] }`
- **Source gating**: `src/lib.rs:20,30,44`, `src/state.rs:3-4,342`,
  `src/plugin.rs:4-8`, and `src/lightning.rs:4` all gate `bevy` behind
  `#[cfg(feature = "bevy-plugin")]`.
- **Classification**: **Legitimate Bevy companion crate** (prefix `bevy-`,
  zero Bevy in default build). Fits an explicit `bevy-*` exclusion or
  optional-dep awareness in `ef-boundaries`.

## Recommended Minimal Remediation PR Plan

Option A (preferred, smallest diff, protects future regressions):
- Update `crates/ef-boundaries/src/lib.rs`:
  1. Extend `parse_dependency_names` (or add a companion parser returning
     `(name, is_optional)`) to parse inline `optional = true` entries and the
     `[features]` `default = [...]` list.
  2. Skip `bevy` / `bevy_*` deps that are **both** `optional = true` **and**
     not enabled by `default` features in `audit_manifest_dependencies`.
  3. Keep unconditional `bevy` deps on any `-core`/`-server`/`-domain` crate
     failing closed (zero weakening of the architecture guard).
- Add regression tests in `crates/ef-boundaries/tests/workspace_boundaries.rs`
  covering both:
  - optional non-default `bevy` passes cleanly,
  - optional `bevy` enabled by `default = ["bevy-plugin"]` still fails closed.

Exact files for follow-up PR:
- `crates/ef-boundaries/src/lib.rs`
- `crates/ef-boundaries/tests/workspace_boundaries.rs`

Verification commands:
- `cargo fmt -p ef-boundaries -- --check`
- `cargo clippy -j 2 -p ef-boundaries --all-targets --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-boundaries --offline --locked`
- `python3 scripts/check_wall.py`
