#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use ef_spatial_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, ListenerPose, RegisterSpatialCueCommand,
    RenderSpatialMixCommand, SetSpatialDistributionProfileCommand, SpatialActorCue,
    SpatialAudioDirectorBevyPlugin, SpatialAudioDirectorResource, SpatialCueBus,
    SpatialEmitterSettings, StageZone, UpdateListenerPoseCommand, Vec3,
};

fn build_headless_app() -> App {
    let mut app = App::new();
    app.add_plugins(SpatialAudioDirectorBevyPlugin);
    app.update();
    app
}

#[test]
fn plugin_registers_with_minimal_plugins_and_real_bevy_audio_plugin() {
    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(SpatialAudioDirectorBevyPlugin);
    assert!(app.is_plugin_added::<AudioPlugin>());
    assert!(
        app.world()
            .contains_resource::<SpatialAudioDirectorResource>()
    );
    assert!(app.world().contains_resource::<GlobalVolume>());

    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn plugin_updates_spatial_pans_global_volume_and_commercial_fallback() {
    let mut app = build_headless_app();

    // Update master linear gain and verify GlobalVolume sync.
    app.world_mut()
        .resource_mut::<SpatialAudioDirectorResource>()
        .set_master_linear_volume(0.75);
    let _ = app
        .world_mut()
        .write_message(SetSpatialDistributionProfileCommand {
            profile: DistributionProfile::Commercial,
        });
    let _ = app.world_mut().write_message(RegisterSpatialCueCommand {
        cue: SpatialActorCue {
            cue_id: "cue.stelle.stage_left".to_owned(),
            speaker_id: "stelle".to_owned(),
            stage_zone: StageZone::StageLeft,
            position: Vec3::new(-3.0, 1.6, -2.5),
            end_position: None,
            non_diegetic: false,
            start_ms: 0,
            duration_ms: 500,
            fundamental_hz: 246.94,
            bus: SpatialCueBus::Voice,
            gain: 0.35,
        },
        spawn_entity: true,
        looping: false,
    });
    app.update();

    let gvol = app.world().resource::<GlobalVolume>();
    assert!((gvol.volume.to_linear() - 0.75).abs() < 1e-4);

    let res = app.world().resource::<SpatialAudioDirectorResource>();
    assert!(res.last_error.is_none());
    assert!(!res.cue_snapshots.is_empty());

    let mut query = app
        .world_mut()
        .query::<(&SpatialEmitterSettings, &PlaybackSettings)>();
    let entities: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(entities.len(), 1);
    let (emitter, settings) = entities[0];
    assert_eq!(emitter.cue_id, "cue.stelle.stage_left");
    assert!(emitter.spatial);
    assert!(settings.spatial);
    assert!(matches!(settings.mode, PlaybackMode::Despawn));
    assert_eq!(emitter.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(emitter.fallback_applied);
    let initial_gain = match settings.volume {
        Volume::Linear(v) => v,
        other => panic!("expected linear volume, got {other:?}"),
    };

    // Move listener far away -> attenuation gain decreases monotonically across ticks.
    let _ = app.world_mut().write_message(UpdateListenerPoseCommand {
        listener: ListenerPose {
            position: Vec3::new(12.0, 1.6, 10.0),
            ..ListenerPose::default()
        },
    });
    app.update();

    let mut query = app.world_mut().query::<&PlaybackSettings>();
    let updated_settings = query.single(app.world()).expect("single emitter");
    let updated_gain = match updated_settings.volume {
        Volume::Linear(v) => v,
        other => panic!("expected linear volume, got {other:?}"),
    };
    assert!(updated_gain < initial_gain);
}

#[test]
fn plugin_renders_spatial_mix_without_panics() {
    let mut app = build_headless_app();

    let _ = app
        .world_mut()
        .write_message(RenderSpatialMixCommand::default());
    app.update();

    let res = app.world().resource::<SpatialAudioDirectorResource>();
    assert!(res.last_error.is_none());
    let mix = res
        .last_rendered_mix
        .as_ref()
        .expect("mix rendered cleanly");
    assert_eq!(mix.metrics.nan_or_inf_samples, 0);
    assert_eq!(mix.metrics.stereo_clipped_samples, 0);
    assert!(mix.stereo_wav_bytes.starts_with(b"RIFF"));
    assert!(mix.fallback_count > 0);
}
