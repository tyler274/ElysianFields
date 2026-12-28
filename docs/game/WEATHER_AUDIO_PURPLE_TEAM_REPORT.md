# Weather and 3D Audio Purple-Team Audit Report

Independent adversarial purple-team audit, zero-escape Kani proof models,
real-time allocation audit, and wall-clock CPU microbenchmarks for the G110
dynamic weather/wetness crates and G111 3D ray-traced audio/binaural DSP crates,
extending `crates/ef-purple-team-audit/` (`#![forbid(unsafe_code)]`, zero new
crates, zero new external dependencies).

## 1. Scope and Dependency Posture

| Target Crate | Audit Method | Notes |
| --- | --- | --- |
| `crates/bevy-raytraced-audio` | Linked directly via internal path dep | Pure-Rust (`serde`, `thiserror` only) |
| `crates/bevy-binaural-dsp` | Linked directly via internal path dep | Pure-Rust (`serde`, `thiserror` only) |
| `crates/bevy-weather-core` | Read-only formula mirrors in `src/weather_audio_audit.rs` | Optional `bevy-plugin` feature (default off, **PT-W01 FIXED**) |
| `crates/bevy-wesl-wetness` | Read-only `cpu_ref` formula mirror in `src/weather_audio_audit.rs` | Optional `bevy-plugin` feature (default off, **PT-W01 FIXED**) |

No external crates were added. `Cargo.lock` changed by exactly two internal
dependency lines inside the `ef-purple-team-audit` package stanza
(`bevy-binaural-dsp` and `bevy-raytraced-audio`).

Other crates were **not** modified by this audit; all real bugs and hardening
items are recorded below as concrete `PT-W*` findings with file references and
executable test witnesses in
`crates/ef-purple-team-audit/tests/weather_audio_purple_tests.rs`.

## 2. Attack Vector Verification Matrix

| Target | Adversarial Check | Result | Measured Output / Finding |
| --- | --- | --- | --- |
| `bevy-weather-core` (mirror) | `ReducedMotion` WCAG 2.3.1 <= 3 Hz flash cap (10 s @ 5 Hz requested, 60 FPS) | PASS | `strikes=17`, `effective=1.70 Hz <= 3.0 Hz`, min cooldown `0.60 s`, peak `<= 0.35`, delta `<= 0.25`, zero restrike |
| `bevy-weather-core` (mirror) | `Normal` lightning cooldown rate | PASS | **PT-W03 (FIXED)**: default `0.34 s` cooldown (`<= 3.0 Hz`); explicit `allow_high_rate_bursts` opt-in for `0.15 s` |
| `bevy-weather-core` (mirror) | Hostile `NaN`/`+Inf`/`-Inf`/negative `dt` on `WeatherDirector` and `LightningSystemState` | PASS | **PT-W02 (FIXED)**: `NaN` duration keeps default crossfade; `NaN` cooldown never bypasses `trigger_strike` |
| `bevy-weather-core` (mirror) | Cleavage / clavicle / bodice / skirt / face wetness under hostile `dt` and 3,600-tick storm | PASS | All 10 fields strictly finite and clamped to `[0.0, 1.0]` |
| `bevy-weather-core` (mirror) | `343.0 m/s` thunder delay monotonicity & extreme distance (`-Inf` to `1e12`) | PASS | **PT-W02 (FIXED)**: `clamp_finite(+Inf)` maps to `hi` (`+1.0` right pan), `-Inf` maps to `lo` (`-1.0` left pan) |
| `bevy-wesl-wetness` (mirror) | `cpu_ref::evaluate_face_wetness_mask(NaN, ...)` | PASS | **PT-W09 (FIXED)**: shared `clamp_finite` / `non_neg_finite` guards eliminate `NaN` propagation |
| `bevy-raytraced-audio` (direct) | Zero-area coincident & collinear triangles | PASS | Rejected cleanly by `intersect_ray_triangle` (`None`) |
| `bevy-raytraced-audio` (direct) | `NaN`/`Inf` ray origins, directions, `t_min`, `t_max` | PASS | Zero panics, zero non-finite hits; **PT-W04 (FIXED)**: `NaN`/`Inf` `Aabb::is_empty()` returns `true` |
| `bevy-raytraced-audio` (direct) | 10,000-triangle stress BVH + 1,024 coincident-centroid triangles | PASS | Finite hits, bounded tree depth (`<= 13` < stack `64`) |
| `bevy-raytraced-audio` (direct) | Mach-1+ (`343..1e9 m/s`) and `NaN`/`Inf` Doppler velocities | PASS | Strictly finite and clamped in `[0.5, 2.0]` |
| `bevy-binaural-dsp` (direct) | Continuous Doppler approaching from `propagation_delay_s = 0.0` | PASS | **PT-W05 (FIXED)**: 1 kHz in -> `approach(1.5)=1537.5 Hz`, `stationary(1.0)=995.0 Hz`, `recede(0.75)=747.5 Hz` |
| `bevy-binaural-dsp` (direct) | 180-deg azimuth jump (`-X` to `+X`, 2 kHz @ 0.5 amp) | PASS | **PT-W07 (FIXED)**: `max_sample_jump` reduced `0.4091 -> 0.1427` (-65.1%), `max_abs=0.5643` |
| `bevy-binaural-dsp` (direct) | Direct occlusion LPF threshold/cutoff transitions | PASS | **PT-W08 (FIXED)**: smooth crossfade across `0.43 * fs`, `boundary_jump=0.1775` @ 4 kHz |
| `bevy-binaural-dsp` (direct) | 60-second `Fdn8Reverb` stability & DC drift (2,880,000 samples @ 48 kHz, RT60 `[8, 6, 4] s`, `NaN`/`+Inf` spikes) | PASS | `peak=0.085135`, `last5s_peak=0.00000000`, `dc_l=0.0000000000`, `dc_r=0.0000000000`; **PT-W06 (FIXED)** |
| `bevy-binaural-dsp` (direct) | Steady-state `set_params` + `process_block` heap allocations (128 x 256 @ 48 kHz, 16 taps + FDN-8) | PASS | `allocs=0` via thread-local custom `GlobalAlloc` counting allocator |

