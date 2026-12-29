//! End-to-end headless Bevy `0.20.1` integration tests for `ef-raytraced-audio-bevy`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::{App, Update};
use bevy::ecs::message::{MessageReader, Messages};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::ResMut;
use bevy::time::TimeUpdateStrategy;
use bevy::transform::components::Transform;
use bevy_raytraced_audio::{
    AcousticConfig, AcousticSurfaceHit, MaterialPreset, SPEED_OF_SOUND_MPS, Vec3 as AcousticVec3,
};
use bevy_weather_core::{
    LightningMotionMode, LightningSystemState, ThunderEvent, WeatherCorePlugin, WeatherDirector,
    WeatherPreset,
};
use ef_raytraced_audio_bevy::{
    AcousticMeshTag, AcousticPulseBuffer, AcousticRaytracerResource, AcousticSceneResource,
    BinauralSpatialProcessor, HudCompassArc, ListeningMode, PendingThunderQueue,
    RaytracedAudioPlugin, RaytracedAudioSystems, SpatialAudioEmitter, SpatialListener,
    ThunderCrackReadyEvent, WeatherAudioCouplingState, bridge_render_spatial_pcm,
    direction_to_bearing_elevation, normalize_arc_position, raytracer_dir_to_binaural_dir,
    schedule_thunder_from_bolt_world_pos,
};

#[derive(Resource, Default)]
struct CollectedThunderCracks {
    events: Vec<ThunderCrackReadyEvent>,
}

fn collect_thunder_cracks_system(
    mut reader: MessageReader<ThunderCrackReadyEvent>,
    mut collected: ResMut<CollectedThunderCracks>,
) {
    for ev in reader.read() {
        collected.events.push(ev.clone());
    }
}

fn build_headless_app(weather_preset: WeatherPreset, motion_mode: LightningMotionMode) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .add_plugins(
            WeatherCorePlugin::new(weather_preset)
                .with_motion_mode(motion_mode)
                .with_lightning_seed(0xC0DE_BEEF_2026_1113),
        )
        .add_plugins(RaytracedAudioPlugin::with_acoustic_config(AcousticConfig {
            room_probe_rays: 96,
            reflection_rays: 48,
            ..AcousticConfig::default()
        }))
        .init_resource::<CollectedThunderCracks>()
        .add_systems(
            Update,
            collect_thunder_cracks_system.after(RaytracedAudioSystems::TickThunderQueue),
        );
    app
}

