//! Ping-pong double SoA buffer compaction and explicit GPU `sync` reconciliation barriers.
//!
//! Compacts logically deleted rows from `active_read` into `active_write` while preserving the
//! deterministic relative order of all surviving entities and updating the dense entity index
//! without host read-back. Retired entity IDs wait in a device-side pending queue until an
//! explicit `sync_barrier` reconciles them back into the free-list.

use serde::{Deserialize, Serialize};

use crate::SwarmError;
use crate::soa_tables::{
    ARCHETYPE_COUNT, ArchetypeKind, DenseEntityIndex, EntityId, SoaTable, SpawnParams,
    StepTableMetrics, SwarmRowSnapshot,
};

/// Selects which bank of a ping-pong SoA pair currently plays the read or write role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BankSelector {
    /// Primary buffer bank (index 0).
    BankA = 0,
    /// Secondary buffer bank (index 1).
    BankB = 1,
}

impl BankSelector {
    /// Dense bank index (`0` or `1`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::BankA => 0,
            Self::BankB => 1,
        }
    }

    /// Return the opposite bank selector for ping-pong swapping.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::BankA => Self::BankB,
            Self::BankB => Self::BankA,
        }
    }
}

/// Deterministic summary produced by one ping-pong compaction pass on an archetype bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionSummary {
    /// Compacted archetype table.
    pub archetype: ArchetypeKind,
    /// `live_count` on `active_read` before compaction.
    pub read_count_before: u32,
    /// Dense surviving row count written into `active_write` (now `active_read`).
    pub write_count_after: u32,
    /// Logically deleted rows dropped during compaction and queued for `sync`.
    pub reclaimed_count: u32,
    /// Bank holding live compacted rows after the swap.
    pub active_read_bank: BankSelector,
    /// Bank staged as the scratch write target for the next compaction pass.
    pub active_write_bank: BankSelector,
    /// FNV-1a 64-bit digest over surviving entity IDs and counts.
    pub compaction_digest: u64,
}

/// Report emitted by an explicit GPU `sync` reconciliation barrier pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncBarrierReport {
    /// Monotonic barrier epoch counter.
    pub sync_epoch: u64,
    /// Total live entities reconciled across all 4 archetype banks.
    pub reconciled_entities: u32,
    /// Retired entity slots returned to the dense index free-list during this barrier.
    pub reclaimed_entities: u32,
    /// Live counts per archetype `[TokenSwarm, VfxAuraParticle, FoilBurstShard, StrandProxy]`.
    pub active_tables: [u32; ARCHETYPE_COUNT],
    /// Deterministic FNV-1a 64-bit barrier digest.
    pub digest: u64,
}

/// Double-buffered ping-pong SoA storage for a single archetype table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingPongArchetypeBank {
    archetype: ArchetypeKind,
    banks: [SoaTable; 2],
    active_read: BankSelector,
    active_write: BankSelector,
    pending_reclaim_entities: Vec<u32>,
    last_compaction: Option<CompactionSummary>,
}

impl PingPongArchetypeBank {
    /// Allocate both `BankA` and `BankB` with identical fixed `capacity`.
    pub fn new(archetype: ArchetypeKind, capacity: u32) -> Result<Self, SwarmError> {
        let bank_a = SoaTable::new(archetype, capacity)?;
        let bank_b = SoaTable::new(archetype, capacity)?;
        Ok(Self {
            archetype,
            banks: [bank_a, bank_b],
            active_read: BankSelector::BankA,
            active_write: BankSelector::BankB,
            pending_reclaim_entities: Vec::new(),
            last_compaction: None,
        })
    }

    /// Owning archetype identifier.
    #[must_use]
    pub const fn archetype(&self) -> ArchetypeKind {
        self.archetype
    }

    /// Selector naming the bank currently serving reads and simulation steps.
    #[must_use]
    pub const fn active_read(&self) -> BankSelector {
        self.active_read
    }

    /// Selector naming the bank receiving the next compaction output.
    #[must_use]
    pub const fn active_write(&self) -> BankSelector {
        self.active_write
    }

