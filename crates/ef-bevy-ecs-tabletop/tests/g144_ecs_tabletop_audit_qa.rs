//! G144 audit QA tests for `ef-bevy-ecs-tabletop` covering stale non-finite
//! targeting-arc sanitization, NaN rotation repair on zero/NaN dt ticks, and
//! pool/batch-sync conservation invariants.

#![forbid(unsafe_code)]

use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use ef_bevy_ecs_tabletop::{
    CardEntity, CardZone, MAX_ARC_SAMPLES, TabletopCardPhysics, TabletopCardSlot,
    TabletopEntityPoolState, TabletopTimeStep, TapState, TargetingArcEntity, TargetingArcSamples,
    build_headless_ecs_tabletop_app, plan_batch_sync_pure, spawn_tabletop_card,
    validate_sync_accounting_pure,
};
use ef_mtg_rules::{ObjectId, PlayerId};

#[test]
fn ecs_sync_sanitizes_stale_arc_endpoints_and_nan_card_rotation() {
    let mut app = build_headless_ecs_tabletop_app();
    let world = app.world_mut();

    let card_entity = spawn_tabletop_card(
        &mut world.commands(),
        CardEntity::new(ObjectId(1), "Test Card", PlayerId(0), CardZone::Battlefield),
        TabletopCardSlot::new(CardZone::Battlefield, PlayerId(0), 0, Vec3::ZERO),
        TapState::Untapped,
    );
    world.flush();

    // Inject non-finite transform rotation and trigger a NaN dt tick.
    world
        .get_mut::<Transform>(card_entity)
        .expect("transform")
        .rotation = Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0);
    world.resource_mut::<TabletopTimeStep>().dt_secs = f32::NAN;

    // Spawn an orphan targeting arc with poisoned fields directly on the component.
    let orphan_src = world.spawn_empty().id();
    let arc_entity = world
        .spawn(TargetingArcEntity {
            source: orphan_src,
            target: None,
            start: Vec3::new(f32::NAN, 0.0, 0.0),
            end: Vec3::new(0.0, f32::INFINITY, 0.0),
            apex_height: f32::NAN,
            sample_count: MAX_ARC_SAMPLES + 50,
            color_hint: [1.0, 1.0, 1.0, 1.0],
        })
        .id();

    app.update();

    let rot = app
        .world()
        .get::<Transform>(card_entity)
        .expect("transform")
        .rotation;
    assert!(rot.is_finite());
    assert!((rot.length() - 1.0).abs() < 1.0e-5);

    let arc = app
        .world()
        .get::<TargetingArcEntity>(arc_entity)
        .expect("arc");
    assert_eq!(arc.start, Vec3::ZERO);
    assert_eq!(arc.end, Vec3::ZERO);
    assert_eq!(arc.apex_height, 0.0);
    assert_eq!(arc.sample_count, MAX_ARC_SAMPLES);

    let samples = app.world().resource::<TargetingArcSamples>();
    let sampled = samples.arcs.get(&orphan_src).expect("sampled arc");
    assert_eq!(sampled.points.len(), MAX_ARC_SAMPLES);
    assert!(sampled.points.iter().all(|p| p.is_finite()));

    let mut phys = TabletopCardPhysics::new(f32::NAN);
    phys.spring_stiffness = -10.0;
    phys.spring_damping = f32::INFINITY;
    phys.step(f32::INFINITY);
    assert!(phys.current_height.is_finite() && phys.vertical_velocity.is_finite());
}

#[test]
fn pool_capacity_and_batch_sync_conservation_hold_at_extremes() {
    let mut pool = TabletopEntityPoolState::new(1);
    pool = pool.spawn_one_checked().expect("first spawn fits");
    assert!(pool.spawn_one_checked().is_err());
    pool = pool.despawn_one_checked().expect("despawn ok");
    assert!(pool.despawn_one_checked().is_err());

    let plan = plan_batch_sync_pure(u32::MAX, u32::MAX);
    assert!(plan.is_conserved());
    assert!(validate_sync_accounting_pure(plan.dirty_total, plan.synced, plan.deferred).is_ok());
}