#[test]
fn walking_listener_outdoors_to_enclosed_stone_room_muffles_rain_and_lengthens_rt60() {
    let mut app = build_headless_app(WeatherPreset::Thunderstorm, LightningMotionMode::Normal);

    // Add a closed stone room centered at (0, 2, 0) with size (8, 4, 8) and an outdoor ground plane.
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

    // Spawn listener outdoors far from the stone room.
    let listener_ent = app
        .world_mut()
        .spawn((
            SpatialListener::headphones(),
            Transform::from_xyz(30.0, 1.6, 0.0),
        ))
        .id();

    // Spawn an overhead outdoor rain emitter above the courtyard/room.
    app.world_mut().spawn((
        SpatialAudioEmitter::new(100, 1.0).as_outdoor_weather(),
        Transform::from_xyz(30.0, 20.0, 0.0),
    ));

    app.update();

    let outdoor_coupling = *app.world().resource::<WeatherAudioCouplingState>();
    let outdoor_rt = app.world().resource::<AcousticRaytracerResource>();
    let outdoor_rain_params = outdoor_rt
        .dsp_params(100)
        .expect("outdoor rain emitter DSP params must exist")
        .clone();

    assert!(
        outdoor_coupling.weather_source_connected,
        "WeatherDirector should be connected"
    );
    assert!(
        outdoor_coupling.outdoor_factor > 0.35,
        "expected open-sky outdoor_factor > 0.35 outdoors, got {}",
        outdoor_coupling.outdoor_factor
    );
    assert!(
        outdoor_coupling.rain_muffle_cutoff_hz > 3_500.0,
        "expected bright outdoor rain cutoff > 3500 Hz, got {}",
        outdoor_coupling.rain_muffle_cutoff_hz
    );

    // Render outdoor rain sample through ef-audio-playback-bridge.
    let outdoor_rain_wav = outdoor_coupling
        .synthesize_coupled_rain_pcm(200, false, 0.0, 0x1111)
        .expect("outdoor coupled rain synthesis must succeed");

    // Walk the listener inside the enclosed stone room.
    {
        let mut tr = app
            .world_mut()
            .get_mut::<Transform>(listener_ent)
            .expect("listener Transform must exist");
        tr.translation = bevy::math::Vec3::new(0.0, 1.6, 0.0);
    }

    app.update();

    let indoor_coupling = *app.world().resource::<WeatherAudioCouplingState>();
    let indoor_rt = app.world().resource::<AcousticRaytracerResource>();
    let indoor_rain_params = indoor_rt
        .dsp_params(100)
        .expect("indoor rain emitter DSP params must exist")
        .clone();

    assert!(
        indoor_coupling.outdoor_factor < 0.05,
        "expected enclosed stone room outdoor_factor ~ 0.0, got {}",
        indoor_coupling.outdoor_factor
    );
    assert!(
        indoor_coupling.rain_muffle_cutoff_hz < 900.0,
        "expected roof-muffled indoor rain cutoff < 900 Hz, got {}",
        indoor_coupling.rain_muffle_cutoff_hz
    );
    assert!(
        indoor_coupling.rain_muffle_cutoff_hz < outdoor_coupling.rain_muffle_cutoff_hz * 0.25,
        "indoor rain cutoff ({}) should be dramatically lower than outdoor ({})",
        indoor_coupling.rain_muffle_cutoff_hz,
        outdoor_coupling.rain_muffle_cutoff_hz
    );
    assert!(
        indoor_coupling.rain_gain < outdoor_coupling.rain_gain * 0.6,
        "indoor rain gain ({}) should be softer than outdoor ({})",
        indoor_coupling.rain_gain,
        outdoor_coupling.rain_gain
    );
    assert!(
        indoor_rain_params.muffle_cutoff_hz < outdoor_rain_params.muffle_cutoff_hz,
        "emitter DSP muffle cutoff must drop indoors ({} vs {})",
        indoor_rain_params.muffle_cutoff_hz,
        outdoor_rain_params.muffle_cutoff_hz
    );
    assert!(
        indoor_coupling.reverb_rt60_s[1] > outdoor_coupling.reverb_rt60_s[1] + 0.1,
        "enclosed stone room mid RT60 ({}) must exceed open-air RT60 ({})",
        indoor_coupling.reverb_rt60_s[1],
        outdoor_coupling.reverb_rt60_s[1]
    );

    // Indoor synthesized rain bed should be darker (lower high-frequency ratio) and softer.
    let indoor_rain_wav = indoor_coupling
        .synthesize_coupled_rain_pcm(200, false, 0.0, 0x1111)
        .expect("indoor coupled rain synthesis must succeed");
    assert!(
        indoor_rain_wav.rms() < outdoor_rain_wav.rms(),
        "indoor rain RMS ({}) should be softer than outdoor ({})",
        indoor_rain_wav.rms(),
        outdoor_rain_wav.rms()
    );
    assert!(
        indoor_rain_wav.high_freq_ratio() < outdoor_rain_wav.high_freq_ratio(),
        "indoor rain high-frequency ratio ({}) should be darker than outdoor ({})",
        indoor_rain_wav.high_freq_ratio(),
        outdoor_rain_wav.high_freq_ratio()
    );
}

#[test]
fn dynamic_door_open_and_close_updates_occlusion_and_muffle_cutoff_on_next_tick() {
    let mut app = build_headless_app(WeatherPreset::Clear, LightningMotionMode::Normal);

    // Listener at -Z side, emitter at +Z side, separated by a dynamic stone door at Z = 0.
    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, -4.0),
    ));
    app.world_mut().spawn((
        SpatialAudioEmitter::new(42, 1.0),
        Transform::from_xyz(0.0, 1.6, 4.0),
    ));
    let door_ent = app
        .world_mut()
        .spawn((
            AcousticMeshTag::slab(77, [6.0, 4.0, 0.4], MaterialPreset::Stone),
            Transform::from_xyz(0.0, 2.0, 0.0),
        ))
        .id();

    // Tick 1: door closed -> heavily occluded, low muffle cutoff.
    app.update();
    let closed_em = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .last_frame
        .emitters
        .iter()
        .find(|e| e.source_id == 42)
        .expect("emitter 42 must be present")
        .clone();
    assert!(
        closed_em.occlusion_factor > 0.7,
        "closed stone door must occlude emitter, got occlusion_factor={}",
        closed_em.occlusion_factor
    );
    assert!(
        closed_em.muffle_cutoff_hz < 3_000.0,
        "closed stone door must muffle cutoff, got {} Hz",
        closed_em.muffle_cutoff_hz
    );

    // Open door -> next tick immediately clears occlusion and restores full bandwidth.
    app.world_mut()
        .get_mut::<AcousticMeshTag>(door_ent)
        .expect("door tag must exist")
        .enabled = false;
    app.update();
    let open_em = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .last_frame
        .emitters
        .iter()
        .find(|e| e.source_id == 42)
        .expect("emitter 42 must be present")
        .clone();
    assert!(
        open_em.occlusion_factor < 0.05,
        "open door must clear occlusion immediately, got occlusion_factor={}",
        open_em.occlusion_factor
    );
    assert!(
        open_em.muffle_cutoff_hz > 18_000.0,
        "open door must restore bright cutoff, got {} Hz",
        open_em.muffle_cutoff_hz
    );

    // Close door again -> occlusion returns on the very next tick.
    app.world_mut()
        .get_mut::<AcousticMeshTag>(door_ent)
        .expect("door tag must exist")
        .enabled = true;
    app.update();
    let reclosed_em = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .last_frame
        .emitters
        .iter()
        .find(|e| e.source_id == 42)
        .expect("emitter 42 must be present")
        .clone();
    assert!(
        reclosed_em.occlusion_factor > 0.7,
        "re-closed door must re-occlude on next tick, got {}",
        reclosed_em.occlusion_factor
    );
}