    /// Immutable reference to the active read SoA table.
    #[must_use]
    pub fn read_table(&self) -> &SoaTable {
        &self.banks[self.active_read.index()]
    }

    /// Mutable reference to the active read SoA table.
    pub fn read_table_mut(&mut self) -> &mut SoaTable {
        &mut self.banks[self.active_read.index()]
    }

    /// Immutable reference to the staging write SoA table.
    #[must_use]
    pub fn write_table(&self) -> &SoaTable {
        &self.banks[self.active_write.index()]
    }

    /// Number of retired entity IDs awaiting the next explicit `sync` barrier.
    #[must_use]
    pub fn pending_reclaim_count(&self) -> u32 {
        self.pending_reclaim_entities.len() as u32
    }

    /// Last compaction summary recorded for this bank, if any.
    #[must_use]
    pub const fn last_compaction(&self) -> Option<CompactionSummary> {
        self.last_compaction
    }

    /// Combined byte footprint of both ping-pong banks.
    pub fn byte_footprint(&self) -> Result<u64, SwarmError> {
        let single = self.banks[0].byte_footprint()?;
        single.checked_mul(2).ok_or(SwarmError::ArithmeticOverflow {
            context: "ping-pong double buffer byte footprint",
        })
    }

    /// Compact surviving rows from `active_read` into `active_write`, preserving relative order,
    /// updating `index` in place, and swapping the read/write bank selectors.
    pub fn compact_and_swap(
        &mut self,
        index: &mut DenseEntityIndex,
    ) -> Result<CompactionSummary, SwarmError> {
        let read_idx = self.active_read.index();
        let write_idx = self.active_write.index();
        let (read_table, write_table) = if read_idx < write_idx {
            let (left, right) = self.banks.split_at_mut(write_idx);
            (&left[read_idx], &mut right[0])
        } else {
            let (left, right) = self.banks.split_at_mut(read_idx);
            (&right[0], &mut left[write_idx])
        };

        let read_count_before = read_table.live_count();
        write_table.reset_write_cursor();

        let mut reclaimed_count = 0_u32;
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        mix_hash(&mut hash, &[self.archetype.index() as u8]);
        mix_hash(&mut hash, &read_count_before.to_le_bytes());

        for src_row in 0..(read_count_before as usize) {
            let entity_index = read_table.entity_id[src_row];
            if read_table.alive_flag[src_row] != 0 {
                let dst_row = write_table.copy_row_from(read_table, src_row)?;
                index.update_row_checked(entity_index, self.archetype, dst_row)?;
                mix_hash(&mut hash, &entity_index.to_le_bytes());
                mix_hash(&mut hash, &dst_row.to_le_bytes());
            } else {
                index.clear_after_compaction(entity_index)?;
                self.pending_reclaim_entities.push(entity_index);
                reclaimed_count = reclaimed_count.saturating_add(1);
            }
        }

        let write_count_after = write_table.live_count();
        mix_hash(&mut hash, &write_count_after.to_le_bytes());
        mix_hash(&mut hash, &reclaimed_count.to_le_bytes());

        self.active_read = self.active_read.other();
        self.active_write = self.active_write.other();

        let summary = CompactionSummary {
            archetype: self.archetype,
            read_count_before,
            write_count_after,
            reclaimed_count,
            active_read_bank: self.active_read,
            active_write_bank: self.active_write,
            compaction_digest: hash,
        };
        self.last_compaction = Some(summary);
        Ok(summary)
    }

    /// Drain all retired entity indices back into `index`'s free-list during `sync`.
    pub(crate) fn flush_pending_reclaims(
        &mut self,
        index: &mut DenseEntityIndex,
    ) -> Result<u32, SwarmError> {
        let mut flushed = 0_u32;
        for entity_index in self.pending_reclaim_entities.drain(..) {
            index.reclaim_dead_checked(entity_index)?;
            flushed = flushed.saturating_add(1);
        }
        Ok(flushed)
    }
}

