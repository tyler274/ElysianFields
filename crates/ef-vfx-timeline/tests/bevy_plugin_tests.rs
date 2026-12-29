#![cfg(feature = "bevy-plugin")]

use bevy::animation::AnimationPlayer;
use bevy::app::App;
use bevy::asset::Assets;
use bevy::pbr::StandardMaterial;
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, EnqueueChoreographyMessage,
    FlushActiveChoreographiesMessage, VfxRigAnimationDriver, VfxShaderPbrMaterials,
    VfxTimelineBevyPlugin, VfxTimelineConfig, VfxTimelineDirector,
};

#[test]
fn headless_app_runs_without_material_assets() {
    let mut app = App::new();
    app.add_plugins(VfxTimelineBevyPlugin);
    app.update();

    let director = app.world().resource::<VfxTimelineDirector>();
    assert!(director.active_players.is_empty());
    assert_eq!(director.completed_count, 0);
    assert!(director.last_error.is_none());
}

#[test]
fn enqueued_choreography_drives_animation_player_and_pbr_materials() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.insert_resource(VfxTimelineConfig {
        default_pace_mode: AnimationPaceMode::InstantTacticalSkip,
        fixed_step_ms: Some(16),
    });
    app.add_plugins(VfxTimelineBevyPlugin);

    let rig_entity = app
        .world_mut()
        .spawn((VfxRigAnimationDriver::new(42), AnimationPlayer::default()))
        .id();

    app.world_mut().write_message(EnqueueChoreographyMessage {
        kind: ChoreographyKind::CommanderSummon,
        object_id: 42,
        pace_mode: Some(AnimationPaceMode::InstantTacticalSkip),
    });
    app.update();

    let director = app.world().resource::<VfxTimelineDirector>();
    assert!(director.last_error.is_none());
    assert_eq!(director.completed_count, 1);
    assert!(director.emitted_keyframe_count >= 3);
    assert!(director.last_rig_clip.is_some());
    assert!(director.last_shader_id.is_some());

    let driver = app
        .world()
        .entity(rig_entity)
        .get::<VfxRigAnimationDriver>()
        .expect("rig driver component");
    assert!(driver.animation_player_attached);
    assert_ne!(driver.active_clip_name, "idle");

    let mats = app.world().resource::<VfxShaderPbrMaterials>();
    assert!(!mats.materials_by_shader.is_empty());
    assert!(mats.build_count >= 1);
}

#[test]
fn flush_message_completes_cinematic_timeline() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.insert_resource(VfxTimelineConfig {
        default_pace_mode: AnimationPaceMode::Cinematic,
        fixed_step_ms: Some(16),
    });
    app.add_plugins(VfxTimelineBevyPlugin);

    app.world_mut().write_message(EnqueueChoreographyMessage {
        kind: ChoreographyKind::PlaneswalkerUltimate,
        object_id: 9,
        pace_mode: Some(AnimationPaceMode::Cinematic),
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<VfxTimelineDirector>()
            .completed_count,
        0
    );

    app.world_mut()
        .write_message(FlushActiveChoreographiesMessage);
    app.update();
    assert_eq!(
        app.world()
            .resource::<VfxTimelineDirector>()
            .completed_count,
        1
    );
}
