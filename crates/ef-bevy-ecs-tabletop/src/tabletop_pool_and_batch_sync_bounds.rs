//! Pure-integer entity-pool capacity clamping (`active <= max_entities`),
//! dirty-entity batch-size cap clamping (`<= MAX_SYNC_BATCH`), and exact
//! `synced + deferred == dirty_total` conservation for `ef-bevy-ecs-tabletop`.

/// Minimum allowed tabletop entity-pool capacity.
pub const MIN_TABLETOP_ENTITY_CAP: u32 = 1;

/// Maximum allowed tabletop entity-pool capacity.
pub const MAX_TABLETOP_ENTITY_CAP: u32 = 16_384;

/// Default tabletop entity-pool capacity.
pub const DEFAULT_TABLETOP_ENTITY_CAP: u32 = 2_048;

/// Minimum allowed dirty-entity batch sync cap.
pub const MIN_SYNC_BATCH: u32 = 1;

/// Maximum allowed dirty-entity batch sync cap.
pub const MAX_SYNC_BATCH: u32 = 512;

/// Default dirty-entity batch sync cap.
pub const DEFAULT_SYNC_BATCH: u32 = 128;

/// Number of unconditional Kani proof harnesses in this module.
pub const ECS_TABLETOP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded tabletop entity-pool or batch-sync checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabletopPoolBoundsError {
    /// Spawning another entity would exceed `max_entities`.
    EntityPoolExhausted {
        /// Current active entity count.
        active: u32,
        /// Effective clamped capacity.
        max_entities: u32,
    },
    /// Despawning when zero entities are active.
    EntityPoolUnderflow,
    /// Batch sync counts violated `synced + deferred == dirty_total`.
    SyncAccountingMismatch {
        /// Sum of `synced` and `deferred`.
        sum: u64,
        /// Expected dirty total.
        dirty_total: u32,
    },
}

/// Bounded entity-pool occupancy state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopEntityPoolState {
    /// Currently active tabletop entities (`<= max_entities`).
    pub active: u32,
    /// Clamped maximum concurrent entities (`1..=MAX_TABLETOP_ENTITY_CAP`).
    pub max_entities: u32,
}

impl TabletopEntityPoolState {
    /// Creates an empty pool with a clamped capacity.
    #[must_use]
    pub const fn new(raw_cap: u32) -> Self {
        Self {
            active: 0,
            max_entities: clamp_entity_pool_cap_pure(raw_cap),
        }
    }

    /// Reserves one entity slot, failing closed when `active >= eff_cap`.
    ///
    /// # Errors
    ///
    /// Returns [`TabletopPoolBoundsError::EntityPoolExhausted`] when full.
    pub const fn spawn_one_checked(self) -> Result<Self, TabletopPoolBoundsError> {
        let eff_cap = clamp_entity_pool_cap_pure(self.max_entities);
        if self.active >= eff_cap {
            return Err(TabletopPoolBoundsError::EntityPoolExhausted {
                active: self.active,
                max_entities: eff_cap,
            });
        }
        Ok(Self {
            active: self.active + 1,
            max_entities: eff_cap,
        })
    }

    /// Releases one entity slot, failing closed when `active == 0`.
    ///
    /// # Errors
    ///
    /// Returns [`TabletopPoolBoundsError::EntityPoolUnderflow`] when empty.
    pub const fn despawn_one_checked(self) -> Result<Self, TabletopPoolBoundsError> {
        let eff_cap = clamp_entity_pool_cap_pure(self.max_entities);
        if self.active == 0 {
            return Err(TabletopPoolBoundsError::EntityPoolUnderflow);
        }
        Ok(Self {
            active: self.active - 1,
            max_entities: eff_cap,
        })
    }
}

/// Conserved partition of dirty entities for a single sync tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchSyncResult {
    /// Total dirty entities queued at the start of the tick.
    pub dirty_total: u32,
    /// Entities synced this tick (`<= batch_cap`).
    pub synced: u32,
    /// Entities deferred to subsequent ticks.
    pub deferred: u32,
    /// Effective clamped batch cap used for partitioning.
    pub batch_cap: u32,
}

impl BatchSyncResult {
    /// Returns `true` when `synced + deferred == dirty_total` and
    /// `synced <= batch_cap`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        (self.synced as u64) + (self.deferred as u64) == (self.dirty_total as u64)
            && self.synced <= self.batch_cap
    }
}

