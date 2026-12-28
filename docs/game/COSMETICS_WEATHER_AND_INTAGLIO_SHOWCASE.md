# Weather-Reactive Playmats, Intaglio Sleeves, and Commercial License Gate

This document specifies the pure-integer, `wasm32`-clean showcase layer added
in `crates/ef-cosmetics-playmats/src/weather_and_intaglio_showcase.rs` (default
features only, zero Bevy dependency).

## 1. Weather-Reactive Playmat Presets

`compute_weather_playmat_spec` maps `PlaymatWeatherInput` across five weather
archetypes (`ClearDay`, `MistyRain`, `DownpourStorm`, `ThunderstormPeak`,
`SnowWhiteout`) to clamped basis-point parameters (`0..=10_000`):

- `rain_ripple_bps`
- `fog_veil_density_bps`
- `lightning_flash_tint_bps` (capped at `REDUCED_MOTION_FLASH_CAP_BPS = 3_500`
  when `reduced_motion == true`, with calm hex tint `#D8E2F0FF`)
- `wet_gloss_bps` (`0` when dry)

## 2. Reverse-Intaglio & Essex Crystal Card Sleeves

`default_intaglio_sleeve_presets` defines four optical tiers:

- `StandardMatte` (IOR `1.490`, commercial-safe fallback)
- `FrontTableIntaglio` (IOR `1.520`, parallax `320 um`, commercial-safe)
- `ReversePavilionIntaglio` (IOR `1.770`, parallax `840 um`, commercial-safe)
- `EssexCrystalMasterwork` community preview (IOR `2.417`, parallax `1450 um`,
  `non_commercial_only: true`)

## 3. Commercial vs. NonCommercial License Gate

`is_asset_permitted` and `evaluate_sleeve_license_gate` fail closed under
`DistributionProfile::Commercial` whenever `non_commercial_only == true`,
substituting `sleeve.standard_matte` and carrying the safe fallback narrator
UUID `00613a3b-6460-4b4c-81df-13b06418310e`.

`build_weather_intaglio_showcase` produces a deterministic report sealed with
a 16-hex-char FNV-1a 64-bit digest via `ef_core::digest::fnv1a_64`.

## 4. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-cosmetics-playmats/src/weather_and_intaglio_showcase.rs`:

1. `prove_commercial_gate_rejects_non_commercial_cosmetics`: proves
   `DistributionProfile::Commercial` always rejects `non_commercial_only`
   assets.
2. `prove_weather_parameters_always_clamped_in_bounds`: proves all weather
   basis-point fields stay in `0..=10_000` and `reduced_motion` caps flash
   intensity at `3_500`.
