#![cfg(feature = "bevy-plugin")]

use bevy::animation::AnimationPlayer;
use bevy::app::App;
use bevy::transform::components::Transform;
use ef_rig_anim::HumanoidBone;
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use ef_vrm_summon_rig_bridge::{
    RegisterVrmSummonBindingMessage, SpawnVrmSummonPlanMessage, StageSlot, SummonCardAnchor,
    VrmSummonEntityComponent, VrmSummonMaterialTableResource, VrmSummonRigBevyPlugin,
    VrmSummonRigRegistry, build_default_summon_binding, compute_spawn_transform,
    default_vrm_gltf_scene_label,
};

#[test]
fn plugin_validates_binding_and_syncs_gltf_and_animation_player() {
    let mut app = App::new();
    app.add_plugins(VrmSummonRigBevyPlugin);

    let anchor = SummonCardAnchor {
        object_id: 101,
        position: [1.2, 0.0, 0.4],
        yaw_rad: 0.25,
        requested_scale: 1.0,
    };
    let mut binding = build_default_summon_binding("stelle", "Stelle", 101, StageSlot::Center, 1.0)
        .expect("default summon binding");
    binding.spawn_transform = compute_spawn_transform(&anchor).expect("spawn transform");
    assert!(
        binding
            .skeleton
            .bones
            .iter()
            .any(|b| b.slot == HumanoidBone::Hips)
    );

    let entity = app
        .world_mut()
        .spawn((
            VrmSummonEntityComponent::from_binding(&binding),
            Transform::default(),
            AnimationPlayer::default(),
        ))
        .id();

    app.world_mut()
        .write_message(RegisterVrmSummonBindingMessage(binding));
    app.world_mut().write_message(SpawnVrmSummonPlanMessage {
        actor_id: "stelle".to_string(),
        object_id: 101,
        primary_slot: StageSlot::Center,
        choreography_kind: ChoreographyKind::CommanderSummon,
        pace_mode: AnimationPaceMode::InstantTacticalSkip,
    });
    app.update();

    let mats = app.world().resource::<VrmSummonMaterialTableResource>();
    assert!(mats.last_error.is_none());
    assert!(!mats.table.hosiery_entries.is_empty());
    assert!(!mats.table.card_foil_entries.is_empty());

    let registry = app.world().resource::<VrmSummonRigRegistry>();
    assert!(registry.last_error.is_none());
    assert!(registry.bindings.contains_key("stelle"));
    assert!(registry.emitted_events >= 1);

    let comp = app
        .world()
        .entity(entity)
        .get::<VrmSummonEntityComponent>()
        .expect("vrm summon entity");
    assert!(comp.animation_player_attached);
    assert_eq!(comp.gltf_scene_label, default_vrm_gltf_scene_label());
    assert!(comp.active_beat.is_some());
    assert!(comp.spring_chain_count >= 1);
    assert!(comp.capsule_count >= 1);

    let tf = app
        .world()
        .entity(entity)
        .get::<Transform>()
        .expect("transform");
    assert!((tf.translation.x - 1.2).abs() < 1.0e-4);
}
