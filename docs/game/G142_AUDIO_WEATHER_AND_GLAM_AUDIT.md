# G142.14 Audit Report: Audio, Weather & Glam Serde-Wrapper Inventory

## Scope

- Crates inspected and tested:
  - `crates/bevy-raytraced-audio` (`tests/g142_raytraced_audio_qa.rs`)
  - `crates/bevy-weather-core` (`tests/g142_weather_wetness_thunder_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Audio & Weather Invariants

### `bevy-raytraced-audio`

- **Azimuth ITD & binaural energy bounds**: `compute_clamped_itd_us_pure` maps `0..=MAX_AZIMUTH_MDEG` cleanly onto `0..=MAX_HEADPHONE_ITD_US` and saturates at `u32::MAX`; `validate_spatial_binaural_room_params` rejects out-of-range ITD, ILD, bounce counts, and energy violations; `compute_acoustic_energy_split_pure` conserves `reflected + absorbed + transmitted == incident` even at `u64::MAX`.
- **Distance attenuation, delay & Doppler safety**: `compute_distance_gain` is monotone non-increasing across `0..=200 m`; `NaN`, infinite, and negative distances/velocities sanitize cleanly to finite non-negative gains/delays and finite positive Doppler ratios.
- **Room tracing determinism**: `AcousticRaytracer::trace_frame` produces identical multi-emitter results and `RoomAcoustics` across repeated calls with RT60 bounded inside `[MIN_RT60_S, MAX_RT60_S]`, and survives `NaN`/infinite listener and emitter poses with finite outputs.

### `bevy-weather-core`

- **Temperature-adjusted speed of sound & thunder delays**: `speed_of_sound_from_temp_c` is monotone across `MIN_TEMP_C..=MAX_TEMP_C` and clamped within `[300, 380]` m/s; `compute_thunder_delay_ms` fails closed on invalid speeds and distances above `MAX_THUNDER_DISTANCE_M` (`50_000 m`); `compute_thunder_delay_ms_clamped` handles `u64::MAX` distance and extreme `i32` temperatures without overflow or division by zero.
- **Wetness clamping & runoff conservation**: `conservative_runoff_bps` and `dry_step_monotone_bps` preserve exact mass conservation strictly inside `0..=MAX_WETNESS_BPS` (`10_000` bps) including `u32::MAX` inputs; `conservative_flux_transfer` sanitizes non-finite/negative float inputs to `0.0`.
- **Weather transitions & reduced-motion lightning**: `WeatherDirector::tick` stays finite and bounded across `NaN`/`INFINITY`/negative `dt`; `evaluate_flash_envelope` under `LightningMotionMode::ReducedMotion` honors both `REDUCED_MOTION_MAX_FLASH_LEVEL` and `REDUCED_MOTION_MAX_FLASH_DELTA`.

## G142.10 Glam Serde-Wrapper Inventory (Option A Approved)

`Cargo.toml` declares `glam = "0.33.12"` without `features = ["serde"]`. Only three unrelated crates enable `glam/serde` (`bevy-any-hair`, `bevy-gemcut-core`, `ef-spatial-audio-director`). Therefore, standalone builds of `ef-rig-anim` and `ef-render-pathtrace` cannot derive `Serialize`/`Deserialize` on raw `glam::Vec3` / `glam::Quat` without editing `Cargo.toml`.

All 4 `math_struct` entries in `crates/` are intentional lightweight wrappers:

1. `crates/ef-rig-anim/src/math.rs` -- `pub struct Vec3` (all arithmetic delegates to `glam::Vec3`; provides `serde`, `EPS_LEN_SQ = 1e-12` normalize guard, and custom inherent methods).
2. `crates/ef-rig-anim/src/math.rs` -- `pub struct Quat` (all arithmetic delegates to `glam::Quat`; provides `serde`, YXZ `from_euler_xyz`, and degeneracy fallback to `IDENTITY`).
3. `crates/ef-render-pathtrace/src/bvh.rs` -- `pub struct Vec3` (all arithmetic delegates to `glam::Vec3`; provides `serde`, `RAY_EPSILON = 1e-6` normalize guard, and custom inherent methods used across downstream render crates).
4. `crates/bevy-raytraced-audio/src/math.rs` -- `pub struct Vec3(pub [f32; 3])` (self-contained finite-guarded `[f32; 3]` tuple struct with zero `glam` dependency for clean-room upstreamability).

Recommendation: allowlist these 4 wrapper declarations in `formal/dry-ratchet.json` rather than renaming them behind cosmetic `pub type` aliases.

## Gaps Observed

- No blocking bugs were encountered during QA execution.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p bevy-raytraced-audio -p bevy-weather-core -- --check`
- `cargo clippy -j 2 --offline --locked -p bevy-raytraced-audio -p bevy-weather-core --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p bevy-raytraced-audio -p bevy-weather-core --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
