//! G146 E2E QA for `ef-bevy-ecs-tabletop` verifying headless `MinimalPlugins`
//! simulation, quaternion overflow sanitization, zero NaN/Inf transforms, and
//! deterministic `ecs_snapshot_digest` parity across twin runs.

#![forbid(unsafe_code)]

use bevy::math::Quat;
use bevy::transform::components::Transform;
use ef_bevy_ecs_tabletop::{
    CardEntity, CardZone, TabletopCardPhysics, TabletopCardSlot, TabletopTimeStep, TapState,
    build_headless_ecs_tabletop_app, ecs_snapshot_digest, spawn_tabletop_card,
};
use ef_mtg_rules::{ObjectId, PlayerId};

fn run_tabletop_ecs_scenario() -> u64 {
    let mut app = build_headless_ecs_tabletop_app();
    app.world_mut().resource_mut::<TabletopTimeStep>().dt_secs = 1.0 / 60.0;

    let mut commands = app.world_mut().commands();
    let e_a = spawn_tabletop_card(
        &mut commands,
        CardEntity {
            object_id: ObjectId(1),
            oracle_name: "Astral Vanguard".to_owned(),
            seat: PlayerId(0),
            zone: CardZone::Battlefield,
        },
        TabletopCardSlot::new(
            CardZone::Battlefield,
            PlayerId(0),
            0,
            bevy::math::Vec3::new(0.0, 0.0, 0.0),
        ),
        TapState::Untapped,
    );
    let e_b = spawn_tabletop_card(
        &mut commands,
        CardEntity {
            object_id: ObjectId(2),
            oracle_name: "Silvermane Sentinel".to_owned(),
            seat: PlayerId(1),
            zone: CardZone::Battlefield,
        },
        TabletopCardSlot::new(
            CardZone::Battlefield,
            PlayerId(1),
            0,
            bevy::math::Vec3::new(0.1, 0.0, 0.2),
        ),
        TapState::Tapped,
    );
    app.world_mut().flush();

    // Inject huge finite quaternion that previously overflowed length_squared().
    app.world_mut()
        .get_mut::<Transform>(e_a)
        .expect("transform")
        .rotation = Quat::from_xyzw(1.0e25, 0.0, 0.0, 0.0);
    app.world_mut()
        .get_mut::<TabletopCardPhysics>(e_b)
        .expect("physics")
        .target_rotation = Quat::from_xyzw(0.0, 1.0e25, 0.0, 0.0);

    for _ in 0..8 {
        app.update();
    }

    for ent in [e_a, e_b] {
        let tf = app.world().get::<Transform>(ent).expect("transform");
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_finite());
        assert!(tf.scale.is_finite());
    }

    ecs_snapshot_digest(app.world_mut())
}

#[test]
fn headless_ecs_tabletop_sanitizes_quaternions_and_matches_digest() {
    let d1 = run_tabletop_ecs_scenario();
    let d2 = run_tabletop_ecs_scenario();
    assert_eq!(d1, d2);
}
