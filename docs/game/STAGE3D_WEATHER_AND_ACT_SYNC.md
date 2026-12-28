# Stage3D Weather Lighting, 5-Act/1-Act Sync, and Spoiler Guard

Pure-integer, zero-float, `wasm32`-clean Stage3D lighting and act timeline module in
`crates/ef-stage3d-theater-player/src/weather_lighting_and_act_sync.rs`.

## Overview

1. **5-Act Main Book / 1-Act Novella Granularity (`StageWorkKind`, `is_valid_act_number`)**
   - Enforces `MAIN_BOOK_ACT_COUNT = 5` and `NOVELLA_ACT_COUNT = 1`.
2. **Weather-Reactive Stage Lighting (`StageWeatherMode`, `build_stage_weather_lighting`)**
   - Pure basis-point (`0..=10_000`) rain, fog, wetness specular sheen, and lightning
     flash tint/intensity; forces flash intensity to `0` when `reduced_motion == true`.
3. **`343 m/s` Flash-to-Crack Thunder Sync (`stage_thunder_delay_ms`, `schedule_stage_act_sync`)**
   - Computes `thunder_crack_ms = act_start_ms + flash_offset_ms + delay_ms` for storm
     and squall weather modes.
4. **Book 1-4B Spoiler Firewall Guard (`scrub_stage_caption_ascii`)**
   - Delegates directly to `ef_core::spoiler_norm::{contains_gated_spoiler, scrub_gated_spoiler}`
     (strict `< SPOILER_BOOK_5A_INDEX = 5`) and sanitizes output to pure ASCII.
5. **Deterministic Bundle Digest (`build_stage_weather_act_bundle`)**
   - Reuses `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}` (zero new `fnv1a_*` helpers).

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_main_book_5_acts_novella_1_act`: proves `MainBook == 5`, `Novella == 1`, and
  exact `1..=required_act_count` validation bounds.
- `verify_reduced_motion_flash_intensity_bounded`: proves flash intensity stays in
  `0..=10_000` BPS and equals `0` whenever `reduced_motion` is enabled.
