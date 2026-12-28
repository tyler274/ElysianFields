# Arena Board Preset VRAM Tier & Kinetic Theme Bounds

Module: `crates/ef-arena-board-presets/src/preset_budget_and_theme_bounds.rs`
Tests: `crates/ef-arena-board-presets/tests/preset_budget_and_theme_bounds_tests.rs`

Pure-integer, zero-Bevy (default features `[]`), `#![forbid(unsafe_code)]`,
`wasm32`-clean guards reusing `commander_weather_and_escrow::MAX_BPS` and
`digest::fnv1a_64` (zero new local hash helpers).

## Tier Caps

| Tier | Max VRAM (MiB) | Max Entities | Max Props |
| --- | --- | --- | --- |
| `Mobile` | `512` | `256` | `64` |
| `WasmWeb` | `768` | `512` | `128` |
| `Desktop` | `4_096` | `4_096` | `512` |

## Kinetic Theme Palettes & Accessibility

- `KineticThemePaletteId`: `Persona5Crimson (1)`, `MetaphorFiligree (2)`,
  `ZzzStickerBurst (3)`; unknown raw codes fail closed.
- `apply_reduced_motion_pure`: zeroes `parallax_bps`, `shake_bps`,
  `flash_opacity_bps`, and `slash_wipe_duration_ms` whenever
  `reduced_motion == true`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`PRESET_BUDGET_THEME_KANI_HARNESS_COUNT == 2`):

1. `verify_vram_tier_clamping_and_monotonic_caps`
2. `verify_palette_id_and_reduced_motion_override`
