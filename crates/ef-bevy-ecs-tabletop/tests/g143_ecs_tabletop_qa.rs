//! Regression QA suite for `ef-bevy-ecs-tabletop` covering entity-pool scaling
//! bounds, batch-sync conservation, cubic Bezier arc clamping, and deterministic
//! headless ECS snapshot digests.

#![forbid(unsafe_code)]

use bevy::math::Vec3;
use ef_bevy_ecs_tabletop::{
    DEFAULT_ARC_APEX, MAX_ARC_SAMPLES, MAX_SYNC_BATCH, MAX_TABLETOP_ENTITY_CAP, MIN_SYNC_BATCH,
    MIN_TABLETOP_ENTITY_CAP, TabletopEntityPoolState, TabletopPoolBoundsError,
    build_headless_ecs_tabletop_app, clamp_entity_pool_cap_pure, clamp_sync_batch_pure,
    ecs_snapshot_digest, plan_batch_sync_pure, sample_cubic_bezier_arc,
    validate_sync_accounting_pure,
};

#[test]
fn ecs_pool_capacity_spawn_despawn_and_batch_sync_conservation() {
    assert_eq!(clamp_entity_pool_cap_pure(0), MIN_TABLETOP_ENTITY_CAP);
    assert_eq!(
        clamp_entity_pool_cap_pure(u32::MAX),
        MAX_TABLETOP_ENTITY_CAP
    );
    assert_eq!(clamp_sync_batch_pure(0), MIN_SYNC_BATCH);
    assert_eq!(clamp_sync_batch_pure(u32::MAX), MAX_SYNC_BATCH);

    let mut pool = TabletopEntityPoolState::new(0);
    assert_eq!(pool.max_entities, MIN_TABLETOP_ENTITY_CAP);
    assert_eq!(
        pool.despawn_one_checked(),
        Err(TabletopPoolBoundsError::EntityPoolUnderflow)
    );
    pool = pool.spawn_one_checked().expect("single slot available");
    assert_eq!(
        pool.spawn_one_checked(),
        Err(TabletopPoolBoundsError::EntityPoolExhausted {
            active: 1,
            max_entities: 1,
        })
    );
    pool = pool.despawn_one_checked().expect("despawn restores empty");
    assert_eq!(pool.active, 0);

    let extreme = plan_batch_sync_pure(u32::MAX, u32::MAX);
    assert!(extreme.is_conserved());
    assert_eq!(extreme.synced, MAX_SYNC_BATCH);
    assert_eq!(extreme.deferred, u32::MAX - MAX_SYNC_BATCH);
    assert_eq!(
        validate_sync_accounting_pure(extreme.dirty_total, extreme.synced, extreme.deferred),
        Ok(u32::MAX)
    );
    assert!(matches!(
        validate_sync_accounting_pure(10, u32::MAX, 1),
        Err(TabletopPoolBoundsError::SyncAccountingMismatch { .. })
    ));
}

#[test]
fn ecs_tabletop_arc_sampling_and_snapshot_determinism() {
    let start = Vec3::new(-1.0, 0.2, 0.5);
    let end = Vec3::new(1.5, 0.4, -0.8);

    let zero_req = sample_cubic_bezier_arc(start, end, DEFAULT_ARC_APEX, 0);
    assert!(zero_req.is_empty());

    let one_req = sample_cubic_bezier_arc(start, end, DEFAULT_ARC_APEX, 1);
    assert_eq!(one_req.len(), 1);
    assert!(one_req.iter().all(|p| p.is_finite()));

    let huge_req = sample_cubic_bezier_arc(start, end, DEFAULT_ARC_APEX, usize::MAX);
    assert!(huge_req.len() <= MAX_ARC_SAMPLES + 1);
    assert!(huge_req.iter().all(|p| p.is_finite()));

    let mut app_a = build_headless_ecs_tabletop_app();
    let mut app_b = build_headless_ecs_tabletop_app();
    app_a.update();
    app_b.update();

    assert_eq!(
        ecs_snapshot_digest(app_a.world_mut()),
        ecs_snapshot_digest(app_b.world_mut())
    );
}
