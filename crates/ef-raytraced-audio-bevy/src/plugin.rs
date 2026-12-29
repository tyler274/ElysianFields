//! Headless-safe Bevy `0.20.1` plugin wiring dynamic acoustic BVH sync, ray tracing,
//! indoor/outdoor weather coupling, `343.0 m/s` thunder delay scheduling, and
//! Deaf/Hard-of-Hearing accessibility visualizers.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{MessageReader, MessageWriter, Messages};
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::time::Time;
use bevy::transform::components::{GlobalTransform, Transform};
use bevy_raytraced_audio::{
    AcousticConfig, AcousticSurfaceHit, EmitterPose, ListenerPose, Vec3 as AcousticVec3,
    build_box_room_materials, build_slab_wall,
};
use bevy_weather_core::{LightningMotionMode, LightningSystemState, ThunderEvent, WeatherDirector};

use crate::accessibility::{
    AcousticPulseBuffer, CompassIndicator, HudCompassArc, direction_to_bearing_elevation,
    normalize_arc_position,
};
use crate::components::{AcousticMeshShape, AcousticMeshTag, SpatialAudioEmitter, SpatialListener};
use crate::emitter_result_to_spatial_dsp_params;
use crate::raytracer_dir_to_binaural_dir;
use crate::scene_res::{AcousticRaytracerResource, AcousticSceneResource, RaytracedAudioConfig};
use crate::thunder::{PendingThunderQueue, ThunderCrackReadyEvent};
use crate::weather_coupling::{
    WeatherAudioCouplingState, apply_weather_coupling_to_params, compute_weather_audio_coupling,
};

/// Ordered system sets executed by [`RaytracedAudioPlugin`] inside `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RaytracedAudioSystems {
    /// Synchronizes [`AcousticMeshTag`] entities into [`AcousticSceneResource`] BVH.
    SyncAcousticMeshes,
    /// Traces room acoustics and all [`SpatialAudioEmitter`] entities from the active listener.
    TraceAcoustics,
    /// Bridges `WeatherDirector` rain/wind/fog with `RoomAcoustics::outdoor_factor`.
    CoupleWeather,
    /// Counts down `PendingThunderQueue` entries and emits [`ThunderCrackReadyEvent`] messages.
    TickThunderQueue,
    /// Decays wall-hit pulses and refreshes accessible HUD compass indicators.
    UpdateVisualizers,
}

/// Standalone clean-room Bevy `0.20.1` plugin for ray-traced 3D acoustics and binaural HRTF DSP.
///
/// Safe to add alongside `MinimalPlugins` without requiring a window, GPU, or audio device.
#[derive(Debug, Clone, Default)]
pub struct RaytracedAudioPlugin {
    /// Plugin tuning, tracing fidelity, and accessibility parameters.
    pub config: RaytracedAudioConfig,
}

impl RaytracedAudioPlugin {
    /// Creates a plugin using the supplied acoustic tracing configuration.
    #[must_use]
    pub fn with_acoustic_config(acoustic: AcousticConfig) -> Self {
        Self {
            config: RaytracedAudioConfig {
                acoustic,
                ..RaytracedAudioConfig::default()
            },
        }
    }

    /// Creates a plugin using the supplied full [`RaytracedAudioConfig`].
    #[must_use]
    pub fn with_config(config: RaytracedAudioConfig) -> Self {
        Self { config }
    }
}