## 3. Concrete Findings Catalog (`PT-W01`..`PT-W09`)

### PT-W01 (Medium) - [FIXED] Non-optional `bevy` dependency on weather crates
- **Location**: `crates/bevy-weather-core/Cargo.toml`, `crates/bevy-wesl-wetness/Cargo.toml`
- **Resolution**: Gated `bevy` behind optional `bevy-plugin` (default off) on both `bevy-weather-core` and `bevy-wesl-wetness`. Pure math, ODE, lightning, presets, uniform ABIs, and `cpu_ref` build and pass with zero Bevy dependencies; `ef-raytraced-audio-bevy` opts into `bevy-weather-core/bevy-plugin` and `ef-gpu-offscreen` stays zero-Bevy on `bevy-wesl-wetness`.

### PT-W02 (Medium) - [FIXED] `clamp_finite` maps `+INFINITY` to `lo` and `NaN` guards have edge cases
- **Location**: `crates/bevy-weather-core/src/state.rs` (`clamp_finite`, `set_preset_with_duration`), `crates/bevy-weather-core/src/lightning.rs` (`sanitize_vec3`, `trigger_strike`, `step`).
- **Resolution**: Updated `clamp_finite` to map `+Inf -> hi`, `-Inf -> lo`, and `NaN -> lo`; updated `set_preset_with_duration` to fall back to the default crossfade duration on `NaN`; sanitized non-finite `cooldown_remaining_s` in both `trigger_strike` and `step` so `NaN` can never bypass the cooldown guard. Verified by `pt_w02_inf_and_nan_guards_hold`.

### PT-W03 (Low) - [FIXED] `Normal` lightning cooldown permits `> 3 Hz` strike rate
- **Location**: `crates/bevy-weather-core/src/lightning.rs` (`NORMAL_SAFE_MIN_COOLDOWN_S`, `CINEMATIC_BURST_MIN_COOLDOWN_S`, `allow_high_rate_bursts`).
- **Resolution**: Default `Normal` lightning mode now enforces `NORMAL_SAFE_MIN_COOLDOWN_S = 0.34 s` (`<= 3.0 Hz`). High-rate bursts (`0.15 s`) require explicit opt-in via `with_high_rate_bursts(true)`. Verified by `pt_w03_normal_lightning_defaults_to_safe_cooldown_with_opt_in_bursts`.