#[test]
fn thunder_exact_3d_distance_delays_match_343_mps_and_flash_fires_immediately() {
    let cases = [
        (343.0_f32, 1.0_f32),
        (686.0_f32, 2.0_f32),
        (85.0_f32, 85.0 / SPEED_OF_SOUND_MPS),
    ];

    for (dist_m, expected_delay_s) in cases {
        let mut app = build_headless_app(WeatherPreset::Thunderstorm, LightningMotionMode::Normal);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )));
        app.world_mut().spawn((
            SpatialListener::headphones(),
            Transform::from_xyz(0.0, 1.6, 0.0),
        ));
        app.update();

        let bolt_pos = [dist_m, 1.6, 0.0];
        let entry = {
            let mut queue = app.world_mut().resource_mut::<PendingThunderQueue>();
            queue.schedule_thunder_from_bolt_world_pos(bolt_pos, [0.0, 1.6, 0.0], 0.9, false)
        };

        assert!(
            entry.visual_flash_triggered,
            "visual flash must trigger immediately at strike time"
        );
        assert!(
            (entry.distance_m - dist_m).abs() < 1.0e-3,
            "distance mismatch: {} vs {}",
            entry.distance_m,
            dist_m
        );
        assert!(
            (entry.total_delay_s - expected_delay_s).abs() < 1.0e-4,
            "delay mismatch at {dist_m} m: {} vs {}",
            entry.total_delay_s,
            expected_delay_s
        );
        assert!(
            entry.audio_event.validate().is_ok(),
            "ef-audio-playback-bridge ThunderAudioEvent validation failed"
        );
        assert_eq!(
            app.world()
                .resource::<PendingThunderQueue>()
                .visual_flashes_triggered,
            1
        );

        let dt = 0.05_f32;
        let max_steps = ((expected_delay_s / dt).ceil() as usize) + 4;
        let mut fired_at_s = None;
        let mut elapsed_s = 0.0_f32;

        for _ in 0..max_steps {
            app.update();
            elapsed_s += dt;
            let collected = app.world().resource::<CollectedThunderCracks>();
            if !collected.events.is_empty() && fired_at_s.is_none() {
                fired_at_s = Some(elapsed_s);
                let ev = &collected.events[0];
                assert!(
                    (ev.scheduled_delay_s - expected_delay_s).abs() < 1.0e-4,
                    "ready event scheduled delay mismatch"
                );
                assert!(
                    ev.direction_local_dsp[0] > 0.9,
                    "bolt on +X right must arrive from +X in DSP coordinates, got {:?}",
                    ev.direction_local_dsp
                );
                break;
            }
        }

        let actual_s = fired_at_s.expect("ThunderCrackReadyEvent must fire after delay");
        assert!(
            actual_s + 0.001 >= expected_delay_s,
            "thunder at {dist_m} m fired too early: {actual_s} s < {expected_delay_s} s"
        );
        assert!(
            actual_s <= expected_delay_s + dt + 0.01,
            "thunder at {dist_m} m fired too late: {actual_s} s > {} s",
            expected_delay_s + dt
        );
    }

    // Verify pure helper matches formula directly.
    let direct =
        schedule_thunder_from_bolt_world_pos([0.0, 0.0, -343.0], [0.0, 0.0, 0.0], 1.0, true);
    assert!((direct.total_delay_s - 1.0).abs() < 1.0e-5);
    assert!(direct.visual_flash_triggered);
    assert!(direct.reduced_motion);
    assert!(
        direct.direction_local_dsp[2] < -0.9,
        "bolt straight ahead (-Z) must map to -Z in DSP space, got {:?}",
        direct.direction_local_dsp
    );
}

