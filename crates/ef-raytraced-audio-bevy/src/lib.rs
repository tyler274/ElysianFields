#![forbid(unsafe_code)]
//! Clean-room Bevy `0.20.1` plugin crate integrating:
//! - [`bevy_raytraced_audio`]: dynamic BVH, cone occlusion, diffraction, early reflections,
//!   Sabine/Eyring RT60, skybox `outdoor_factor`, Doppler, and surface-hit pulses.
//! - [`bevy_binaural_dsp`]: Woodworth ITD/ILD, pinna HRTF, 16-tap early reflections, and
//!   unitary Hadamard FDN-8 late reverb.
//! - [`bevy_weather_core`]: `WeatherDirector` rain/wind/fog coupling and `ThunderEvent`
//!   speed-of-sound (`343.0 m/s`) delay scheduling.
//! - [`ef_audio_playback_bridge`]: validated `WeatherAudioParams` and `ThunderAudioEvent`
//!   synthesis descriptors.
//!
//! Coordinate convention bridge:
//! - `bevy_raytraced_audio::ListenerPose::local_direction` emits `+X` right, `+Y` up, `+Z` forward.
//! - `bevy_binaural_dsp::SpatialDspParams::direction_local` expects `+X` right, `+Y` up, `-Z` forward.
//! - [`raytracer_dir_to_binaural_dir`] negates the `Z` component and safely normalizes.

pub mod accessibility;
pub mod components;
pub mod plugin;
pub mod ray_bounce_and_absorption_bounds;
pub mod scene_res;
pub mod thunder;
pub mod weather_coupling;

pub use accessibility::{
    AcousticPulse, AcousticPulseBuffer, CompassIndicator, HudCompassArc,
    direction_to_bearing_elevation, normalize_arc_position,
};
pub use bevy_binaural_dsp::{
    BinauralSpatialProcessor, EarlyTapDsp, ListeningMode, SpatialDspParams,
};
pub use bevy_raytraced_audio::{
    AcousticConfig, AcousticFrameResult, AcousticScene, AcousticSurfaceHit, EmitterAcousticResult,
    MaterialId, MaterialPreset, RoomAcoustics, SPEED_OF_SOUND_MPS,
};
pub use components::{AcousticMeshShape, AcousticMeshTag, SpatialAudioEmitter, SpatialListener};
pub use plugin::{
    RaytracedAudioPlugin, RaytracedAudioSystems, couple_weather_audio_system,
    sync_acoustic_meshes_system, tick_thunder_queue_system, trace_acoustics_system,
    update_accessibility_visualizers_system,
};
pub use ray_bounce_and_absorption_bounds::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, DEFAULT_MAX_BOUNCE_DEPTH,
    DEFAULT_MAX_REFLECTION_TAPS, MAX_BOUNCE_DEPTH, MIN_BOUNCE_DEPTH,
    attenuate_multi_bounce_energy_pure, clamp_absorption_bps_pure, clamp_bounce_depth_pure,
    reflect_energy_bps_pure, validate_absorption_bps_pure, validate_bounce_depth_pure,
};
pub use scene_res::{AcousticRaytracerResource, AcousticSceneResource, RaytracedAudioConfig};
pub use thunder::{
    PendingThunderEntry, PendingThunderQueue, ThunderCrackReadyEvent, nearest_point_on_bolt,
    nearest_point_on_segment, schedule_thunder_from_bolt_oriented,
    schedule_thunder_from_bolt_world_pos,
};
pub use weather_coupling::{
    WeatherAudioCouplingState, apply_weather_coupling_to_params, compute_weather_audio_coupling,
};

/// Converts a listener-local direction from `bevy-raytraced-audio`
/// (`+X` right, `+Y` up, `+Z` forward) into `bevy-binaural-dsp` convention
/// (`+X` right, `+Y` up, `-Z` forward).
#[must_use]
pub fn raytracer_dir_to_binaural_dir(dir: bevy_raytraced_audio::Vec3) -> [f32; 3] {
    let s = dir.sanitize();
    let x = s.x();
    let y = s.y();
    let z = -s.z();
    let len = (x * x + y * y + z * z).sqrt();
    if len <= 1.0e-6 || !len.is_finite() {
        [0.0, 0.0, -1.0]
    } else {
        [x / len, y / len, z / len]
    }
}

/// Converts a ray-traced emitter result and room estimate into [`SpatialDspParams`]
/// compatible with [`BinauralSpatialProcessor`].
///
/// Properly flips listener-local `Z` forward polarity for both direct arrival direction
/// and every early-reflection tap (`<= 16`).
#[must_use]
pub fn emitter_result_to_spatial_dsp_params(
    emitter: &EmitterAcousticResult,
    room: &RoomAcoustics,
) -> SpatialDspParams {
    let early_taps = emitter
        .early_reflections
        .iter()
        .take(bevy_binaural_dsp::MAX_EARLY_TAPS)
        .map(|tap| EarlyTapDsp {
            delay_s: tap.delay_s,
            direction_local: raytracer_dir_to_binaural_dir(tap.arrival_dir_local),
            gain: [tap.gain.low, tap.gain.mid, tap.gain.high],
        })
        .collect();

    SpatialDspParams {
        direction_local: raytracer_dir_to_binaural_dir(emitter.arrival_dir_local),
        direct_gain: [
            emitter.direct_gain.low,
            emitter.direct_gain.mid,
            emitter.direct_gain.high,
        ],
        muffle_cutoff_hz: emitter.muffle_cutoff_hz,
        propagation_delay_s: emitter.propagation_delay_s,
        doppler_ratio: emitter.doppler_ratio,
        early_taps,
        rt60_s: [room.rt60_s.low, room.rt60_s.mid, room.rt60_s.high],
        room_volume_m3: room.room_volume_m3,
        outdoor_factor: room.outdoor_factor,
    }
}

/// Applies `params` and `listening_mode` to `processor` and renders a stereo PCM block.
pub fn bridge_render_spatial_pcm(
    processor: &mut BinauralSpatialProcessor,
    params: &SpatialDspParams,
    listening_mode: ListeningMode,
    mono_in: &[f32],
    stereo_out: &mut [[f32; 2]],
) {
    processor.set_listening_mode(listening_mode);
    processor.set_params_immediate(params);
    processor.process_block(mono_in, stereo_out);
}
