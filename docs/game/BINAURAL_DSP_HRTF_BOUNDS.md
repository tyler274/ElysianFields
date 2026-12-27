# Binaural DSP HRTF Delay and Gain Bounds

Pure-integer, zero-Bevy module in
`crates/bevy-binaural-dsp/src/hrtf_delay_and_gain_bounds.rs`.

## Guarantees

1. **ITD sample clamping (`max_itd_samples_pure`, `clamp_itd_samples_pure`)**:
   - Reuses `MIN_SAMPLE_RATE_HZ` (`8_000`) and `MAX_SAMPLE_RATE_HZ` (`192_000`).
   - Clamps spherical head radius to `40..=150 mm` and bounds interaural time
     delay strictly within `[-max_itd, +max_itd]` using `u128` Woodworth math.
2. **Acoustic thunder propagation delay (`acoustic_thunder_delay_ms_pure`)**:
   - Overflow-safe `floor(distance_m * 1_000 / 343)` ms (`343 m -> 1_000 ms`).
3. **ILD stereo gain clamping & peak-linked limiter (`mix_limit_pair_q15_pure`)**:
   - Clamps left/right gains to `0..=10_000` bps and limits both Q15 channels
     proportionally inside `[-eff_ceil, +eff_ceil]` (`0..=32_767`).
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_itd_clamp_and_thunder_delay_monotonic`
   - `prove_ild_gain_clamp_and_mix_limiter_bounded`