/// Complete 4-archetype GPU-resident sub-ECS coordinator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuSubEcs {
    banks: [PingPongArchetypeBank; ARCHETYPE_COUNT],
    entity_index: DenseEntityIndex,
    sync_epoch: u64,
    frame_index: u64,
    total_spawns: u64,
    total_logical_deletes: u64,
    total_reclaimed: u64,
}

impl GpuSubEcs {
    /// Construct a fixed-budget sub-ECS with explicit per-archetype capacities and entity cap.
    pub fn new(capacities: [u32; ARCHETYPE_COUNT], max_entities: u32) -> Result<Self, SwarmError> {
        let banks = [
            PingPongArchetypeBank::new(ArchetypeKind::TokenSwarm, capacities[0])?,
            PingPongArchetypeBank::new(ArchetypeKind::VfxAuraParticle, capacities[1])?,
            PingPongArchetypeBank::new(ArchetypeKind::FoilBurstShard, capacities[2])?,
            PingPongArchetypeBank::new(ArchetypeKind::StrandProxy, capacities[3])?,
        ];
        let entity_index = DenseEntityIndex::new(max_entities)?;
        Ok(Self {
            banks,
            entity_index,
            sync_epoch: 0,
            frame_index: 0,
            total_spawns: 0,
            total_logical_deletes: 0,
            total_reclaimed: 0,
        })
    }

    /// Current sync barrier epoch.
    #[must_use]
    pub const fn sync_epoch(&self) -> u64 {
        self.sync_epoch
    }

    /// Current simulation frame counter.
    #[must_use]
    pub const fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Total successful spawns recorded since creation.
    #[must_use]
    pub const fn total_spawns(&self) -> u64 {
        self.total_spawns
    }

    /// Total explicit logical deletions recorded since creation.
    #[must_use]
    pub const fn total_logical_deletes(&self) -> u64 {
        self.total_logical_deletes
    }

    /// Total retired slots reclaimed across explicit `sync` barriers.
    #[must_use]
    pub const fn total_reclaimed(&self) -> u64 {
        self.total_reclaimed
    }

    /// Immutable access to one archetype's ping-pong bank.
    #[must_use]
    pub fn bank(&self, archetype: ArchetypeKind) -> &PingPongArchetypeBank {
        &self.banks[archetype.index()]
    }

    /// Immutable access to the dense entity indirection table.
    #[must_use]
    pub const fn entity_index(&self) -> &DenseEntityIndex {
        &self.entity_index
    }

    /// Live row count array matching [`ArchetypeKind::ALL`] order.
    #[must_use]
    pub fn live_counts(&self) -> [u32; ARCHETYPE_COUNT] {
        [
            self.banks[0].read_table().live_count(),
            self.banks[1].read_table().live_count(),
            self.banks[2].read_table().live_count(),
            self.banks[3].read_table().live_count(),
        ]
    }

    /// Sum of live counts across all 4 archetype banks.
    #[must_use]
    pub fn total_live_entities(&self) -> u32 {
        self.live_counts()
            .into_iter()
            .fold(0_u32, u32::saturating_add)
    }

    /// Combined byte footprint of all 4 ping-pong double-buffered SoA banks.
    pub fn total_soa_bytes(&self) -> Result<u64, SwarmError> {
        let mut sum = 0_u64;
        for bank in &self.banks {
            sum =
                sum.checked_add(bank.byte_footprint()?)
                    .ok_or(SwarmError::ArithmeticOverflow {
                        context: "sub-ECS total SoA byte footprint",
                    })?;
        }
        Ok(sum)
    }

    /// Spawn a new entity into `archetype` with checked capacity and dense index allocation.
    pub fn spawn(
        &mut self,
        archetype: ArchetypeKind,
        params: SpawnParams,
    ) -> Result<EntityId, SwarmError> {
        let bank = &mut self.banks[archetype.index()];
        let row = bank.read_table().live_count();
        let entity = self.entity_index.allocate(archetype, row)?;
        if let Err(err) = bank.read_table_mut().push_checked(entity.index, params) {
            // Roll back dense index slot cleanly on table capacity failure.
            let _ = self.entity_index.clear_after_compaction(entity.index);
            let _ = self.entity_index.reclaim_dead_checked(entity.index);
            return Err(err);
        }
        self.total_spawns = self.total_spawns.saturating_add(1);
        Ok(entity)
    }

