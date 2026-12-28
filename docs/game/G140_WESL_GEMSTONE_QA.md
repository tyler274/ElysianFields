# G140.46 GemCAD Photorealistic Faceting and Intaglio Optical QA

Integration QA suite in `crates/bevy-wesl-gemstone/tests/g140_wesl_gemstone_qa_tests.rs` verifying mineral optical presets, Cauchy dispersion, TIR critical angles, dielectric Fresnel bounds, pure-integer dispersion/bounce guards, intaglio parallax tracing, and WebGL2 LDR hue-preserving clamping (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Optical presets, dispersion, TIR, and Fresnel** (`optical_presets_dispersion_tir_and_fresnel_bounds_hold`): validates all 8 `GemstoneOpticalPreset`s for finite physical parameters, Cauchy dispersion monotonicity (`blue >= red`), TIR critical angles in `(0, pi/2)`, exact dielectric Fresnel in `[0, 1]`, Beer-Lambert transmittance in `[0, 1]`, and fire ordering (`Moissanite > Diamond > Quartz`).
2. **Pure-integer dispersion and bounce bounds** (`pure_integer_dispersion_and_bounce_bounds_fail_closed`): checks clamping/validation of milli-IOR, Abbe number, bounce caps, desktop/WebGL2 profile defaults, diamond dispersion spread bounds, and fail-closed rejection on out-of-range parameters.
3. **Intaglio parallax, spectral trace, and LDR clamp** (`intaglio_parallax_spectral_trace_and_ldr_clamp_stay_finite_and_bounded`): verifies permutation `intaglio_mode` mappings, finite tilt-responsive `trace_intaglio_parallax_uv`, finite non-negative radiance from `trace_spectral_gem_rgb` and `trace_spectral_intaglio_rgb`, and hue-preserving `clamp_ldr_hue_preserving` capped strictly at `<= 1.0`.
