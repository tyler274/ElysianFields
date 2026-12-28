# G140 Weather Core QA

Integration test suite in
`crates/bevy-weather-core/tests/g140_bevy_weather_core_qa_tests.rs` verifying
weather preset clamping, volumetric atmosphere helpers, deterministic lightning
geometry, reduced-motion flash safety, integer acoustic thunder delay, and
mass-conserving wetness ODE invariants.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `weather_presets_rain_fog_clamping_and_transition_determinism` | `WeatherPreset`, `WeatherParameters`, `WeatherDirector`, `AtmosphereSnapshot` | All 8 presets valid and ASCII-safe; `NaN`/`Inf`/out-of-range sanitization; identical director state across runs; finite fog/sun helpers |
| `lightning_distance_bounds_and_integer_thunder_delay_matrix` | `compute_thunder_delay_ms`, `compute_thunder_delay_ms_clamped`, `speed_of_sound_from_temp_c` | Exact `d * 1000 / 343` ms checkpoints up to `50_000 m`, strict monotonicity, fail-closed speed/distance errors, `<= 1 ms` float parity |
| `lightning_reduced_motion_safety_and_deterministic_bolt_geometry` | `LightningBoltGeometry`, `evaluate_flash_envelope` | Seeded determinism, bounded `MAX_BOLT_SEGMENTS`, reduced-motion flash cap `<= REDUCED_MOTION_MAX_FLASH_LEVEL` |
| `wetness_ode_mass_conservation_and_dry_monotonicity` | `step_wetness_ode_bounded`, `conservative_runoff_bps`, `dry_step_monotone_bps` | Exact mass conservation across rain and dry cycles, zone cap `<= 10_000` bps, monotonic drying, fail-closed config validation |
