# G143 Weather, GemCAD, and Gemstone Optics QA

## Scope
Audited and added targeted regression QA across:
- `crates/bevy-weather-core`
- `crates/bevy-gemcut-core`
- `crates/bevy-wesl-gemstone`

Zero `Cargo.toml` or `Cargo.lock` edits.

## Bugs Found and Fixed
1. `crates/bevy-weather-core/src/lightning.rs` (`LightningSystemState::step`):
   Changed `self.cooldown_remaining_s.is_nan()` to `!self.cooldown_remaining_s.is_finite()`
   so `f32::NEG_INFINITY` and `f32::INFINITY` reset to `effective_min_cooldown_s()`,
   matching `trigger_strike` instead of clamping `NEG_INFINITY` to `0.0` (which bypassed
   the cooldown safety guard) or clamping `INFINITY` to `60.0`.
2. `crates/bevy-gemcut-core/src/optics.rs` (`MineralProfile::ri_at_wavelength`):
   Sanitized non-finite `lambda_um` to `FRAUNHOFER_D_UM` and non-finite
   `cauchy_b0`/`cauchy_b1` before computing Cauchy dispersion, because
   `f64::NAN.clamp(0.35, 1.0)` returns `NaN` in Rust.
3. `crates/bevy-wesl-gemstone/src/cpu_ref.rs` (`effective_absorption_rgb`):
   Sanitized `ordinary_rgb` and `pleochroic_rgb` channels via `finite_nonneg` so
   non-finite absorption inputs cannot leak `NaN`/`Inf` even when `strength == 0.0`.

## Regression Suites Added
- `crates/bevy-weather-core/tests/g143_weather_wetness_qa.rs` (3 tests):
  thunder delay / speed-of-sound / extreme coordinate bounds, non-finite lightning
  cooldown reset in both `trigger_strike` and `step`, and wetness ODE accumulation,
  shelter masking, non-finite step sanitization, and integer runoff conservation.
- `crates/bevy-gemcut-core/tests/g143_gemcut_optics_qa.rs` (3 tests):
  GemCAD `.asc` error rejections and preset round-trip meshing, Cauchy dispersion
  ordering with Fresnel/TIR and `NaN`/`Inf` sanitization, and front/reverse/Essex
  intaglio depth and parallax invariants.
- `crates/bevy-wesl-gemstone/tests/g143_wesl_gemstone_optics_qa.rs` (3 tests):
  milli-IOR/Abbe/bounce bounds and ABI size check, `effective_absorption_rgb`
  non-finite sanitization with Cauchy/TIR/LDR hue-preserving clamp checks, and
  `IntaglioShaderMode` flag tuples / uniform plane-cap rejection.