impl Plugin for RaytracedAudioPlugin {
    fn build(&self, app: &mut App) {
        let cfg = self.config.clone();
        let raytracer_res = AcousticRaytracerResource::new(cfg.acoustic);
        let pulse_buf = AcousticPulseBuffer::new(
            cfg.max_pulses,
            cfg.pulse_lifetime_s,
            cfg.pulse_min_intensity,
        );
        let compass = HudCompassArc::new(cfg.compass_max_indicators, cfg.pulse_lifetime_s);

        if !app.world().contains_resource::<AcousticSceneResource>() {
            app.init_resource::<AcousticSceneResource>();
        }
        // Allow adding WeatherCorePlugin before or after RaytracedAudioPlugin without conflict.
        if !app.world().contains_resource::<Messages<ThunderEvent>>() {
            app.add_message::<ThunderEvent>();
        }

        app.insert_resource(cfg)
            .insert_resource(raytracer_res)
            .init_resource::<WeatherAudioCouplingState>()
            .init_resource::<PendingThunderQueue>()
            .insert_resource(pulse_buf)
            .insert_resource(compass)
            .add_message::<ThunderCrackReadyEvent>()
            .configure_sets(
                Update,
                (
                    RaytracedAudioSystems::SyncAcousticMeshes,
                    RaytracedAudioSystems::TraceAcoustics,
                    RaytracedAudioSystems::CoupleWeather,
                    RaytracedAudioSystems::TickThunderQueue,
                    RaytracedAudioSystems::UpdateVisualizers,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                sync_acoustic_meshes_system.in_set(RaytracedAudioSystems::SyncAcousticMeshes),
            )
            .add_systems(
                Update,
                trace_acoustics_system.in_set(RaytracedAudioSystems::TraceAcoustics),
            )
            .add_systems(
                Update,
                couple_weather_audio_system.in_set(RaytracedAudioSystems::CoupleWeather),
            )
            .add_systems(
                Update,
                tick_thunder_queue_system.in_set(RaytracedAudioSystems::TickThunderQueue),
            )
            .add_systems(
                Update,
                update_accessibility_visualizers_system
                    .in_set(RaytracedAudioSystems::UpdateVisualizers),
            );
    }
}

type PoseQuery<T> = (
    &'static T,
    Option<&'static GlobalTransform>,
    Option<&'static Transform>,
    Option<&'static ChildOf>,
);

/// Synchronizes [`AcousticMeshTag`] entities (rooms, walls, dynamic doors) into the BVH.
pub fn sync_acoustic_meshes_system(
    mut scene_res: ResMut<AcousticSceneResource>,
    meshes: Query<PoseQuery<AcousticMeshTag>>,
) {
    for (tag, global_tr, local_tr, parent) in &meshes {
        let (pos, _, _) = resolve_pose(global_tr, local_tr, parent.is_some());

        // Lazily synthesize procedural slab/room geometry the first time a tagged entity appears.
        if !scene_res.has_group(tag.group_id) {
            match tag.shape {
                AcousticMeshShape::ExternalGroup => {}
                AcousticMeshShape::Slab { size } => {
                    let mesh = build_slab_wall(
                        AcousticVec3::from_array(pos),
                        AcousticVec3::from_array(size),
                        tag.material_id,
                        tag.group_id,
                    );
                    scene_res.append_mesh(&mesh);
                    scene_res.group_origins.insert(tag.group_id, pos);
                    scene_res.group_enabled.insert(tag.group_id, true);
                }
                AcousticMeshShape::BoxRoom {
                    size,
                    wall_material,
                    floor_material,
                    ceiling_material,
                } => {
                    let mesh = build_box_room_materials(
                        AcousticVec3::from_array(pos),
                        AcousticVec3::from_array(size),
                        wall_material,
                        floor_material,
                        ceiling_material,
                        tag.group_id,
                    );
                    scene_res.append_mesh(&mesh);
                    scene_res.group_origins.insert(tag.group_id, pos);
                    scene_res.group_enabled.insert(tag.group_id, true);
                }
            }
        }

        // Sync dynamic translation deltas for moved walls/doors.
        if let Some(&prev_pos) = scene_res.group_origins.get(&tag.group_id) {
            let delta = [
                pos[0] - prev_pos[0],
                pos[1] - prev_pos[1],
                pos[2] - prev_pos[2],
            ];
            let dist_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
            if dist_sq > 1.0e-8 {
                let _ = scene_res.translate_group(tag.group_id, delta);
            }
        }

        // Sync enabled/disabled toggle for opening/closing dynamic doors.
        let prev_enabled = scene_res.group_enabled.get(&tag.group_id).copied();
        if prev_enabled != Some(tag.enabled) {
            let _ = scene_res.set_group_enabled(tag.group_id, tag.enabled);
        }
    }

    scene_res.flush_bvh();
}

/// Traces room acoustics and every [`SpatialAudioEmitter`] against the live BVH.
pub fn trace_acoustics_system(
    scene_res: Res<AcousticSceneResource>,
    mut rt_res: ResMut<AcousticRaytracerResource>,
    listeners: Query<PoseQuery<SpatialListener>>,
    emitters: Query<PoseQuery<SpatialAudioEmitter>>,
) {
    let Some((listener_comp, l_gt, l_tr, l_parent)) = listeners.iter().next() else {
        rt_res.has_active_listener = false;
        return;
    };

    let (l_pos, l_fwd, l_up) = resolve_pose(l_gt, l_tr, l_parent.is_some());
    let listener_pose = ListenerPose::new(
        AcousticVec3::from_array(l_pos),
        AcousticVec3::from_array(l_fwd),
        AcousticVec3::from_array(l_up),
        listener_comp.acoustic_velocity(),
    );

    let mut emitter_poses = Vec::new();
    for (em, e_gt, e_tr, e_parent) in &emitters {
        let (e_pos, _, _) = resolve_pose(e_gt, e_tr, e_parent.is_some());
        emitter_poses.push(EmitterPose {
            id: em.source_id,
            position: AcousticVec3::from_array(e_pos),
            velocity: em.acoustic_velocity(),
            source_gain: em.sanitized_gain(),
            is_outdoor_weather: em.is_outdoor_weather,
        });
    }

    let frame = rt_res
        .tracer
        .trace_frame(&scene_res.scene, listener_pose, &emitter_poses);

    let mut dsp_map = BTreeMap::new();
    for em_res in &frame.emitters {
        dsp_map.insert(
            em_res.source_id,
            emitter_result_to_spatial_dsp_params(em_res, &frame.room),
        );
    }

    rt_res.last_frame = frame;
    rt_res.spatial_params = dsp_map;
    rt_res.listener_pos = l_pos;
    rt_res.listener_forward = l_fwd;
    rt_res.listener_up = l_up;
    rt_res.has_active_listener = true;
    rt_res.frame_count = rt_res.frame_count.wrapping_add(1);
}

/// Bridges `WeatherDirector` rain/wind/fog with `RoomAcoustics::outdoor_factor` and
/// muffles outdoor weather emitters automatically when the listener moves indoors.
pub fn couple_weather_audio_system(
    cfg: Res<RaytracedAudioConfig>,
    director: Option<Res<WeatherDirector>>,
    mut rt_res: ResMut<AcousticRaytracerResource>,
    mut coupling: ResMut<WeatherAudioCouplingState>,
) {
    let Some(weather_dir) = director else {
        coupling.weather_source_connected = false;
        coupling.outdoor_factor = rt_res.last_frame.room.outdoor_factor;
        coupling.reverb_rt60_s = [
            rt_res.last_frame.room.rt60_s.low,
            rt_res.last_frame.room.rt60_s.mid,
            rt_res.last_frame.room.rt60_s.high,
        ];
        coupling.room_volume_m3 = rt_res.last_frame.room.room_volume_m3;
        return;
    };

    let next_state = compute_weather_audio_coupling(&weather_dir.current, &rt_res.last_frame.room);
    *coupling = next_state;

    if !cfg.enable_weather_coupling {
        return;
    }

    let rt = &mut *rt_res;
    for em in &rt.last_frame.emitters {
        if em.is_outdoor_weather
            && let Some(params) = rt.spatial_params.get_mut(&em.source_id)
        {
            apply_weather_coupling_to_params(params, &next_state);
        }
    }
}

/// Counts down in-flight thunder wavefronts at `343.0 m/s` and enqueues new
/// [`bevy_weather_core::ThunderEvent`] strikes while keeping visual flashes immediate.
#[allow(clippy::too_many_arguments)]
pub fn tick_thunder_queue_system(
    time: Res<Time>,
    cfg: Res<RaytracedAudioConfig>,
    rt_res: Res<AcousticRaytracerResource>,
    lightning: Option<Res<LightningSystemState>>,
    mut thunder_reader: MessageReader<ThunderEvent>,
    mut queue: ResMut<PendingThunderQueue>,
    mut crack_writer: MessageWriter<ThunderCrackReadyEvent>,
    mut pulse_buf: ResMut<AcousticPulseBuffer>,
    mut compass: ResMut<HudCompassArc>,
) {
    // Tick already-queued strikes first so newly emitted strikes start with their full delay_s.
    let ready_events = queue.tick(time.delta_secs());
    for ready in ready_events {
        if cfg.enable_thunder_visual_markers {
            compass.push_transient(
                ready.strike_id,
                ready.direction_local_dsp,
                ready.intensity,
                false,
                [0.85, 0.88, 1.0],
                true,
            );
            pulse_buf.push_hit(
                AcousticSurfaceHit {
                    position: AcousticVec3::from_array(ready.bolt_world_pos),
                    normal: AcousticVec3::UP,
                    intensity: ready.intensity,
                    band_color_hint: [0.85, 0.88, 1.0],
                    source_id: ready.strike_id,
                },
                false,
            );
        }
        let _ = crack_writer.write(ready);
    }

    let reduced_motion = lightning
        .as_ref()
        .is_some_and(|l| matches!(l.motion_mode, LightningMotionMode::ReducedMotion));
    let active_bolt_ref = lightning.as_ref().map(|l| &l.active_bolt);

    for ev in thunder_reader.read() {
        let bolt_for_strike = active_bolt_ref.filter(|b| {
            !b.segments.is_empty()
                && lightning
                    .as_ref()
                    .is_some_and(|l| l.strike_counter == ev.strike_id)
        });
        let _ = queue.enqueue_weather_thunder_event(
            ev,
            rt_res.listener_pos,
            rt_res.listener_forward,
            rt_res.listener_up,
            bolt_for_strike,
            reduced_motion,
        );
    }
}

/// Decays wall-hit surface pulses and updates normalized [`HudCompassArc`] indicators.
pub fn update_accessibility_visualizers_system(
    time: Res<Time>,
    cfg: Res<RaytracedAudioConfig>,
    rt_res: Res<AcousticRaytracerResource>,
    mut pulse_buf: ResMut<AcousticPulseBuffer>,
    mut compass: ResMut<HudCompassArc>,
) {
    let dt = time.delta_secs();
    pulse_buf.decay(dt);

    let mut occlusion_by_id = BTreeMap::new();
    let mut live_indicators = Vec::with_capacity(rt_res.last_frame.emitters.len());

    for em in &rt_res.last_frame.emitters {
        let occluded = em.occlusion_factor >= cfg.occlusion_tag_threshold;
        occlusion_by_id.insert(em.source_id, occluded);

        let dir_dsp = raytracer_dir_to_binaural_dir(em.arrival_dir_local);
        let (bearing_rad, elevation_rad) = direction_to_bearing_elevation(dir_dsp);
        let intensity = (em.direct_gain.perceptual_average() * 1.5).clamp(0.0, 1.0);
        if intensity >= cfg.pulse_min_intensity {
            live_indicators.push(CompassIndicator {
                source_id: em.source_id,
                bearing_rad,
                elevation_rad,
                arc_x: normalize_arc_position(bearing_rad),
                intensity,
                occluded,
                occlusion_factor: em.occlusion_factor,
                band_color_hint: em.direct_gain.as_color_hint(),
                is_thunder: false,
                is_outdoor_weather: em.is_outdoor_weather,
                age_s: 0.0,
            });
        }
    }

    for &hit in &rt_res.last_frame.surface_hits {
        let occluded = occlusion_by_id
            .get(&hit.source_id)
            .copied()
            .unwrap_or(false);
        pulse_buf.push_hit(hit, occluded);
    }

    compass.refresh(dt, live_indicators);
}

fn sanitize_pose_vec3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if v[0].is_finite() && v[1].is_finite() && v[2].is_finite() {
        v
    } else {
        fallback
    }
}