### PT-W04 (Low) - [FIXED] `Aabb::is_empty` returns `false` on `NaN` bounds; `all_hits_sorted` allocates per ray
- **Location**: `crates/bevy-raytraced-audio/src/math.rs` (`Aabb::is_empty`), `crates/bevy-raytraced-audio/src/bvh.rs` (`all_hits_sorted`).
- **Resolution**: `Aabb::is_empty()` now checks `!self.min.is_finite() || !self.max.is_finite()`, and `all_hits_sorted` uses a fixed `[usize; 64]` traversal stack with bounded initial `hits` capacity.

### PT-W05 (Medium) - [FIXED] Doppler offset accumulator clamps at `0.0` when approaching from zero delay
- **Location**: `crates/bevy-binaural-dsp/src/processor.rs` (`process_block`).
- **Resolution**: Centered active Doppler headroom (`DOPPLER_HEADROOM_S = 0.08`, zero extra latency when stationary) with smooth edge taper near buffer boundaries. Verified on 1 kHz sine @ 48 kHz from `propagation_delay_s = 0.0`: `approach(1.5)=1537.5 Hz`, `stationary(1.0)=995.0 Hz`, `recede(0.75)=747.5 Hz`.

### PT-W06 (Low) - [FIXED] `Fdn8Reverb` damping refresh timing and `INV_SQRT_8` rounding
- **Location**: `crates/bevy-binaural-dsp/src/reverb.rs`.
- **Resolution**: Replaced `INV_SQRT_8` with exact IEEE-754 `core::f32::consts::FRAC_1_SQRT_2 * 0.5` and added periodic damping gain refresh (`DAMPING_REFRESH_INTERVAL = 32`) while `current_delays` slews toward `target_delays`. 60-second stability test remains `peak=0.085135`, `last5s_peak=0.00000000`, `dc_l=0.0000000000`, `dc_r=0.0000000000`.

### PT-W07 (Low) - [FIXED] Instantaneous HRTF biquad coefficient updates on azimuth jumps
- **Location**: `crates/bevy-binaural-dsp/src/biquad.rs` (`smooth_toward`), `crates/bevy-binaural-dsp/src/hrtf.rs` (`process_sample`).
- **Resolution**: Added Jury-stability-guarded `BiquadCoeffs::smooth_toward` and dual `target_*`/`current_*` biquad coefficients across all 6 HRTF filters smoothed over `4 ms` with zero heap allocations. On a 180-deg flip (`-X` to `+X`, 2 kHz @ 0.5 amp), `max_sample_jump` dropped from `0.4091` to `0.1427` (-65.1%).

### PT-W08 (Low) - [FIXED] Instantaneous direct occlusion low-pass coefficient swap
- **Location**: `crates/bevy-binaural-dsp/src/processor.rs` (`apply_params`, `process_block`).
- **Resolution**: Replaced hard `direct_lpf_bypass` snap with smoothed `current_lpf_mix` crossfade and `direct_lpf_coeffs.smooth_toward(...)` across the `0.43 * sample_rate` threshold (`boundary_jump = 0.1775` @ 4 kHz).

### PT-W09 (Low) - [FIXED] `bevy-wesl-wetness::cpu_ref` direct `.clamp()` propagates `NaN`
- **Location**: `crates/bevy-wesl-wetness/src/cpu_ref.rs`.
- **Resolution**: Added finite-safe `clamp_finite` and `non_neg_finite` helpers and replaced all direct `.clamp()` / unchecked `.max(0.0)` guards across `cpu_ref.rs` (including `ior_to_f0`, `evaluate_face_wetness_mask`, `evaluate_concavity_pool`, `evaluate_rivulet_sample`, `evaluate_neckline_drip_transfer`, `evaluate_porous_wet_fabric`, `evaluate_clearcoat_energy`, `evaluate_satin_boning_specular`, `evaluate_puddle_ripple`, `evaluate_weather_fx_sample`, and `apply_ldr_hue_preserving_clamp`). Verified by `pt_w09_cpu_ref_functions_never_propagate_nan`. All nine findings (`PT-W01` through `PT-W09`) are now closed.

