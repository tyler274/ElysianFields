# G141.24 Raytraced & Spatial Audio QA Report

Ticket: `DAB-2922` (`[G141.24]`)
Branch: `feat/g141-raytraced-spatial-audio-qa` (off `b6a5ec5a`)

## Scope

Inspected and added integration QA suites for:

- `crates/bevy-raytraced-audio` (`bvh.rs`, `material.rs`, `math.rs`, `scene.rs`, `spatial_binaural_room_bounds.rs`, `tracer.rs`)
- `crates/ef-spatial-audio-director` (`emitter_and_thunder_delay_bounds.rs`, `error.rs`, `mixer.rs`, `pan.rs`, `report.rs`)

Zero edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, `crates/ef-tabletop-audio-haptics`, or runtime source files.

## QA Suites Added

1. `crates/bevy-raytraced-audio/tests/g141_raytraced_spatial_audio_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `portal_occlusion_muffle_cutoff_and_dynamic_door_toggle`: portal doorway wall (`build_wall_with_portal`), closed-door occlusion and low-pass muffling cutoff, dynamic `set_group_enabled(door_group, false)` and `translate_group` refit restoring LOS, and monotone `compute_muffle_cutoff_from_loss`.
   - `early_reflections_energy_conservation_and_rt60_bounds`: all 9 `MaterialPreset` materials conserve per-band energy (`a + r + t <= 1.0`), `conserve_energy_band` and `AcousticMaterial::new` sanitize `NaN`/`+/-Inf`/over-unit values, closed stone room emits bounded chronologically sorted early reflections (`1..=MAX_REFLECTION_BOUNCES`, `<= MAX_EARLY_REFLECTION_TAPS`), `surface_hits` capped at `max_surface_hits`, and `compute_eyring_rt60_band` clamped within `[MIN_RT60_S, MAX_RT60_S]`.
   - `non_finite_and_huge_inputs_stay_finite_across_raytracer_physics`: `NaN`, `+/-Inf`, `-50.0`, `0.0`, and `1.0e20` across propagation delay, distance gain, air absorption, muffle cutoff, supersonic Doppler shift clamping (`[0.5, 2.0]`), and `trace_frame` with non-finite listener/emitter poses/velocities/source gain.
   - `trace_frame_is_bit_deterministic_and_binaural_bounds_hold`: bit-exact `trace_frame` equality across runs on a multi-emitter portal room scene, monotone `compute_clamped_itd_us_pure` bounded by `MAX_HEADPHONE_ITD_US` (`700` us), and exact `u64::MAX` conservation in `compute_acoustic_energy_split_pure`.
2. `crates/ef-spatial-audio-director/tests/g141_spatial_audio_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `stereo_vbap51_and_woodworth_itd_symmetry_energy_and_bounds`: 361-angle sweep across `[-PI, PI]` checking equal-power stereo (`L^2 + R^2 ~ 1.0`), VBAP 5.1 energy normalization (`sum(g^2) ~ 1.0`, `LFE == 0.0`), L/R mirror symmetry, Woodworth ITD odd symmetry bounded by `MAX_ITD_SECONDS` (`720` us) and `<= 700` us at `+/-90 deg`, and `NaN`/`+/-Inf` angle sanitization.
   - `listener_orientation_vertical_zenith_and_non_finite_huge_coords`: fail-closed rejection of `NaN`/`Inf`/zero/collinear `ListenerPose`, `sample_rate_hz == 0`, and invalid `AttenuationModel`; coincident source zeroing; zenith (`+Y`) source stability (`az == 0`, `el ~ +PI/2`); behind-listener flag; `1.0e18` finite clamp to `min_gain`; `1.0e20` fail-closed `InvalidSourcePosition` (Euclidean length overflow); and `doppler_shift_ratio == 1.0`.
   - `non_diegetic_narrator_peak_limiter_and_attenuation_monotonicity`: offstage narrator anchoring (`distance_m == 0`, `attenuation_gain == 1.0`, `itd_seconds == 0.0`, `doppler_shift_ratio == 1.0`), `peak_limit` finite clamping and engagement on overdrive/`NaN`/`+/-Inf`, fail-closed negative/`NaN`/`+Inf` attenuation returning `min_gain`, and monotone non-increasing distance/air-absorption attenuation across `[0.0, 1.0e20]`.
   - `spatial_mix_and_report_are_deterministic_and_pass_all_invariants`: speaker layout channel counts/labels, deterministic `build_spatial_audio_report` checksums (`stereo_wav_fnv1a_checksum`, `surround_fnv1a_checksum`, `spatial_digest`), `all_invariants_passed`, zero clipping/NaN/Doppler drift, and `CANONICAL_NARRATOR_FALLBACK_ID` enforcement under `DistributionProfile::Commercial`.

## Observed Gaps & Cross-Crate Constants (Non-Blocking)

- Resolved (`G141.29` / `DAB-2927`): `ef_spatial_audio_director::pan::compute_stereo_gains` previously evaluated `angle.cos()` at `angle == f32::consts::FRAC_PI_2` for `+90 deg`, yielding a tiny negative `f32` overshoot (within `[-1.0e-6, 0.0)`). Both L/R gains are now clamped to `[0.0, 1.0]` and verified across all 361 angles (`-180..=+180 deg`) plus exact `0.0` at `+/-90 deg`.
- `ef_spatial_audio_director::pan::AttenuationModel::gain_for_distance` intentionally maps negative distances (`< 0.0`) to `safe_max` (`min_gain`) rather than `0.0` (`max_gain`), matching its fail-closed handling for `NaN`/`+Inf`.
- ITD ceiling constants differ across crates: `bevy_raytraced_audio::spatial_binaural_room_bounds::MAX_HEADPHONE_ITD_US` is `700` us, whereas `ef_spatial_audio_director::pan::MAX_ITD_SECONDS` is `0.000_72` s (`720` us); Woodworth with `DEFAULT_HEAD_RADIUS_M = 0.0875` stays below `700` us.
- Reflection bounce caps differ within `bevy-raytraced-audio`: `tracer::MAX_REFLECTION_BOUNCES` is `4`, whereas `spatial_binaural_room_bounds::MAX_ROOM_REFLECTION_BOUNCES` is `16`.
- Doppler policy differs by design: `bevy-raytraced-audio` models radial Doppler shift clamped to `[0.5, 2.0]`, whereas `ef-spatial-audio-director` is strictly Doppler-free (`doppler_shift_ratio == 1.0`) for Stage3D stability.
- Max distance ceilings differ across crates: `bevy_raytraced_audio::tracer::MAX_TRACE_DISTANCE_M` (`100_000.0` m), `ef_spatial_audio_director::emitter_and_thunder_delay_bounds::MAX_LIGHTNING_DISTANCE_M` (`50_000` m), and `ef_spatial_audio_director::pan::MAX_DEFAULT_DISTANCE_M` (`40.0` m).

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p bevy-raytraced-audio -p ef-spatial-audio-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p bevy-raytraced-audio -p ef-spatial-audio-director --all-targets -- -D warnings`: PASS (0 warnings, 0.51s)
- `cargo test -j 2 --offline --locked -p bevy-raytraced-audio -p ef-spatial-audio-director --lib --tests`: PASS (`54/54`: `bevy-raytraced-audio` `23/23` [0, 6, 3, 4, 8, 2]; `ef-spatial-audio-director` `31/31` [0, 0, 2, 3, 2, 4, 20])
- `python3 scripts/check_wall.py`: PASS (`3523 file(s) scanned, 0 violations`)
