# G140.32 Ray-Traced Audio Bevy ECS Acoustics and Attenuation QA

Integration QA suite in `crates/ef-raytraced-audio-bevy/tests/g140_raytraced_audio_bevy_qa_tests.rs` exercising headless Bevy `0.20.1` ray-traced acoustics, distance attenuation bounds, room occlusion state transitions, and speed-of-sound thunder delay scheduling (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Headless ECS acoustics and direction bridge** (`headless_bevy_ecs_acoustics_and_direction_bridge_invariants`): runs `RaytracedAudioPlugin` under `MinimalPlugins`, verifies finite emitter DSP params, checks `raytracer_dir_to_binaural_dir` `Z`-polarity flip and degenerate-vector fallback, and renders finite stereo PCM via `bridge_render_spatial_pcm`.
2. **Distance attenuation and room occlusion** (`distance_attenuation_and_room_occlusion_state_updates`): checks `clamp_bounce_depth_pure`, `validate_bounce_depth_pure`, `clamp_absorption_bps_pure`, `validate_absorption_bps_pure`, monotonic `attenuate_multi_bounce_energy_pure`, and outdoor-to-enclosed stone room transitions lowering `outdoor_factor` and `rain_muffle_cutoff_hz`, plus `early_taps` cap compliance.
3. **Thunder delay queue speed-of-sound invariants** (`acoustic_thunder_delay_queue_speed_of_sound_invariants`): verifies exact `distance / SPEED_OF_SOUND_MPS` delays across near (`85.75 m`), mid (`343.0 m`), and far (`1029.0 m`) strikes, strict monotonic ordering, valid stereo pan bounds, and `PendingThunderQueue` firing `ThunderCrackReadyEvent` on a `250 ms` headless tick.