fn resolve_pose(
    global_tr: Option<&GlobalTransform>,
    local_tr: Option<&Transform>,
    has_parent: bool,
) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (pos, fwd, up) = if has_parent && let Some(gt) = global_tr {
        let pos = gt.translation();
        let fwd = gt.forward().as_vec3();
        let up = gt.up().as_vec3();
        (
            [pos.x, pos.y, pos.z],
            [fwd.x, fwd.y, fwd.z],
            [up.x, up.y, up.z],
        )
    } else if let Some(tr) = local_tr {
        let pos = tr.translation;
        let fwd = tr.forward().as_vec3();
        let up = tr.up().as_vec3();
        (
            [pos.x, pos.y, pos.z],
            [fwd.x, fwd.y, fwd.z],
            [up.x, up.y, up.z],
        )
    } else if let Some(gt) = global_tr {
        let pos = gt.translation();
        let fwd = gt.forward().as_vec3();
        let up = gt.up().as_vec3();
        (
            [pos.x, pos.y, pos.z],
            [fwd.x, fwd.y, fwd.z],
            [up.x, up.y, up.z],
        )
    } else {
        ([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0])
    };
    (
        sanitize_pose_vec3(pos, [0.0, 0.0, 0.0]),
        sanitize_pose_vec3(fwd, [0.0, 0.0, -1.0]),
        sanitize_pose_vec3(up, [0.0, 1.0, 0.0]),
    )
}
