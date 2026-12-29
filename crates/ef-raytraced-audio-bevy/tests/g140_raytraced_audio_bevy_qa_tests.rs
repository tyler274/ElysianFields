#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::{App, Update};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::ResMut;
use bevy::time::TimeUpdateStrategy;
use bevy::transform::components::Transform;
use bevy_raytraced_audio::{
    AcousticConfig, MaterialPreset, SPEED_OF_SOUND_MPS, Vec3 as AcousticVec3,
};
use bevy_weather_core::{LightningMotionMode, WeatherCorePlugin, WeatherPreset};
use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, AcousticRaytracerResource, AcousticSceneResource,
    BinauralSpatialProcessor, ListeningMode, MAX_BOUNCE_DEPTH, PendingThunderQueue,
    RaytracedAudioPlugin, RaytracedAudioSystems, SpatialAudioEmitter, SpatialListener,
    ThunderCrackReadyEvent, WeatherAudioCouplingState, attenuate_multi_bounce_energy_pure,
    bridge_render_spatial_pcm, clamp_absorption_bps_pure, clamp_bounce_depth_pure,
    emitter_result_to_spatial_dsp_params, raytracer_dir_to_binaural_dir, reflect_energy_bps_pure,
    schedule_thunder_from_bolt_world_pos, validate_absorption_bps_pure, validate_bounce_depth_pure,
};

#[derive(Resource, Default)]
struct QaThunderLog {
    cracks: Vec<ThunderCrackReadyEvent>,
}

fn record_thunder_cracks(
    mut reader: MessageReader<ThunderCrackReadyEvent>,
    mut log: ResMut<QaThunderLog>,
) {
    for ev in reader.read() {
        log.cracks.push(ev.clone());
    }
}

fn build_qa_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )))
        .add_plugins(
            WeatherCorePlugin::new(WeatherPreset::Thunderstorm)
                .with_motion_mode(LightningMotionMode::Normal)
                .with_lightning_seed(0x0140_0032_2026_1113),
        )
        .add_plugins(RaytracedAudioPlugin::with_acoustic_config(AcousticConfig {
            room_probe_rays: 64,
            reflection_rays: 32,
            ..AcousticConfig::default()
        }))
        .init_resource::<QaThunderLog>()
        .add_systems(
            Update,
            record_thunder_cracks.after(RaytracedAudioSystems::TickThunderQueue),
        );
    app
}

#[test]
fn headless_bevy_ecs_acoustics_and_direction_bridge_invariants() {
    let mut app = build_qa_app();
    {
        let mut scene_res = app.world_mut().resource_mut::<AcousticSceneResource>();
        scene_res.add_ground_plane([0.0, 0.0, 0.0], 200.0, 200.0, MaterialPreset::Stone.id(), 1);
        scene_res.flush_bvh();
    }

    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    app.world_mut().spawn((
        SpatialAudioEmitter::new(42, 1.0),
        Transform::from_xyz(6.0, 1.6, 8.0),
    ));

    app.update();

    let rt = app.world().resource::<AcousticRaytracerResource>();
    let params = rt.dsp_params(42).expect("emitter 42 dsp params");
    assert!(params.propagation_delay_s.is_finite() && params.propagation_delay_s > 0.0);
    assert!(params.muffle_cutoff_hz.is_finite() && params.muffle_cutoff_hz > 0.0);
    assert!(
        params
            .direct_gain
            .iter()
            .all(|g| g.is_finite() && *g >= 0.0)
    );

    // Direction bridge flips Z polarity and sanitizes degenerate vectors.
    let flipped = raytracer_dir_to_binaural_dir(AcousticVec3::new(0.0, 0.0, 5.0));
    assert!((flipped[0]).abs() < 1.0e-5);
    assert!((flipped[1]).abs() < 1.0e-5);
    assert!((flipped[2] + 1.0).abs() < 1.0e-5);
    assert_eq!(
        raytracer_dir_to_binaural_dir(AcousticVec3::new(0.0, 0.0, 0.0)),
        [0.0, 0.0, -1.0]
    );

    // Binaural stereo block render produces finite samples.
    let mut processor = BinauralSpatialProcessor::new(48_000).expect("dsp processor");
    let mono_in = [0.25_f32; 64];
    let mut stereo_out = [[0.0_f32; 2]; 64];
    bridge_render_spatial_pcm(
        &mut processor,
        params,
        ListeningMode::HeadphonesBinaural,
        &mono_in,
        &mut stereo_out,
    );
    assert!(
        stereo_out
            .iter()
            .all(|frame| frame[0].is_finite() && frame[1].is_finite())
    );
}