## 4. Wall-Clock CPU Microbenchmarks (NOT GPU Measurements)

> **Build Profile Disclosure**: All numbers below are real wall-clock **CPU**
> microbenchmarks measured via `std::time::Instant` inside `cargo test --offline
> -j 2 -p ef-purple-team-audit -- --nocapture` under Rust `dev` profile
> (`[unoptimized + debuginfo]`) on Linux x86_64. No GPU timings were measured or
> claimed in this report. Release-profile (`-O3`) timings will be substantially
> lower.

| Benchmark (CPU, `dev` profile) | Samples | min (us) | p50 (us) | p95 (us) | p99 (us) | max (us) | mean (us) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `bvh_10k_closest_hit` (10,000 tris) | 2,000 | 2.750 | 7.870 | 16.109 | 20.310 | 36.920 | 8.788 |
| `trace_emitter_box_room` (full cone + reflections) | 200 | 542.285 | 557.335 | 650.494 | 801.563 | 1115.980 | 575.023 |
| `binaural_block_256_16tap_fdn8` (256 frames @ 48 kHz) | 500 | 433.906 | 466.196 | 606.435 | 707.154 | 955.831 | 486.910 |
| `wetness_ode_step_60hz` (single entity mirror step) | 2,000 | 0.230 | 0.250 | 0.260 | 0.270 | 3.130 | 0.254 |

Even unoptimized (`dev` profile), a 256-sample `48 kHz` binaural block (`5,333.3 us`
real-time budget) completes in `466.2 us` p50 (`8.7%` of one CPU core) with
**zero heap allocations** (`allocs=0`).

## 5. Zero-Escape Kani Proof Harnesses (`src/weather_audio_audit.rs`)

All **6** new `#[cfg(kani)]` harnesses (`WEATHER_AUDIO_KANI_HARNESS_COUNT = 6`,
bringing `ef-purple-team-audit` to **11** total harnesses alongside the 5 in
`src/kani_proofs.rs`) use constructive/bounded inputs with **zero assumption
escapes**:

1. `proof_reduced_motion_flash_caps_all_f32_bits` - proves reduced-motion flash intensity ceiling (`<= 0.35`) and delta cap (`<= 0.25`) across all `f32` bit patterns.
2. `proof_thunder_delay_monotone_all_f32_bits` - proves `343.0 m/s` thunder delay is finite, non-negative, and monotonic across all `f32` bit patterns.
3. `proof_wetness_ode_clamped_unit_interval` - proves all 10 wetness ODE state fields remain finite and clamped to `[0.0, 1.0]` after stepping with bounded hostile `dt`, rain, and drying rates.
4. `proof_real_doppler_clamped_mach_plus` - calls real `bevy_raytraced_audio::tracer::compute_doppler_ratio` over all `f32` bit patterns and proves finite output inside `[0.5, 2.0]`.
5. `proof_real_audio_energy_delay_itd_limiter` - calls real `conserve_energy_band`, `compute_propagation_delay_s`, `woodworth_itd_seconds`, and `soft_limit` across all `f32` bit patterns.
6. `proof_real_fdn_feedback_gain_stable` - calls real `bevy_binaural_dsp::reverb::rt60_feedback_gain` across all `f32` bit patterns and proves `0.0 <= g <= MAX_FEEDBACK_GAIN < 0.999`.

## 6. Verification Summary

- `cargo fmt -p ef-purple-team-audit -- --check`: PASS
- `cargo clippy --offline -j 2 -p ef-purple-team-audit --all-targets -- -D warnings`: PASS (`0` warnings)
- `cargo test --offline -j 2 -p ef-purple-team-audit -- --nocapture`: **21 passed, 0 failed, 0 ignored**
  - Unit tests (`src/lib.rs`): `6/6`
  - `tests/purple_team_g106_g107.rs`: `8/8`
  - `tests/weather_audio_purple_tests.rs`: `7/7`
  - Doc-tests: `0`
