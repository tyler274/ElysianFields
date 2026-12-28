# G142 Tabletop Weather & Gem-Foil VFX Bridge (`DAB-3009`)

Pure-Rust, `wasm32`-clean, `#![forbid(unsafe_code)]` FX descriptor bridges for
`crates/ef-vfx-summon` and `crates/ef-bevy-table-3d` (zero `Cargo.toml` /
`Cargo.lock` / rules edits).

## Helpers Added

1. **`crates/ef-vfx-summon/src/weather_gem_fx.rs`** (re-exported from `lib.rs`):
   - `WeatherGemVfxInput` / `WeatherGemVfxDescriptor`
   - `lightning_flash_at_delay_ms(raw_flash, raw_delay_ms, reduced_motion)`
   - `build_weather_gem_vfx_descriptor(&input)`
   - Bounds and safety:
     - Non-finite `rain_intensity`, `storm_wetness`, `lightning_flash` sanitize
       to `0.0`; non-finite `thunder_delay_ms` sanitizes to
       `MAX_THUNDER_DELAY_MS` (`60_000.0`).
     - Delay attenuation `1 / (1 + delay_ms / 6_000.0)` is strictly finite and
       monotonically non-increasing in `thunder_delay_ms`.
     - `reduced_motion == true` caps `flash_intensity <= 0.15`,
       `rain_streak_density <= 0.25`, `intaglio_parallax_depth <= 0.35`,
       `gem_foil_shimmer <= 0.5`, sets `rivulet_scroll_speed = 0.0`, and clamps
       `particle_scale_factor = 0.25`.
2. **`crates/ef-bevy-table-3d/src/weather_gem_bridge.rs`** (re-exported from `lib.rs`):
   - `TabletopAtmosphereFxInput` / `TabletopAtmosphereFxDescriptor`
   - `build_tabletop_atmosphere_fx(&input, base_variant)`
   - Bounds and safety:
     - Uses endpoint-exact lerp
       `dry * (1.0 - wetness) + floor * wetness` between `0.65` and `0.04` so
       `wetness == 1.0` hits exact `0.04` in `f32`.
     - Reuses `gemcut_bridge::clamp_emissive_preserving_hue` for WebGL2
       `ldr_safe` hue-preserving clamping (`<= 0.80` base emissive).
     - `reduced_motion == true` zeroes `arena_puddle_ripple_amp` and
       `thunder_camera_shake_amp`, caps flash scaling at `0.15`, and bounds
       `gem_foil_emissive_scale <= 1.1`.

## Regression Tests Added

- `crates/ef-vfx-summon/tests/g142_weather_gem_vfx_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `non_finite_inputs_sanitize_to_bounded_finite_vfx_descriptor`
  - `reduced_motion_caps_flash_stops_rivulets_and_scales_particles`
  - `thunder_delay_attenuation_and_gem_score_monotonicity`
- `crates/ef-bevy-table-3d/tests/g142_tabletop_fx_bridge_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `non_finite_inputs_sanitize_cleanly_across_all_variants`
  - `wetness_lowers_roughness_and_ldr_safe_preserves_hue_ceiling`
  - `reduced_motion_zeroes_shake_and_ripples_and_caps_flash`

## Verified Offline Gates

- `cargo fmt -p ef-vfx-summon -p ef-bevy-table-3d -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-vfx-summon -p ef-bevy-table-3d --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-vfx-summon -p ef-bevy-table-3d --lib --tests`: PASS (`73/73`)
  - `ef-bevy-table-3d`: `48/48` (`lib` 5, `fx_polish_tests` 7, `g140_bevy_table_3d_audit_tests` 4, `g140_bevy_table_3d_qa_tests` 3, `g141_bevy_table_3d_qa` 4, `g142_tabletop_fx_bridge_qa` 3, `gemcut_bridge_tests` 3, `scene_3d_pbr` 0, `swarm_badge_3d_bridge` 1, `table_slot_and_orbit_bounds_tests` 2, `tabletop_runtime` 16)
  - `ef-vfx-summon`: `25/25` (`lib` 0, `g140_vfx_summon_audit_tests` 3, `g140_vfx_summon_qa_tests` 3, `g141_vfx_summon_qa` 3, `g142_weather_gem_vfx_qa` 3, `particle_budget_and_lod_bounds_tests` 2, `vfx_and_audio` 11)
- `python3 scripts/check_wall.py`: PASS (`3659 file(s) scanned, 0 violations` prior to adding this doc; re-verified before commit)