#[test]
fn distance_attenuation_and_room_occlusion_state_updates() {
    // Pure integer attenuation and bounce-depth bounds.
    assert_eq!(clamp_bounce_depth_pure(u8::MAX), MAX_BOUNCE_DEPTH);
    assert_eq!(
        validate_bounce_depth_pure(MAX_BOUNCE_DEPTH + 1),
        Err(AcousticBoundError::BounceDepthExceeded {
            depth: MAX_BOUNCE_DEPTH + 1,
            max_depth: MAX_BOUNCE_DEPTH,
        })
    );
    assert_eq!(clamp_absorption_bps_pure(50_000), ABSORPTION_BPS_SCALE);
    assert_eq!(
        validate_absorption_bps_pure(ABSORPTION_BPS_SCALE + 1),
        Err(AcousticBoundError::AbsorptionOutOfRange {
            absorption_bps: ABSORPTION_BPS_SCALE + 1,
        })
    );
    assert_eq!(reflect_energy_bps_pure(10_000, 0), 10_000);
    assert_eq!(reflect_energy_bps_pure(10_000, ABSORPTION_BPS_SCALE), 0);

    let mut prev = 10_000_u32;
    for depth in 0..=MAX_BOUNCE_DEPTH {
        let energy = attenuate_multi_bounce_energy_pure(10_000, 2_000, depth);
        assert!(energy <= prev);
        prev = energy;
    }

    // Outdoor -> enclosed stone room occlusion transition in headless Bevy ECS.
    let mut app = build_qa_app();
    {
        let mut scene_res = app.world_mut().resource_mut::<AcousticSceneResource>();
        scene_res.add_ground_plane([0.0, 0.0, 0.0], 200.0, 200.0, MaterialPreset::Stone.id(), 1);
        scene_res.add_box_room(
            [0.0, 2.0, 0.0],
            [8.0, 4.0, 8.0],
            MaterialPreset::Stone.id(),
            MaterialPreset::Stone.id(),
            MaterialPreset::Stone.id(),
            2,
        );
        scene_res.flush_bvh();
    }

    let listener = app
        .world_mut()
        .spawn((
            SpatialListener::headphones(),
            Transform::from_xyz(32.0, 1.6, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        SpatialAudioEmitter::new(77, 1.0).as_outdoor_weather(),
        Transform::from_xyz(32.0, 20.0, 0.0),
    ));

    app.update();
    let outdoor = *app.world().resource::<WeatherAudioCouplingState>();
    let outdoor_params = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .dsp_params(77)
        .expect("outdoor params")
        .clone();

    app.world_mut()
        .get_mut::<Transform>(listener)
        .expect("listener transform")
        .translation = bevy::math::Vec3::new(0.0, 1.6, 0.0);

    app.update();
    let indoor = *app.world().resource::<WeatherAudioCouplingState>();
    let indoor_params = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .dsp_params(77)
        .expect("indoor params")
        .clone();

    assert!(indoor.outdoor_factor < outdoor.outdoor_factor);
    assert!(indoor.rain_muffle_cutoff_hz < outdoor.rain_muffle_cutoff_hz);
    assert!(indoor_params.muffle_cutoff_hz <= outdoor_params.muffle_cutoff_hz);

    // Confirm conversion helper preserves early tap cap.
    let rt = app.world().resource::<AcousticRaytracerResource>();
    let frame = &rt.last_frame;
    if let Some(em) = frame.emitters.iter().find(|e| e.source_id == 77) {
        let converted = emitter_result_to_spatial_dsp_params(em, &frame.room);
        assert!(converted.early_taps.len() <= bevy_binaural_dsp::MAX_EARLY_TAPS);
    }
}

#[test]
fn acoustic_thunder_delay_queue_speed_of_sound_invariants() {
    let listener_pos = [0.0_f32, 1.6, 0.0];
    let near = schedule_thunder_from_bolt_world_pos([85.75, 1.6, 0.0], listener_pos, 0.8, false);
    let mid = schedule_thunder_from_bolt_world_pos([343.0, 1.6, 0.0], listener_pos, 0.8, false);
    let far = schedule_thunder_from_bolt_world_pos([1_029.0, 1.6, 0.0], listener_pos, 0.8, false);

    assert!((near.total_delay_s - 85.75 / SPEED_OF_SOUND_MPS).abs() < 1.0e-4);
    assert!((mid.total_delay_s - 1.0).abs() < 1.0e-4);
    assert!((far.total_delay_s - 3.0).abs() < 1.0e-4);
    assert!(near.total_delay_s < mid.total_delay_s);
    assert!(mid.total_delay_s < far.total_delay_s);
    assert!(
        near.visual_flash_triggered && mid.visual_flash_triggered && far.visual_flash_triggered
    );
    assert!(near.pan >= -1.0 && near.pan <= 1.0);

    // Enqueue near strike (0.25s delay) and advance one 250ms tick -> crack fires.
    let mut app = build_qa_app();
    {
        let mut queue = app.world_mut().resource_mut::<PendingThunderQueue>();
        let _ = queue.schedule_thunder_from_bolt_world_pos(
            [85.75, 1.6, 0.0],
            [0.0, 1.6, 0.0],
            0.9,
            false,
        );
    }
    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));

    // First update initializes ManualDuration delta=0; second update advances 250ms and fires crack.
    app.update();
    app.update();
    let log = app.world().resource::<QaThunderLog>();
    assert!(
        log.cracks
            .iter()
            .any(|ev| (ev.scheduled_delay_s - 0.25).abs() < 1.0e-3)
    );
}
