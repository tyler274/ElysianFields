# G140 Bevy Binaural DSP Audit

## Scope

Audited all 7 source files under `crates/bevy-binaural-dsp/src/`:

- `lib.rs`, `delay.rs`, `biquad.rs`, `hrtf.rs`, `reverb.rs`, `processor.rs`, `hrtf_delay_and_gain_bounds.rs`
- Checked non-finite float propagation, invalid sample-rate guards, delay-buffer allocation caps, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani proof integrity.

## Findings and Fixes

1. **Invalid/non-finite `sample_rate_hz` and `freq_hz` guards** (`biquad.rs`):
   - `BiquadCoeffs::{low_pass, high_shelf, low_shelf, peaking}` now return `BiquadCoeffs::identity()` when `sample_rate_hz` is non-finite or non-positive.
   - `BiquadCoeffs::magnitude_at` now returns `0.0` on non-finite `freq_hz`, invalid `sample_rate_hz`, or non-finite magnitude ratio.
   - `TptOnePole::set_cutoff` previously allowed `f32::NAN.clamp(...)` to store `self.g = NaN`, permanently silencing the filter; it now guards `sample_rate_hz` and handles non-finite/infinite `tan()` output safely.
2. **Delay-line allocation overflow cap** (`delay.rs`):
   - Added `MAX_DELAY_SAMPLES` (`1 << 20`, 4 MiB per line) in `FractionalDelayLine::new` so extreme lengths cannot panic inside `next_power_of_two()`.
   - Wrapped the `d < 1.0` linear branch of `FractionalDelayLine::read_hermite` with `sanitize_sample`.
3. **Non-finite sample-rate and angle guards** (`hrtf.rs`, `reverb.rs`):
   - Sanitized `sample_rate_hz` in `HrtfProcessor::new` and `Fdn8Reverb::new` (falling back to `48_000.0` Hz on non-finite/non-positive values and clamping finite rates to `[MIN_SAMPLE_RATE_HZ, MAX_SAMPLE_RATE_HZ]`). Without this, `NaN` poisoned `delay_smooth_alpha` / `gain_smooth_alpha` / `wet_smooth_alpha` permanently.
   - Guarded `head_shadow_filter` (`lateral_amount`) and `pinna_notch_freq_hz` (`elevation_rad`) against `NaN` before clamping.
   - Guarded `max_extra` (in `HrtfProcessor::set_direction`) and `max_d` (in `Fdn8Reverb::update_params`) against inverted `clamp(min, max)` bounds.
4. **Defensive early-tap delay clamp** (`processor.rs`):
   - Guarded `max_delay_samples` in `EarlyTapProcessor::configure` against non-finite or negative values before clamping tap delays.
5. **Verified clean**:
   - `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe` in `src/`, and both zero-escape `#[cfg(kani)]` harnesses in `hrtf_delay_and_gain_bounds.rs` remain intact.

## Verification

Added `crates/bevy-binaural-dsp/tests/g140_bevy_binaural_dsp_audit_tests.rs` (4 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p bevy-binaural-dsp -- --check`
- `cargo clippy -j 2 -p bevy-binaural-dsp --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p bevy-binaural-dsp --lib --test g140_bevy_binaural_dsp_audit_tests --test g140_bevy_binaural_dsp_qa_tests --test hrtf_delay_and_gain_bounds_tests --test binaural_dsp_tests --test zero_alloc --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
