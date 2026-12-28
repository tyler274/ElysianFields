# G127 Neural Rendering Frontier `RenderApp` View Node

## Overview

`crates/ef-bevy-renderer/src/neural_frontier.rs` (`#![forbid(unsafe_code)]`,
zero `Cargo.toml`/`Cargo.lock` edits, zero new `fn fnv1a_*` helpers) integrates
neural rendering frontier dispatch configuration and extraction directly into
`ef-bevy-renderer`'s Bevy `0.20.1` schedule-based `RenderGraph`:

- **`TTB-DVSM`** zero-KV-cache fast-weight config (`ttb_dvsm_kv_cache_bytes == 0`).
- **`8DNA`** cooperative-vector MLP tile width (`NEURAL_COOP_VEC_TILE_WIDTH = 8`).
- **Hosiery PSR** anisotropic dispatch parameters (finite `0.0..=1.0`, bounded
  workgroups `1..=4_096` per axis).
- **`ExtractResourcePlugin<NeuralFrontierRenderConfig>`** syncing main-world
  configuration into `RenderApp` during `ExtractSchedule`.
- **`NeuralFrontierRenderGraphNode`** (`SystemSet`) ordered strictly between
  `EfNrcCacheNode` and `EfUpscalerCompositeNode` inside
  `RenderGraphSystems::Render`.

## Honest Capability State (`NeuralRenderGraphStatus`)

| State | Meaning |
| --- | --- |
| `SolariRenderGraphReady` | `RenderApp` attached on `DesktopHardwareRt` with explicit `solari_rt_available = true` |
| `DeferredPbrFallback` | `RenderApp` attached without Solari RT enablement (or after fail-closed config rejection) |
| `HeadlessNoRenderApp` | Headless CI/unit-test `App` with no `RenderApp` sub-app attached |

Default `NeuralFrontierRenderConfig::solari_rt_available` is `false` so headless
and non-RT builds never over-claim live hardware ray-tracing readiness. No RTX
4090 GPU execution was run for this task.

## Verification

- `cargo fmt -p ef-bevy-renderer -- --check`
- `cargo clippy -p ef-bevy-renderer --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo test -p ef-bevy-renderer --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
