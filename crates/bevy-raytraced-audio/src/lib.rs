#![forbid(unsafe_code)]
//! Clean-room pure-Rust 3D ray-traced acoustics engine.
//!
//! Provides:
//! - Finite-guarded `[f32; 3]` vector math, AABB, Moller-Trumbore intersection,
//!   and deterministic SplitMix64 + Fibonacci sphere sampling
//! - 3-band (`250 Hz / 1 kHz / 4 kHz`) energy-conserving acoustic materials and nine presets
//! - Dynamic median-split `AcousticBvh` supporting live refit/rebuild and group toggling
//! - Room, hallway, slab wall, portal doorway, and ground geometry builders
//! - Real-time raytracer with cone multi-wall occlusion/permeation, edge/portal diffraction,
//!   multi-bounce early reflections (`<= 4` bounces, `<= 16` taps), Sabine/Eyring room RT60,
//!   skybox `outdoor_factor`, propagation delay (`343 m/s`), ISO-inspired air absorption,
//!   radial Doppler pitch shift, and Deaf/HoH surface-hit pulses
//! - Five bounded zero-escape Kani formal-verification harnesses

pub mod bvh;
pub mod kani_proofs;
pub mod material;
pub mod math;
pub mod scene;
pub mod spatial_binaural_room_bounds;
pub mod tracer;

pub use bvh::{AcousticBvh, AcousticMesh, AcousticTriangle, BvhHit};
pub use kani_proofs::RAYTRACED_AUDIO_KANI_HARNESS_COUNT;
pub use material::{
    AcousticBands, AcousticMaterial, BAND_FREQUENCIES_HZ, MaterialId, MaterialLibrary,
    MaterialPreset, conserve_energy_band,
};
pub use math::{
    Aabb, EPSILON_LEN, Ray, RayTriHit, SplitMix64, Vec3, build_orthonormal_basis,
    cosine_hemisphere_dir, fibonacci_sphere_dir, fibonacci_sphere_dirs, intersect_ray_triangle,
};
pub use scene::{
    AcousticScene, HallwayAxis, PortalWallSpec, build_box_room, build_box_room_materials,
    build_ground_plane, build_hallway, build_slab_wall, build_wall_with_portal,
};
pub use spatial_binaural_room_bounds::{
    AUDIO_BPS_SCALE, AcousticEnergySplit, MAX_AZIMUTH_MDEG, MAX_HEADPHONE_ITD_US,
    MAX_ROOM_REFLECTION_BOUNCES, SpatialAudioBoundsError, SpatialBinauralParams,
    compute_acoustic_energy_split_pure, compute_clamped_itd_us_pure,
    is_acoustic_energy_conserved_bps, is_valid_headphone_ild_bps, is_valid_headphone_itd_us,
    is_valid_reflection_bounces, is_valid_room_absorption_bps,
    validate_spatial_binaural_room_params,
};
pub use tracer::{
    AcousticConfig, AcousticError, AcousticFrameResult, AcousticRaytracer, AcousticSurfaceHit,
    EarlyReflectionTap, EmitterAcousticResult, EmitterPose, ListenerPose,
    MAX_EARLY_REFLECTION_TAPS, MAX_MUFFLE_CUTOFF_HZ, MAX_OCCLUSION_CONE_RAYS,
    MAX_OCCLUSION_HITS_PER_RAY, MAX_REFLECTION_BOUNCES, MAX_REFLECTION_RAYS, MAX_ROOM_PROBE_RAYS,
    MAX_RT60_S, MAX_SURFACE_HITS, MAX_TRACE_DISTANCE_M, MIN_MUFFLE_CUTOFF_HZ, MIN_RT60_S,
    RoomAcoustics, SPEED_OF_SOUND_MPS, compute_air_absorption, compute_distance_gain,
    compute_doppler_ratio, compute_eyring_rt60_band, compute_muffle_cutoff_from_loss,
    compute_muffle_cutoff_hz, compute_outdoor_factor, compute_propagation_delay_s,
};