#[test]
fn weather_core_thunder_event_flows_into_pending_queue_and_ready_crack_event() {
    let mut app = build_headless_app(
        WeatherPreset::Thunderstorm,
        LightningMotionMode::ReducedMotion,
    );
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    app.update();

    // Disable automatic rain-loop randomness so we test one clean strike from WeatherCorePlugin.
    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .current
        .lightning_rate_hz = 0.0;

    let strike_event = {
        let mut lightning = app.world_mut().resource_mut::<LightningSystemState>();
        lightning.listener_pos = [0.0, 1.6, 0.0];
        lightning
            .trigger_strike([171.5, 180.0, 0.0], [171.5, 1.6, 0.0], 0.8)
            .expect("manual lightning strike must emit ThunderEvent")
    };
    app.world_mut()
        .resource_mut::<Messages<ThunderEvent>>()
        .write(strike_event);

    // On this tick, WeatherCore's ThunderEvent is ingested into PendingThunderQueue.
    app.update();
    assert_eq!(app.world().resource::<PendingThunderQueue>().len(), 1);
    assert_eq!(
        app.world()
            .resource::<CollectedThunderCracks>()
            .events
            .len(),
        0,
        "crack must not fire immediately at 171.5 m (~0.5 s delay)"
    );

    // Step 4 more ticks (0.4 s total) -> still waiting.
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(
        app.world()
            .resource::<CollectedThunderCracks>()
            .events
            .len(),
        0,
        "crack must still wait at 0.4 s for 0.5 s travel delay"
    );

    // Step 1 more tick (0.5 s total) -> fires now with reduced_motion flag propagated!
    app.update();
    let collected = app.world().resource::<CollectedThunderCracks>();
    assert_eq!(collected.events.len(), 1);
    assert!(collected.events[0].reduced_motion);
    assert!(collected.events[0].audio_event.validate().is_ok());
}

#[test]
fn binaural_spatial_processor_renders_finite_headphone_pcm_with_itd_contrast() {
    let mut app = build_headless_app(WeatherPreset::Clear, LightningMotionMode::Normal);
    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    // Place emitter hard right (+X) at 3 meters.
    app.world_mut().spawn((
        SpatialAudioEmitter::new(7, 1.0),
        Transform::from_xyz(3.0, 1.6, 0.0),
    ));
    app.update();

    let params = app
        .world()
        .resource::<AcousticRaytracerResource>()
        .dsp_params(7)
        .expect("emitter 7 DSP params must exist")
        .clone();
    assert!(
        params.direction_local[0] > 0.9,
        "expected hard-right DSP direction (+X), got {:?}",
        params.direction_local
    );

    let sr = 48_000_u32;
    let mut proc = BinauralSpatialProcessor::new(sr).expect("DSP processor init must succeed");

    // Generate a 1 kHz sine tone burst and render stereo headphone PCM.
    let len = 4_096usize;
    let delay_pad = ((params.propagation_delay_s * sr as f32).ceil() as usize) + 512;
    let total_len = delay_pad + len;
    let mut mono = vec![0.0_f32; total_len];
    for (i, sample) in mono.iter_mut().take(len).enumerate() {
        let phase = TAU * 1_000.0 * (i as f32) / (sr as f32);
        *sample = 0.5 * phase.sin();
    }
    let mut stereo = vec![[0.0_f32; 2]; total_len];
    bridge_render_spatial_pcm(
        &mut proc,
        &params,
        ListeningMode::HeadphonesBinaural,
        &mono,
        &mut stereo,
    );

    let mut energy_l = 0.0_f32;
    let mut energy_r = 0.0_f32;
    let mut first_l = None;
    let mut first_r = None;
    for (idx, frame) in stereo.iter().enumerate() {
        assert!(frame[0].is_finite() && frame[1].is_finite());
        assert!(
            frame[0].abs() <= 1.0 && frame[1].abs() <= 1.0,
            "PCM sample must not clip: {frame:?}"
        );
        energy_l += frame[0] * frame[0];
        energy_r += frame[1] * frame[1];
        if first_l.is_none() && frame[0].abs() > 1.0e-3 {
            first_l = Some(idx);
        }
        if first_r.is_none() && frame[1].abs() > 1.0e-3 {
            first_r = Some(idx);
        }
    }

    assert!(
        energy_r > energy_l * 1.4,
        "right-ear energy ({energy_r}) must dominate left-ear energy ({energy_l}) for +X source"
    );
    let fl = first_l.expect("left ear must receive signal");
    let fr = first_r.expect("right ear must receive signal");
    assert!(
        fr < fl,
        "right ear ({fr}) must receive sound before left ear ({fl}) via Woodworth ITD"
    );
}