    /// Mark an entity logically deleted without shifting rows or triggering host read-back.
    pub fn delete_logical(&mut self, entity: EntityId) -> Result<(), SwarmError> {
        let (archetype, row) = self.entity_index.mark_dead_checked(entity)?;
        let _ = self.banks[archetype.index()]
            .read_table_mut()
            .mark_dead_checked(row)?;
        self.total_logical_deletes = self.total_logical_deletes.saturating_add(1);
        Ok(())
    }

    /// Checked lookup returning a snapshot of the entity's current SoA row.
    pub fn lookup(&self, entity: EntityId) -> Result<SwarmRowSnapshot, SwarmError> {
        let (archetype, row) = self.entity_index.lookup(entity)?;
        self.banks[archetype.index()].read_table().get_row(row)
    }

    /// Execute one simulation step across all 4 active read SoA banks.
    pub fn step_frame(
        &mut self,
        dt_secs: f32,
        gravity_y: f32,
        bounds_radius: f32,
    ) -> Result<[StepTableMetrics; ARCHETYPE_COUNT], SwarmError> {
        let m0 = self.banks[0]
            .read_table_mut()
            .step_all(dt_secs, gravity_y, bounds_radius)?;
        let m1 = self.banks[1]
            .read_table_mut()
            .step_all(dt_secs, gravity_y, bounds_radius)?;
        let m2 = self.banks[2]
            .read_table_mut()
            .step_all(dt_secs, gravity_y, bounds_radius)?;
        let m3 = self.banks[3]
            .read_table_mut()
            .step_all(dt_secs, gravity_y, bounds_radius)?;
        self.frame_index = self.frame_index.saturating_add(1);
        Ok([m0, m1, m2, m3])
    }

    /// Run ping-pong compaction across all 4 archetype banks and swap read/write roles.
    pub fn compact_all(&mut self) -> Result<[CompactionSummary; ARCHETYPE_COUNT], SwarmError> {
        let c0 = self.banks[0].compact_and_swap(&mut self.entity_index)?;
        let c1 = self.banks[1].compact_and_swap(&mut self.entity_index)?;
        let c2 = self.banks[2].compact_and_swap(&mut self.entity_index)?;
        let c3 = self.banks[3].compact_and_swap(&mut self.entity_index)?;
        Ok([c0, c1, c2, c3])
    }

    /// Explicit GPU `sync` reconciliation barrier: returns retired entity slots to the free-list,
    /// bumps `sync_epoch`, and validates every table and dense index invariant.
    pub fn sync_barrier(&mut self) -> Result<SyncBarrierReport, SwarmError> {
        let mut reclaimed_entities = 0_u32;
        for bank in &mut self.banks {
            reclaimed_entities = reclaimed_entities
                .saturating_add(bank.flush_pending_reclaims(&mut self.entity_index)?);
            bank.read_table().verify_invariants()?;
            bank.write_table().verify_invariants()?;
        }
        self.entity_index.verify_invariants()?;

        self.total_reclaimed = self
            .total_reclaimed
            .saturating_add(u64::from(reclaimed_entities));
        self.sync_epoch = self.sync_epoch.saturating_add(1);
        let active_tables = self.live_counts();
        let reconciled_entities = self.total_live_entities();

        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        mix_hash(&mut hash, &self.sync_epoch.to_le_bytes());
        mix_hash(&mut hash, &reconciled_entities.to_le_bytes());
        mix_hash(&mut hash, &reclaimed_entities.to_le_bytes());
        for count in active_tables {
            mix_hash(&mut hash, &count.to_le_bytes());
        }

        Ok(SyncBarrierReport {
            sync_epoch: self.sync_epoch,
            reconciled_entities,
            reclaimed_entities,
            active_tables,
            digest: hash,
        })
    }
}

fn mix_hash(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
}