/// Clamps entity-pool capacity into
/// `[MIN_TABLETOP_ENTITY_CAP, MAX_TABLETOP_ENTITY_CAP]`.
#[must_use]
pub const fn clamp_entity_pool_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap < MIN_TABLETOP_ENTITY_CAP {
        MIN_TABLETOP_ENTITY_CAP
    } else if raw_cap > MAX_TABLETOP_ENTITY_CAP {
        MAX_TABLETOP_ENTITY_CAP
    } else {
        raw_cap
    }
}

/// Clamps dirty-entity batch size into `[MIN_SYNC_BATCH, MAX_SYNC_BATCH]`.
#[must_use]
pub const fn clamp_sync_batch_pure(raw_batch: u32) -> u32 {
    if raw_batch < MIN_SYNC_BATCH {
        MIN_SYNC_BATCH
    } else if raw_batch > MAX_SYNC_BATCH {
        MAX_SYNC_BATCH
    } else {
        raw_batch
    }
}

/// Partitions `dirty_total` entities into `synced <= eff_cap` and `deferred`,
/// conserving `synced + deferred == dirty_total`.
#[must_use]
pub const fn plan_batch_sync_pure(dirty_total: u32, raw_batch_cap: u32) -> BatchSyncResult {
    let eff_cap = clamp_sync_batch_pure(raw_batch_cap);
    let synced = if dirty_total > eff_cap {
        eff_cap
    } else {
        dirty_total
    };
    let deferred = dirty_total - synced;
    BatchSyncResult {
        dirty_total,
        synced,
        deferred,
        batch_cap: eff_cap,
    }
}

/// Validates exact sync conservation `synced + deferred == dirty_total`.
///
/// # Errors
///
/// Returns [`TabletopPoolBoundsError::SyncAccountingMismatch`] when counts fail
/// to reconcile.
pub const fn validate_sync_accounting_pure(
    dirty_total: u32,
    synced: u32,
    deferred: u32,
) -> Result<u32, TabletopPoolBoundsError> {
    let sum = (synced as u64) + (deferred as u64);
    if sum == (dirty_total as u64) {
        Ok(dirty_total)
    } else {
        Err(TabletopPoolBoundsError::SyncAccountingMismatch { sum, dirty_total })
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_entity_pool_capacity_and_spawn_despawn_bounds() {
        let raw_cap: u32 = kani::any();
        let active: u32 = kani::any();
        let eff_cap = clamp_entity_pool_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_TABLETOP_ENTITY_CAP);
        assert!(eff_cap <= MAX_TABLETOP_ENTITY_CAP);
        assert_eq!(clamp_entity_pool_cap_pure(eff_cap), eff_cap);

        let pool = TabletopEntityPoolState {
            active,
            max_entities: raw_cap,
        };
        match pool.spawn_one_checked() {
            Ok(next) => {
                assert!(active < eff_cap);
                assert_eq!(next.active, active + 1);
                assert!(next.active <= eff_cap);
                assert_eq!(next.max_entities, eff_cap);
            }
            Err(TabletopPoolBoundsError::EntityPoolExhausted {
                active: err_active,
                max_entities,
            }) => {
                assert_eq!(err_active, active);
                assert_eq!(max_entities, eff_cap);
                assert!(active >= eff_cap);
            }
            Err(_) => unreachable!(),
        }

        match pool.despawn_one_checked() {
            Ok(next) => {
                assert!(active > 0);
                assert_eq!(next.active + 1, active);
                assert_eq!(next.max_entities, eff_cap);
            }
            Err(TabletopPoolBoundsError::EntityPoolUnderflow) => assert_eq!(active, 0),
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_batch_sync_cap_and_exact_conservation() {
        let dirty_total: u32 = kani::any();
        let raw_batch_cap: u32 = kani::any();
        let eff_cap = clamp_sync_batch_pure(raw_batch_cap);
        assert!(eff_cap >= MIN_SYNC_BATCH);
        assert!(eff_cap <= MAX_SYNC_BATCH);
        assert_eq!(clamp_sync_batch_pure(eff_cap), eff_cap);

        let plan = plan_batch_sync_pure(dirty_total, raw_batch_cap);
        assert!(plan.is_conserved());
        assert_eq!(plan.dirty_total, dirty_total);
        assert_eq!(plan.batch_cap, eff_cap);
        assert!(plan.synced <= eff_cap);
        assert_eq!(
            validate_sync_accounting_pure(plan.dirty_total, plan.synced, plan.deferred),
            Ok(dirty_total)
        );
    }
}
