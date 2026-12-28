use ef_bevy_ecs_tabletop::{
    DEFAULT_SYNC_BATCH, ECS_TABLETOP_BOUNDS_KANI_HARNESS_COUNT, MAX_SYNC_BATCH,
    MAX_TABLETOP_ENTITY_CAP, MIN_SYNC_BATCH, MIN_TABLETOP_ENTITY_CAP, TabletopEntityPoolState,
    TabletopPoolBoundsError, clamp_entity_pool_cap_pure, clamp_sync_batch_pure,
    plan_batch_sync_pure, validate_sync_accounting_pure,
};

#[test]
fn entity_pool_capacity_and_spawn_despawn_guards() {
    assert_eq!(ECS_TABLETOP_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_entity_pool_cap_pure(0), MIN_TABLETOP_ENTITY_CAP);
    assert_eq!(
        clamp_entity_pool_cap_pure(u32::MAX),
        MAX_TABLETOP_ENTITY_CAP
    );

    let mut pool = TabletopEntityPoolState::new(2);
    assert_eq!(
        pool.despawn_one_checked(),
        Err(TabletopPoolBoundsError::EntityPoolUnderflow)
    );
    pool = pool.spawn_one_checked().expect("spawn 1");
    pool = pool.spawn_one_checked().expect("spawn 2");
    assert_eq!(
        pool.spawn_one_checked(),
        Err(TabletopPoolBoundsError::EntityPoolExhausted {
            active: 2,
            max_entities: 2,
        })
    );
    pool = pool.despawn_one_checked().expect("despawn 1");
    assert_eq!(pool.active, 1);
}

#[test]
fn batch_sync_clamps_and_conserves_dirty_entities() {
    assert_eq!(clamp_sync_batch_pure(0), MIN_SYNC_BATCH);
    assert_eq!(clamp_sync_batch_pure(u32::MAX), MAX_SYNC_BATCH);

    let plan = plan_batch_sync_pure(300, DEFAULT_SYNC_BATCH);
    assert!(plan.is_conserved());
    assert_eq!(plan.synced, DEFAULT_SYNC_BATCH);
    assert_eq!(plan.deferred, 300 - DEFAULT_SYNC_BATCH);
    assert_eq!(
        validate_sync_accounting_pure(300, plan.synced, plan.deferred),
        Ok(300)
    );
    assert_eq!(
        validate_sync_accounting_pure(300, 128, 171),
        Err(TabletopPoolBoundsError::SyncAccountingMismatch {
            sum: 299,
            dirty_total: 300,
        })
    );
}