#[test]
fn deaf_hoh_pulse_buffer_and_compass_arc_record_occlusion_bearing_and_decay() {
    let mut app = build_headless_app(WeatherPreset::Clear, LightningMotionMode::Normal);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));

    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    // Open emitter on the left (-X, straight ahead-left).
    app.world_mut().spawn((
        SpatialAudioEmitter::new(11, 1.0),
        Transform::from_xyz(-3.0, 1.6, -3.0),
    ));
    // Occluded emitter on the right (+X) behind a stone wall.
    app.world_mut().spawn((
        SpatialAudioEmitter::new(22, 1.0),
        Transform::from_xyz(5.0, 1.6, 0.0),
    ));
    app.world_mut().spawn((
        AcousticMeshTag::slab(99, [0.4, 4.0, 6.0], MaterialPreset::Stone),
        Transform::from_xyz(2.5, 2.0, 0.0),
    ));

    app.update();

    let compass = app.world().resource::<HudCompassArc>().clone();
    let open_ind = compass
        .indicators()
        .iter()
        .find(|i| i.source_id == 11)
        .expect("open emitter 11 must appear on HudCompassArc");
    assert!(!open_ind.occluded, "emitter 11 should be unoccluded");
    assert!(
        open_ind.bearing_rad < -0.2 && open_ind.bearing_rad > -FRAC_PI_2,
        "emitter 11 at (-3, 0, -3) should have negative left-front bearing, got {}",
        open_ind.bearing_rad
    );
    assert!(
        open_ind.arc_x < 0.0 && open_ind.arc_x >= -1.0,
        "normalized arc_x should be left-of-center in [-1, 0), got {}",
        open_ind.arc_x
    );

    if let Some(occ_ind) = compass.indicators().iter().find(|i| i.source_id == 22) {
        assert!(
            occ_ind.occluded,
            "emitter 22 behind stone wall must be tagged occluded"
        );
        assert!(
            occ_ind.bearing_rad > 1.0,
            "emitter 22 should be to the right (+bearing)"
        );
    }

    // Check AcousticPulseBuffer populated with surface hits and verify clean decay over time.
    let mut pulse_buf = AcousticPulseBuffer::new(16, 1.0, 0.05);
    pulse_buf.push_hit(
        AcousticSurfaceHit {
            position: AcousticVec3::new(2.5, 1.6, 0.0),
            normal: AcousticVec3::new(-1.0, 0.0, 0.0),
            intensity: 0.8,
            band_color_hint: [1.0, 0.6, 0.2],
            source_id: 22,
        },
        true,
    );
    assert_eq!(pulse_buf.len(), 1);
    assert!(pulse_buf.pulses[0].occluded);

    pulse_buf.decay(0.5);
    assert_eq!(pulse_buf.len(), 1);
    assert!(
        pulse_buf.pulses[0].remaining_intensity < 0.8,
        "pulse must decay after 0.5 s"
    );

    pulse_buf.decay(0.6);
    assert!(
        pulse_buf.is_empty(),
        "pulse must expire cleanly past 1.0 s lifetime"
    );

    // Verify coordinate helper invariants.
    let fwd = raytracer_dir_to_binaural_dir(AcousticVec3::new(0.0, 0.0, 1.0));
    assert!(
        (fwd[2] + 1.0).abs() < 1.0e-5,
        "+Z raytracer forward maps to -Z DSP forward"
    );
    let (bearing_right, elev_up) = direction_to_bearing_elevation([1.0, 0.0, 0.0]);
    assert!((bearing_right - FRAC_PI_2).abs() < 1.0e-4);
    assert!(elev_up.abs() < 1.0e-4);
    assert!((normalize_arc_position(PI) - 1.0).abs() < 1.0e-5);
    assert!((normalize_arc_position(-PI) + 1.0).abs() < 1.0e-5);
}
