# Wave G141 VRAM Budget Table Parity Audit (`DAB-2985`)

Audit of all four VRAM budget / ceiling models across `ef-live-settings`,
`ef-crossplatform-perf-hud`, and `ef-playable-shell` on branch
`feat/g141-vram-table-parity` (base `a9e5e0db`). Zero `Cargo.toml`,
`Cargo.lock`, or production source files were modified.

## Exact Numeric Comparison Across All 4 Models

### 1. Platform / Adapter Budget Ceilings (MiB)

| Tier / Adapter | Model A (`ef-live-settings::vram_estimator`) Total / Reserve / Usable | Model B (`ef-live-settings::dlss5_hot_reload`) Total / 10% Reserve / Usable | Model C (`ef-crossplatform-perf-hud`) Raw Ceiling | Model D (`ef-playable-shell`) Default Budget |
| --- | --- | --- | --- | --- |
| RTX 4090 / 24 GiB | `24_576 / 1_280 / 23_296` (discrete) | `24_576 / 2_457 / 22_119` | _(missing; Desktop = `8_192`)_ | _(uses `4_096` default)_ |
| Discrete 16 GiB | _(missing)_ | `16_384 / 1_638 / 14_746` | _(missing)_ | _(missing)_ |
| Discrete 12 GiB | _(missing)_ | `12_288 / 1_228 / 11_060` | _(missing)_ | _(missing)_ |
| Mid-Range / 8 GiB | `8_192 / 896 / 7_296` (discrete) | `8_192 / 819 / 7_373` | `8_192` (Desktop, 0 OS reserve) | _(missing)_ |
| Laptop 6 GiB | `6_144 / 768 / 5_376` (discrete) | _(missing)_ | _(missing)_ | _(missing)_ |
| Mobile SoC 4 GiB | `4_096 / 1_024 / 3_072` (unified) | _(missing)_ | `1_848` (labeled "4 GB SoC class") | `4_096` (`LiveShellSettings::default()`) |
| WebGPU / 2 GiB | `2_048 / 384 / 1_664` (unified) | `2_048 / 204 / 1_844` (`MobileWebGpu`) | `1_024` (`BrowserWasm`) | _(missing)_ |

Observed reserve drift on shared nominal capacities (Model A vs Model B):
- `24_576 MiB`: `23_296` vs `22_119` (`1_177 MiB` difference)
- `8_192 MiB`: `7_296` vs `7_373` (`77 MiB` difference)
- `2_048 MiB`: `1_664` vs `1_844` (`180 MiB` difference)

Note: `ef-crossplatform-perf-hud::negotiator` additionally defines per-tier
`arena_budget_bytes` (`4 GiB`, `2 GiB`, `192 MiB`, `128 MiB`, `512 MiB`,
`256 MiB`) and `BROWSER_WASM_HEAP_BUDGET_MB = 256`.

### 2. Static Preset Footprints (MiB)

| Preset Level | Model C (`apply_zero_restart_preset_pure`, all toggles ON) | Model D (`ShellQualityTier::estimated_vram_mib`) | Model B Fixed Feature Costs |
| --- | --- | --- | --- |
| Low / 4 GB Mobile | `688` (`320 + 256 + 64 + 48`) | `992` (`Low4GbMobile`) | `BASE_SCENE = 1_536` |
| Medium / Balanced 60 | `1_376` (`640 + 512 + 128 + 96`) | `1_848` (`Balanced60`) | `+ RAYTRACED_AUDIO = 256` (`1_792`) |
| High / High Desktop | `2_752` (`1_280 + 1_024 + 256 + 192`) | `3_278` (`HighDesktop`) | `+ NEURAL_PT = 3_072` (`4_864` total) |
| Ultra | `5_504` (`2_560 + 2_048 + 512 + 384`) | `7_291` (`Ultra`) | - |
| Cinematic Full RT | _(missing; clamped to `5_504`)_ | `13_006` (`CinematicFullRt`) | - |

Cross-model threshold mismatches:
- `ShellQualityTier::Balanced60` (`1_848 MiB`) equals `MOBILE_VRAM_BUDGET_MB`
  (`1_848 MiB`) in Model C, which evaluates to `100%` -> `OverBudget`
  (`>= 95%`), exceeds Model B `MobileWebGpu` usable (`1_844 MiB`) by `4 MiB`,
  and exceeds Model A `IntegratedWebGpu_2Gb` usable (`1_664 MB`) by `184 MB`.
- `ShellQualityTier::CinematicFullRt` (`13_006 MiB`) exceeds Model C `Desktop`
  (`8_192 MiB`) and Model B `Discrete12GiB` usable (`11_060 MiB`).

### 3. Headroom Warning Threshold Schemes (3 Distinct Policies)

- Model A (`classify_vram_status`): discrete fixed MB floors (`Green >= 1_024`,
  `Yellow >= 256`, `Red < 256` or over); unified proportional floors
  (`Green >= clamp(avail/5, 128, 1_024)`, `Yellow >= clamp(avail/12, 64, 256)`).
- Model B (`evaluate_dlss5_vram_budget`): binary `<= usable_budget_mib`
  (no yellow warning band; clamps `NativeSolariNeuralPt` to fallback).
