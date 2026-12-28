//! G146 E2E QA for `ef-tabletop-3d` verifying headless `MinimalPlugins` card
//! slab physics, hand-fan layout finiteness, targeting arcs, and pulse stability.

#![forbid(unsafe_code)]

use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_mtg_tutorial::HighlightTarget;
use ef_tabletop_3d::{
    CardPoseState, TabletopCard, TutorialHighlightPulse, build_headless_tabletop_app,
    compute_hand_fan_transforms, sample_targeting_arc, spawn_card_slab,
};

#[test]
fn headless_tabletop_3d_handles_hand_fan_arcs_and_extreme_poses() {
    let mut app = build_headless_tabletop_app();
    let fan = compute_hand_fan_transforms(7, Vec3::new(0.0, 0.05, 0.5), 0.0);
    assert_eq!(fan.len(), 7);
    for tf in &fan {
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_finite());
    }

    let arc = sample_targeting_arc(
        Vec3::new(-0.4, 0.02, 0.5),
        Vec3::new(0.4, 0.02, -0.5),
        0.25,
        16,
    );
    assert!(!arc.is_empty());
    assert!(arc.iter().all(|p| p.is_finite()));

    let mut commands = app.world_mut().commands();
    let card = TabletopCard::new(
        ObjectId(42),
        PlayerId(0),
        ZoneKind::Hand,
        CardPoseState::InHandFan,
        fan[0].translation,
        fan[0].rotation,
    );
    let card_ent = spawn_card_slab(&mut commands, card, fan[0]);
    commands
        .entity(card_ent)
        .insert(TutorialHighlightPulse::new(HighlightTarget::StackRail));
    app.world_mut().flush();

    app.world_mut()
        .get_mut::<TabletopCard>(card_ent)
        .expect("card")
        .target_rotation = Quat::from_xyzw(1.0e25, 0.0, 0.0, 0.0);

    for _ in 0..10 {
        app.update();
    }

    let tf = app.world().get::<Transform>(card_ent).expect("transform");
    assert!(tf.translation.is_finite());
    assert!(tf.rotation.is_finite());
    assert!(tf.scale.is_finite());

    let pulse = app
        .world()
        .get::<TutorialHighlightPulse>(card_ent)
        .expect("pulse");
    assert!(pulse.phase_rad.is_finite());
    assert!(pulse.intensity.is_finite() && (0.0..=1.0).contains(&pulse.intensity));
}
