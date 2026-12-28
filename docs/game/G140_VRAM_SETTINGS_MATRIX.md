# G140 Four-Tier Estimated GPU VRAM Settings Matrix

Integration test suite added at
`crates/ef-live-settings/tests/g140_vram_tier_matrix_tests.rs` reusing
`ef-live-settings` public APIs (`HardwareProfile`, `HardwarePreset`,
`estimate_vram`, `estimate_fps`, `recommend_settings`, `requires_restart`).

> Note: Every VRAM figure and FPS projection produced by `ef-live-settings` is
> a deterministic **estimated VRAM budget** / modeled projection, NOT a live GPU
> hardware benchmark.

## Tested Hardware Tiers

1. **RTX 4090 24GB** (`HardwarePreset::DesktopRtx4090_24Gb`, target `120` FPS, discrete, HW RT)
2. **RTX 3070 8GB** (`HardwarePreset::MidRange_8Gb`, target `60` FPS, discrete, HW RT)
3. **Steam Deck 16GB UMA** (`16_384` MB total / `2_048` MB OS reserved, target `30` FPS, unified memory, no HW RT)
4. **WebGPU/WASM 2GB** (`HardwarePreset::IntegratedWebGpu_2Gb`, target `30` FPS, shared memory, no HW RT)

## Verified Invariants

- **Budget Fit & Segment Accounting**: Every recommended profile passes
  `validate()`, satisfies `total_estimated_mb == sum_segments()`, fits inside
  `available_budget_mb`, and classifies as `VramStatus::Green` with non-negative
  headroom.
- **Zero-Restart Live Switching**: Every pairwise transition across all 4
  recommended tier profiles emits `requires_app_restart == false` on every
  `SettingChangePlan`, and identical transitions emit zero plans.
- **Monotonic Preset Cost Ordering**: Across all 4 hardware tiers, estimated
  VRAM strictly increases across `Low < Medium < High < Ultra < Cinematic`.