- Model C (`estimate_vram_budget_pure`): `Safe < 85%`, `Warn 85..=94%`,
  `OverBudget >= 95%` or `total > budget` (`ARENA_WATERMARK_HIGH_PCT` /
  `ARENA_WATERMARK_CRITICAL_PCT`).
- Model D (`classify_vram_budget`): `Green <= 80%`, `Amber 81..=100%`,
  `RedOverBudget > 100%` or `budget == 0`.

### 4. Overflow Safety

- Model A: `u64` `saturating_add` across all 9 buckets; `i64::try_from` clamped
  headroom.
- Model B: `u32` `saturating_add` for base/audio/cache/neural; `u64` math for
  `10%` reserve.
- Model C: `u64` `saturating_add` across four `u32` inputs; `u128` percentage
  calculation; safe against `4 * u32::MAX`.
- Model D: `u64` multiplication `(estimated as u64) * 10 > (budget as u64) * 8`;
  overflow-free across all `u32`.

## Phase 2 DRY Consolidation Plan

1. Promote a single canonical `GpuBudgetTable` (nominal capacity, OS reserve,
   usable budget, and platform ceilings) into a shared zero-dependency crate
   (e.g., `ef-core` or `ef-stage3d-core`).
2. Derive Model A `HardwareProfile` and Model B `GpuVramTier` OS reserves from
   that single policy (deciding fixed-MB vs `10%` BPS explicitly).
3. Align Model C `MOBILE_VRAM_BUDGET_MB` with Model A/D (`3_072 MiB` usable for
   4 GiB SoC vs `1_848 MiB` `Balanced60` preset footprint) and standardize
   warning band thresholds (`80/95` or `85/95` BPS) across Models C and D.

## G142.11 Reconciliation Status (`ef-live-settings`)

- Added `GpuVramTier::MobileSoc4GiB` (`4_096` total / `3_687` usable MiB, rank `5`)
  and `GpuVramTier::Laptop6GiB` (`6_144` total / `5_530` usable MiB, rank `6`),
  preserving existing discriminants `0..=4` and `from_rank(0..=4)`.
- Added `GpuVramTier::ALL`, `is_mobile_or_webgpu()`, `is_discrete()`,
  `from_hardware_preset(HardwarePreset)` (bijective 1-to-1 coverage of all 5
  `HardwarePreset` variants), and `classify_usage_status(u32)` delegating
  directly to `vram_estimator::classify_vram_status` so both internal models
  share one warning-band policy.
- Preserved existing OS-reserve contracts (Model A fixed per-preset MB reserves
  vs Model B uniform `10%` `OS_VRAM_HEADROOM_BPS`) so zero existing API or test
  contracts break.
- Added `crates/ef-live-settings/tests/g142_vram_reconcile_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests).

## G142.21 Shell & Perf-HUD Alignment Status

- Neither `ef-playable-shell` nor `ef-crossplatform-perf-hud` depends on
  `ef-live-settings` (zero `Cargo.toml` edits permitted in this wave).
- Added aligned 7-tier `GpuVramTier::ALL` summary helpers using exact 10% OS
  reserves (`CANONICAL_VRAM_TIER_SPECS` / `summarize_preset_vram_bands` in
  `ef-playable-shell`; `CANONICAL_PERF_HUD_VRAM_TIERS` /
  `classify_usage_against_budget_pure` / `summarize_vram_bands_across_tiers` in
  `ef-crossplatform-perf-hud`).
- Refactored `estimate_vram_budget_pure` in `ef-crossplatform-perf-hud` to reuse
  `classify_usage_against_budget_pure` without changing any existing constants,
  signatures, or Kani proofs.
- Added `crates/ef-playable-shell/tests/g142_vram_band_parity_qa.rs` (2 tests)
  and `crates/ef-crossplatform-perf-hud/tests/g142_vram_band_parity_qa.rs`
  (2 tests).
- Remaining Phase 3 follow-up (requires `Cargo.toml` edit approval): hoist
  `GpuVramTier` into `ef-core` so all three crates share a single type with zero
  mirrored tier constants.

## New Tests & Verification Gates

- `crates/ef-live-settings/tests/g141_vram_parity_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
- `crates/ef-crossplatform-perf-hud/tests/g141_vram_parity_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`: pass (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-live-settings -p ef-crossplatform-perf-hud -p ef-playable-shell --lib --tests`: pass (**107/107**)
  - `ef-crossplatform-perf-hud`: **50/50** (0 unit + 0 bevy_plugin + 4 g140 audit + 4 g140 qa + 4 g141 perf hud + 2 g141 vram parity + 34 perf_hud + 2 bounds)
  - `ef-live-settings`: **23/23** (0 unit + 0 bevy_plugin + 2 dlss5 hot reload + 3 g140 audit + 3 g140 vram matrix + 4 g141 live settings + 3 g141 vram parity + 8 live_settings)
  - `ef-playable-shell`: **34/34** (21 unit + 3 g140 audit + 3 g140 qa + 5 g141 qa + 2 live_settings_and_a11y)
- Clean-room scan and `python3 scripts/check_wall.py`: recorded at commit time.
