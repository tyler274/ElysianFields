# G140 Binaural HRTF DSP ITD, ILD, and PCM Bounds QA

Integration QA suite added at
`crates/bevy-binaural-dsp/tests/g140_bevy_binaural_dsp_qa_tests.rs` exercising
`bevy-binaural-dsp` public APIs under default features and `wasm32`.

## Verified Invariants

1. **ITD/ILD Delay & Limiter Bounds**:
   - Validates `max_itd_samples_pure`, `clamp_itd_samples_pure`,
     `acoustic_thunder_delay_ms_pure` (`343 m/s`), `clamp_stereo_gains_bps_pure`
     (`0..=10_000` bps), `clamp_ceiling_q15_pure`, and peak-linked
     `mix_limit_pair_q15_pure` bounding.
   - Verifies left/right symmetry and straight-ahead zero delay for
     `woodworth_itd_pair`.
2. **Azimuth/Elevation Pan Continuity & Input Sanitization**:
   - Confirms `normalize_direction` safely recovers from zero and non-finite
     vectors, `constant_power_gains` preserves unit energy smoothly across
     `[-1, 1]`, `pinna_notch_freq_hz` sweeps monotonically (`~5.0..10.5 kHz`),
     and `sanitize_sample` / `soft_limit` scrub `NaN`, `Inf`, and subnormals
     while bounding output strictly inside `(-1.0, 1.0)`.
3. **Bounded Stereo PCM Output**:
   - Checks sample-rate rejection outside `[8_000, 192_000]` Hz and verifies
     `BinauralSpatialProcessor::process_block` produces strictly finite stereo
     frames inside `(-1.0, 1.0)` under mixed `NaN`, `Inf`, and hot impulse input.
