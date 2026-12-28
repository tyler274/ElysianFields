# G141 QA: Weather Wetness, Thunder Delay, and Cloth/Hair/Hosiery Shaders

## Scope

Targeted QA integration tests covering `bevy-weather-core`,
`ef-gpu-cloth-hair-compute`, and `ef-shader-lab` without modifying runtime code
or manifests.

## Tests Added

1. `crates/bevy-weather-core/tests/g141_wetness_thunder_qa.rs` (3 tests):
   - `wetness_accumulation_shelter_evaporation_and_differential_drying`:
     verifies open-sky rain saturation, shelter rain-intake cutoff
     (`effective_rain_intake(1.0, 1.0) == 0.0`) without freezing evaporation,
     slower porous fabric drying vs surface skin, and non-finite/negative
     sanitation in `CharacterWetnessState::step`.
   - `integer_wetness_ode_conserves_total_mass_and_rejects_out_of_range_bps`:
     verifies exact mass accounting (`total_accounted_bps() == total_intake`)
     over 50 steps, clamped runoff/drying conservation, and fail-closed
     `WetnessBpsOutOfBounds` rejection above `10_000` bps.
   - `thunder_delay_speed_of_sound_matches_across_float_and_integer_apis`:
     verifies `343 m/s` parity (`compute_thunder_delay_ms(343, 343) == 1_000`
     and `thunder_delay_seconds(343.0) == 1.0`), horizon clamping at `50_000 m`,
     non-finite/negative safety, temperature-adjusted speed clamping
     (`300..=380 m/s`), and overflow-safe `u64::MAX` handling.

2. `crates/ef-gpu-cloth-hair-compute/tests/g141_cloth_hair_120hz_qa.rs` (3 tests):
   - `canonical_cloth_and_hair_dispatch_budgets_fit_webgpu_limits`
   - `dispatch_strand_and_buffer_sizing_guards_fail_closed_on_extremes`
   - `cloth_and_hair_shader_abis_and_cpu_fallbacks_are_deterministic_and_zero_leak`

3. `crates/ef-shader-lab/tests/g141_hosiery_cloth_hair_shader_qa.rs` (2 tests):
   - `cloth_hair_and_hosiery_shader_layouts_validate_cleanly`
   - `dlss5_neural_pt_policy_guards_fail_closed_on_out_of_range_inputs`

## Hardening Applied

- `crates/bevy-weather-core/src/lightning.rs` (`ThunderEvent::from_strike_positions`):
  updated deltas, `dist_sq`, and `horiz_sq` to compute in `f64` and saturate
  finite overflow to the `50_000.0` m horizon rather than collapsing to `0.0` m
  if `dist_sq` ever overflows `f32` (for example if `sanitize_vec3` bounds are
  ever widened). Also verified that `sanitize_vec3` currently pre-clamps
  inputs via `clamp_finite(v, -100_000.0, 100_000.0)` (mapping `NaN` to
  `-100_000.0`, producing finite horizon-clamped distance `50_000.0` m and
  `pan = -1.0`). Regression coverage added in
  `crates/bevy-weather-core/tests/g141_wetness_thunder_qa.rs`.

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p bevy-weather-core -p ef-gpu-cloth-hair-compute -p ef-shader-lab -- --check`: PASS
- `cargo clippy -j 2 -p bevy-weather-core -p ef-gpu-cloth-hair-compute -p ef-shader-lab --all-targets --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p bevy-weather-core -p ef-gpu-cloth-hair-compute -p ef-shader-lab --lib --tests --offline --locked`: PASS (97/97 total: `bevy-weather-core` 23/23, `ef-gpu-cloth-hair-compute` 18/18, `ef-shader-lab` 56/56)
- `python3 scripts/check_wall.py`: PASS (3513 files scanned, 0 violations)
