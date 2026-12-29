#![cfg(feature = "bevy-plugin")]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::animation::AnimationPlayer;
use bevy::app::{App, FixedUpdate};
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;
use ef_combat_choreography_ux::{
    AttackTarget, CombatChoreographyBevyPlugin, CombatChoreographyResource, CombatClearEvent,
    CombatCreature, CombatCreatureEntity, CombatDeclareAttackEvent, CombatDeclareBlockEvent,
    CombatLungeKind, CombatLungeRig, CombatUxController, DefenderState, ViewportPoint,
};

fn build_fixture() -> CombatChoreographyResource {
    let mut controller = CombatUxController::new();
    let mut attacker = CombatCreature::new("atk-1", "Astral Dragon", 0, 5, 5);
    attacker.anchor_bps = ViewportPoint::new(4_000, 6_500);
    let mut blocker = CombatCreature::new("blk-1", "Belobog Shield", 1, 2, 6);
    blocker.anchor_bps = ViewportPoint::new(4_200, 3_500);
    controller.register_creature(attacker);
    controller.register_creature(blocker);
    controller.register_defender(DefenderState::new(1, 20, ViewportPoint::new(5_000, 1_000)));
    CombatChoreographyResource::from_controller(controller)
}

#[test]
fn combat_choreography_plugin_declares_attack_block_and_clears() {
    let mut app = App::new();
    app.insert_resource(build_fixture());
    app.add_plugins((MinimalPlugins, CombatChoreographyBevyPlugin));

    let atk_entity = app
        .world_mut()
        .spawn((
            CombatCreatureEntity {
                creature_id: "atk-1".to_owned(),
                base_x_mm: -100,
                base_z_mm: 500,
            },
            CombatLungeRig::default(),
            AnimationPlayer::default(),
            Transform::default(),
        ))
        .id();

    let blk_entity = app
        .world_mut()
        .spawn((
            CombatCreatureEntity {
                creature_id: "blk-1".to_owned(),
                base_x_mm: 100,
                base_z_mm: -500,
            },
            CombatLungeRig::default(),
            Transform::default(),
        ))
        .id();

    app.world_mut().write_message(CombatDeclareAttackEvent {
        attacker_id: "atk-1".to_owned(),
        target: AttackTarget::Player { seat: 1 },
    });
    app.update();

    {
        let combat = app.world().resource::<CombatChoreographyResource>();
        assert!(combat.errors.is_empty());
        assert_eq!(combat.arrows.len(), 1);
        let rig = app.world().get::<CombatLungeRig>(atk_entity).unwrap();
        assert_eq!(rig.kind, CombatLungeKind::AttackLunge);
        assert_eq!(rig.active_clip_name, "combat_attack_lunge");
    }

    app.world_mut().write_message(CombatDeclareBlockEvent {
        blocker_id: "blk-1".to_owned(),
        attacker_id: "atk-1".to_owned(),
    });
    app.update();

    {
        let combat = app.world().resource::<CombatChoreographyResource>();
        assert!(combat.errors.is_empty());
        assert_eq!(combat.arrows.len(), 2);
        let blk_rig = app.world().get::<CombatLungeRig>(blk_entity).unwrap();
        assert_eq!(blk_rig.kind, CombatLungeKind::BlockBrace);
    }

    app.world_mut()
        .resource_mut::<Time<Fixed>>()
        .advance_by(Duration::from_millis(160));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();

    let atk_rig = app.world().get::<CombatLungeRig>(atk_entity).unwrap();
    assert!(atk_rig.animation_player_attached);
    assert!(atk_rig.progress > 0.0);
    let tf = app.world().get::<Transform>(atk_entity).unwrap();
    assert!(tf.translation.y > 0.0);

    app.world_mut().write_message(CombatClearEvent);
    app.update();

    let combat = app.world().resource::<CombatChoreographyResource>();
    assert!(combat.arrows.is_empty());
    for kind in [
        CombatLungeKind::Idle,
        CombatLungeKind::AttackLunge,
        CombatLungeKind::BlockBrace,
        CombatLungeKind::HitRecoil,
    ] {
        assert!(kind.clip_name().is_ascii());
    }
}
