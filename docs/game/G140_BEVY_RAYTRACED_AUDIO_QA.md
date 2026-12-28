# `bevy-raytraced-audio` Room Solver and Attenuation QA

Integration QA summary for `crates/bevy-raytraced-audio/tests/g140_bevy_raytraced_audio_qa_tests.rs`.

## Verified Invariants

- **Room solver acoustics**: distinguishes open sky (`outdoor_factor ~ 1.0`), ground plane (`~ 0.5`), closed small stone room (`outdoor_factor < 1e-3`), and larger stone cathedral (higher volume and high-band RT60), and confirms carpet rooms decay faster at high frequencies than equal-sized stone rooms.
- **Attenuation, propagation delay, air absorption, and Doppler bounds**: checks `compute_distance_gain` is finite, bounded in `[0.0, 1.0]`, and non-increasing with distance; verifies linear `compute_propagation_delay_s` scaling at `SPEED_OF_SOUND_MPS` (`343 m/s`); checks monotonic `compute_air_absorption` decaying high frequencies faster than lows; and confirms finite `compute_doppler_ratio` directionality.
- **Spatial binaural room bounds and energy conservation**: verifies `validate_spatial_binaural_room_params` exact conservation (`reflected + absorbed + transmitted == incident`), `compute_clamped_itd_us_pure` clamping to `MAX_HEADPHONE_ITD_US`, and fail-closed `ItdOutOfBounds`, `IldOutOfBounds`, `BounceCapExceeded`, and `EnergyConservationViolated` errors.
