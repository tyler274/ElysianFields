#![cfg(feature = "bevy-plugin")]

use bevy::animation::AnimationPlayer;
use bevy::app::App;
use bevy::transform::components::Transform;
use ef_rig_anim::{
    HumanoidBoneSnapshot, HumanoidRigComponent, HumanoidSkeleton, RetargetConfig,
    RetargetRigClipMessage, RigAnimBevyPlugin, RigAnimRegistry, TriggerRigGestureMessage,
    build_stage3d_beat_clip, default_gltf_scene_label,
};

#[test]
fn plugin_evaluates_humanoid_rig_and_binds_gltf_and_animation_player() {
    let mut app = App::new();
    app.add_plugins(RigAnimBevyPlugin);

    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(1.68);
    let entity = app
        .world_mut()
        .spawn((
            HumanoidRigComponent::new("stelle", skeleton),
            Transform::default(),
            HumanoidBoneSnapshot::default(),
            AnimationPlayer::default(),
        ))
        .id();

    app.update();

    let rig = app
        .world()
        .entity(entity)
        .get::<HumanoidRigComponent>()
        .expect("rig component");
    assert!(rig.animation_player_attached);
    assert_eq!(rig.gltf_scene_label, default_gltf_scene_label());
    assert!(rig.time_secs > 0.0);
    assert!(!rig.last_pose.poses.is_empty());

    let snapshot = app
        .world()
        .entity(entity)
        .get::<HumanoidBoneSnapshot>()
        .expect("bone snapshot");
    assert_eq!(snapshot.bone_count, 19);
    assert!(snapshot.total_height > 1.0);

    let registry = app.world().resource::<RigAnimRegistry>();
    assert_eq!(registry.evaluated_frames, 1);
    assert!(registry.last_error.is_none());
}

#[test]
fn gesture_and_retarget_messages_update_registry_and_active_clip() {
    let mut app = App::new();
    app.add_plugins(RigAnimBevyPlugin);

    let source = HumanoidSkeleton::standard_vrm_skeleton(1.60);
    let target = HumanoidSkeleton::standard_vrm_skeleton(1.85);
    let entity = app
        .world_mut()
        .spawn(HumanoidRigComponent::new("dan_heng", source.clone()))
        .id();

    let base_clip = build_stage3d_beat_clip("wave");
    app.world_mut().write_message(RetargetRigClipMessage {
        clip: base_clip,
        source_skeleton: source,
        target_skeleton: target,
        config: RetargetConfig {
            extract_root_motion: true,
            clamp_floor_y: true,
        },
    });
    app.world_mut().write_message(TriggerRigGestureMessage {
        actor_id: "dan_heng".to_string(),
        gesture: "point".to_string(),
    });
    app.update();

    let registry = app.world().resource::<RigAnimRegistry>();
    assert!(registry.last_error.is_none());
    assert!(registry.clips.len() >= 3);

    let rig = app
        .world()
        .entity(entity)
        .get::<HumanoidRigComponent>()
        .expect("rig component");
    assert!(rig.active_clip_name.contains("point"));
    assert!(!rig.animation_player_attached);
}
