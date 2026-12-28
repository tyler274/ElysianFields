//! Fixed GPU-resident Struct-of-Arrays (SoA) archetype tables and checked dense entity index.
//!
//! Models device-side per-archetype storage with explicit live counters, fixed capacity ceilings,
//! and generation-tagged dense indirection arrays (`entity_table`, `entity_row`, `entity_alive`)
//! that fail closed on every out-of-bounds or stale-handle access.

use serde::{Deserialize, Serialize};

use crate::SwarmError;

/// Sentinel value stored in dense entity index tables for unassigned or compacted-out slots.
pub const UNASSIGNED_ENTITY_INDEX: u32 = u32::MAX;

/// Number of fixed archetypes hosted in the GPU-resident sub-ECS.
pub const ARCHETYPE_COUNT: usize = 4;

/// Fixed archetype families managed by the sub-ECS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ArchetypeKind {
    /// High-population tabletop token instances (1,000+ concurrent tokens).
    TokenSwarm,
    /// Ambient and combat VFX aura particles.
    VfxAuraParticle,
    /// Iridescent holographic foil burst shards emitted on card triggers.
    FoilBurstShard,
    /// GPU-driven cloth/hair strand proxy particles stepped at fixed dt.
    StrandProxy,
}

impl ArchetypeKind {
    /// Canonical ordered list of all 4 fixed archetypes.
    pub const ALL: [Self; ARCHETYPE_COUNT] = [
        Self::TokenSwarm,
        Self::VfxAuraParticle,
        Self::FoilBurstShard,
        Self::StrandProxy,
    ];

    /// Dense array slot index (`0..4`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::TokenSwarm => 0,
            Self::VfxAuraParticle => 1,
            Self::FoilBurstShard => 2,
            Self::StrandProxy => 3,
        }
    }

    /// Convert a dense `u32` tag back to an [`ArchetypeKind`].
    #[must_use]
    pub const fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Self::TokenSwarm),
            1 => Some(Self::VfxAuraParticle),
            2 => Some(Self::FoilBurstShard),
            3 => Some(Self::StrandProxy),
            _ => None,
        }
    }

    /// Stable lowercase label for deterministic diagnostics and digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TokenSwarm => "token_swarm",
            Self::VfxAuraParticle => "vfx_aura_particle",
            Self::FoilBurstShard => "foil_burst_shard",
            Self::StrandProxy => "strand_proxy",
        }
    }

    /// Combined SoA column stride per row in bytes (11 x 4-byte scalar lanes = 44 bytes,
    /// matching logical host-mirror columns; packed device payload uses 48-byte aligned records).
    #[must_use]
    pub const fn row_stride_bytes(self) -> u64 {
        44
    }
}

/// Generation-tagged entity handle addressing an entry in [`DenseEntityIndex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntityId {
    /// Dense slot index inside [`DenseEntityIndex`].
    pub index: u32,
    /// Monotonic generation tag distinguishing recycled slots.
    pub generation: u32,
}

/// Initial state supplied when spawning an entity into a fixed archetype table.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpawnParams {
    /// Initial world-space position `[x, y, z]`.
    pub pos: [f32; 3],
    /// Initial world-space velocity `[vx, vy, vz]`.
    pub vel: [f32; 3],
    /// Remaining lifetime in seconds; values `<= 0.0` immediately stage logical deletion.
    pub lifetime_secs: f32,
    /// Archetype-specific packed tag (card ID, aura palette, foil hue seed, or strand index).
    pub payload: u32,
    /// Uniform scale multiplier.
    pub scale: f32,
}

impl SpawnParams {
    /// Construct deterministic spawn parameters with unit scale.
    #[must_use]
    pub const fn new(pos: [f32; 3], vel: [f32; 3], lifetime_secs: f32, payload: u32) -> Self {
        Self {
            pos,
            vel,
            lifetime_secs,
            payload,
            scale: 1.0,
        }
    }
}

/// Immutable snapshot of a single SoA row returned by checked inspection methods.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SwarmRowSnapshot {
    /// Owning archetype table.
    pub archetype: ArchetypeKind,
    /// Current dense row index inside the active read bank.
    pub row: u32,
    /// Back-pointer to the slot in [`DenseEntityIndex`].
    pub entity_index: u32,
    /// World-space position `[x, y, z]`.
    pub pos: [f32; 3],
    /// World-space velocity `[vx, vy, vz]`.
    pub vel: [f32; 3],
    /// Remaining lifetime in seconds.
    pub life_remaining: f32,
    /// Uniform scale multiplier.
    pub scale: f32,
    /// Archetype-specific packed tag.
    pub payload: u32,
    /// `true` when the row is live; `false` when logically deleted and awaiting compaction.
    pub alive: bool,
}

/// Metrics emitted by stepping one [`SoaTable`] for a single simulation tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepTableMetrics {
    /// Stepped archetype table.
    pub archetype: ArchetypeKind,
    /// Device-side live counter guarding the step pass.
    pub live_count_guarded: u32,
    /// Rows that transitioned from alive to logically deleted during this step.
    pub newly_staged_deletions: u32,
    /// Rows clamped inside the radial containment boundary.
    pub boundary_clamps: u32,
}

/// Fixed-capacity Struct-of-Arrays archetype table modeling a single GPU buffer bank.
///
/// All column vectors are pre-allocated to `capacity` at construction and never grow during
/// stepping or compaction. Compute loops strictly stop at `live_count`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoaTable {
    archetype: ArchetypeKind,
    capacity: u32,
    live_count: u32,
    pub(crate) entity_id: Vec<u32>,
    pub(crate) pos_x: Vec<f32>,
    pub(crate) pos_y: Vec<f32>,
    pub(crate) pos_z: Vec<f32>,
    pub(crate) vel_x: Vec<f32>,
    pub(crate) vel_y: Vec<f32>,
    pub(crate) vel_z: Vec<f32>,
    pub(crate) life_remaining: Vec<f32>,
    pub(crate) scale: Vec<f32>,
    pub(crate) payload: Vec<u32>,
    pub(crate) alive_flag: Vec<u32>,
}

impl SoaTable {
    /// Allocate a fixed-capacity SoA table with zeroed columns and `live_count == 0`.
    pub fn new(archetype: ArchetypeKind, capacity: u32) -> Result<Self, SwarmError> {
        if capacity == 0 {
            return Err(SwarmError::InvalidCapacity {
                detail: "SoA table capacity must be greater than zero",
            });
        }
        let len = usize::try_from(capacity)
            .ok()
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "SoA table capacity conversion to usize",
            })?;
        Ok(Self {
            archetype,
            capacity,
            live_count: 0,
            entity_id: vec![UNASSIGNED_ENTITY_INDEX; len],
            pos_x: vec![0.0; len],
            pos_y: vec![0.0; len],
            pos_z: vec![0.0; len],
            vel_x: vec![0.0; len],
            vel_y: vec![0.0; len],
            vel_z: vec![0.0; len],
            life_remaining: vec![0.0; len],
            scale: vec![1.0; len],
            payload: vec![0; len],
            alive_flag: vec![0; len],
        })
    }

    /// Owning archetype identifier.
    #[must_use]
    pub const fn archetype(&self) -> ArchetypeKind {
        self.archetype
    }

    /// Hard fixed ceiling for rows in this table.
    #[must_use]
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Device-side `u32` live counter guarding compute dispatches.
    #[must_use]
    pub const fn live_count(&self) -> u32 {
        self.live_count
    }

    /// Exact sum of all SoA column buffer sizes in bytes using checked arithmetic.
    pub fn byte_footprint(&self) -> Result<u64, SwarmError> {
        u64::from(self.capacity)
            .checked_mul(self.archetype.row_stride_bytes())
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "SoA table byte footprint calculation",
            })
    }

    /// Count rows within `0..live_count` whose `alive_flag` is still set to `1`.
    #[must_use]
    pub fn active_alive_count(&self) -> u32 {
        let end = self.live_count as usize;
        self.alive_flag[..end].iter().filter(|&&f| f != 0).count() as u32
    }

    /// Verify column lengths and `live_count <= capacity` invariants.
    pub fn verify_invariants(&self) -> Result<(), SwarmError> {
        let expected = self.capacity as usize;
        if self.live_count > self.capacity {
            return Err(SwarmError::RowOutOfBounds {
                archetype: self.archetype,
                row: self.live_count,
                limit: self.capacity,
            });
        }
        let lengths_ok = self.entity_id.len() == expected
            && self.pos_x.len() == expected
            && self.pos_y.len() == expected
            && self.pos_z.len() == expected
            && self.vel_x.len() == expected
            && self.vel_y.len() == expected
            && self.vel_z.len() == expected
            && self.life_remaining.len() == expected
            && self.scale.len() == expected
            && self.payload.len() == expected
            && self.alive_flag.len() == expected;
        if !lengths_ok {
            return Err(SwarmError::InvalidCapacity {
                detail: "SoA column length diverged from fixed table capacity",
            });
        }
        Ok(())
    }

    /// Append a row at `live_count` if capacity allows.
    pub fn push_checked(
        &mut self,
        entity_index: u32,
        params: SpawnParams,
    ) -> Result<u32, SwarmError> {
        if self.live_count >= self.capacity {
            return Err(SwarmError::TableCapacityExceeded {
                archetype: self.archetype,
                capacity: self.capacity,
            });
        }
        let row = self.live_count;
        let idx = row as usize;
        self.entity_id[idx] = entity_index;
        self.pos_x[idx] = params.pos[0];
        self.pos_y[idx] = params.pos[1];
        self.pos_z[idx] = params.pos[2];
        self.vel_x[idx] = params.vel[0];
        self.vel_y[idx] = params.vel[1];
        self.vel_z[idx] = params.vel[2];
        self.life_remaining[idx] = params.lifetime_secs;
        self.scale[idx] = params.scale;
        self.payload[idx] = params.payload;
        self.alive_flag[idx] = u32::from(params.lifetime_secs > 0.0);
        self.live_count = row.checked_add(1).ok_or(SwarmError::ArithmeticOverflow {
            context: "SoA live_count increment",
        })?;
        Ok(row)
    }

    /// Stage logical deletion on `row` without shifting memory or reading back to host.
    /// Returns `Ok(true)` if the row transitioned from alive to dead, or `Ok(false)` if already dead.
    pub fn mark_dead_checked(&mut self, row: u32) -> Result<bool, SwarmError> {
        if row >= self.live_count {
            return Err(SwarmError::RowOutOfBounds {
                archetype: self.archetype,
                row,
                limit: self.live_count,
            });
        }
        let idx = row as usize;
        if self.alive_flag[idx] == 0 {
            return Ok(false);
        }
        self.alive_flag[idx] = 0;
        Ok(true)
    }

    /// Read a checked immutable snapshot of `row` inside `0..live_count`.
    pub fn get_row(&self, row: u32) -> Result<SwarmRowSnapshot, SwarmError> {
        if row >= self.live_count {
            return Err(SwarmError::RowOutOfBounds {
                archetype: self.archetype,
                row,
                limit: self.live_count,
            });
        }
        let idx = row as usize;
        Ok(SwarmRowSnapshot {
            archetype: self.archetype,
            row,
            entity_index: self.entity_id[idx],
            pos: [self.pos_x[idx], self.pos_y[idx], self.pos_z[idx]],
            vel: [self.vel_x[idx], self.vel_y[idx], self.vel_z[idx]],
            life_remaining: self.life_remaining[idx],
            scale: self.scale[idx],
            payload: self.payload[idx],
            alive: self.alive_flag[idx] != 0,
        })
    }

    /// Copy one alive row from `src` at `src_row` into `self` at `self.live_count`.
    pub(crate) fn copy_row_from(&mut self, src: &Self, src_row: usize) -> Result<u32, SwarmError> {
        if self.live_count >= self.capacity {
            return Err(SwarmError::TableCapacityExceeded {
                archetype: self.archetype,
                capacity: self.capacity,
            });
        }
        let dst_row = self.live_count;
        let dst = dst_row as usize;
        self.entity_id[dst] = src.entity_id[src_row];
        self.pos_x[dst] = src.pos_x[src_row];
        self.pos_y[dst] = src.pos_y[src_row];
        self.pos_z[dst] = src.pos_z[src_row];
        self.vel_x[dst] = src.vel_x[src_row];
        self.vel_y[dst] = src.vel_y[src_row];
        self.vel_z[dst] = src.vel_z[src_row];
        self.life_remaining[dst] = src.life_remaining[src_row];
        self.scale[dst] = src.scale[src_row];
        self.payload[dst] = src.payload[src_row];
        self.alive_flag[dst] = 1;
        self.live_count = dst_row
            .checked_add(1)
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "SoA compaction write cursor increment",
            })?;
        Ok(dst_row)
    }

    /// Reset `live_count` to zero on the write bank before a ping-pong compaction pass.
    pub fn reset_write_cursor(&mut self) {
        self.live_count = 0;
    }

    /// Deterministic fixed-dt simulation step guarded strictly by `live_count`.
    /// Expired rows are logically flagged dead (`alive_flag = 0`) for subsequent compaction.
    pub fn step_all(
        &mut self,
        dt_secs: f32,
        gravity_y: f32,
        bounds_radius: f32,
    ) -> Result<StepTableMetrics, SwarmError> {
        if !dt_secs.is_finite() || dt_secs < 0.0 {
            return Err(SwarmError::InvalidTimeStep {
                detail: "dt_secs must be finite and non-negative",
            });
        }
        if !gravity_y.is_finite() {
            return Err(SwarmError::InvalidTimeStep {
                detail: "gravity_y must be finite",
            });
        }
        if !bounds_radius.is_finite() || bounds_radius <= 0.0 {
            return Err(SwarmError::InvalidTimeStep {
                detail: "bounds_radius must be finite and strictly positive",
            });
        }

        let live = self.live_count.min(self.capacity);
        let radius_sq = bounds_radius * bounds_radius;
        let mut newly_staged_deletions = 0_u32;
        let mut boundary_clamps = 0_u32;

        for idx in 0..(live as usize) {
            if self.alive_flag[idx] == 0 {
                continue;
            }

            let vy = self.vel_y[idx] + gravity_y * dt_secs;
            let mut px = self.pos_x[idx] + self.vel_x[idx] * dt_secs;
            let mut py = self.pos_y[idx] + vy * dt_secs;
            let mut pz = self.pos_z[idx] + self.vel_z[idx] * dt_secs;
            let mut vx = self.vel_x[idx];
            let mut vz = self.vel_z[idx];
            let mut next_vy = vy;

            let dist_sq = px * px + py * py + pz * pz;
            if !dist_sq.is_finite() {
                let all_finite = px.is_finite() && py.is_finite() && pz.is_finite();
                let max_c = px.abs().max(py.abs()).max(pz.abs());
                if all_finite && max_c.is_finite() && max_c > 0.0 {
                    let nx = px / max_c;
                    let ny = py / max_c;
                    let nz = pz / max_c;
                    let n_len = (nx * nx + ny * ny + nz * nz).sqrt().max(1.0);
                    let scale = bounds_radius / n_len;
                    px = nx * scale;
                    py = ny * scale;
                    pz = nz * scale;
                } else {
                    px = 0.0;
                    py = 0.0;
                    pz = 0.0;
                }
                vx *= -0.5;
                next_vy *= -0.5;
                vz *= -0.5;
                boundary_clamps = boundary_clamps.saturating_add(1);
            } else if dist_sq > radius_sq && dist_sq > 0.0 {
                let inv_len = bounds_radius / dist_sq.sqrt();
                px *= inv_len;
                py *= inv_len;
                pz *= inv_len;
                vx *= -0.5;
                next_vy *= -0.5;
                vz *= -0.5;
                boundary_clamps = boundary_clamps.saturating_add(1);
            }

            if !vx.is_finite() {
                vx = 0.0;
            }
            if !next_vy.is_finite() {
                next_vy = 0.0;
            }
            if !vz.is_finite() {
                vz = 0.0;
            }

            let raw_life = self.life_remaining[idx] - dt_secs;
            let next_life = if raw_life.is_finite() { raw_life } else { 0.0 };
            self.pos_x[idx] = px;
            self.pos_y[idx] = py;
            self.pos_z[idx] = pz;
            self.vel_x[idx] = vx;
            self.vel_y[idx] = next_vy;
            self.vel_z[idx] = vz;
            self.life_remaining[idx] = next_life;

            if next_life <= 0.0 {
                self.alive_flag[idx] = 0;
                newly_staged_deletions = newly_staged_deletions.saturating_add(1);
            }
        }

        Ok(StepTableMetrics {
            archetype: self.archetype,
            live_count_guarded: live,
            newly_staged_deletions,
            boundary_clamps,
        })
    }
}

/// Checked dense entity indirection table mirroring device-side lookup arrays:
/// `entity_table`, `entity_row`, and `entity_alive`, plus monotonic generation validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DenseEntityIndex {
    max_entities: u32,
    entity_table: Vec<u32>,
    entity_row: Vec<u32>,
    entity_alive: Vec<u32>,
    entity_generation: Vec<u32>,
    free_indices: Vec<u32>,
}

impl DenseEntityIndex {
    /// Allocate a fixed-capacity dense entity indirection table.
    pub fn new(max_entities: u32) -> Result<Self, SwarmError> {
        if max_entities == 0 || max_entities == UNASSIGNED_ENTITY_INDEX {
            return Err(SwarmError::InvalidCapacity {
                detail: "max_entities must be in 1..u32::MAX",
            });
        }
        let len = usize::try_from(max_entities)
            .ok()
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "max_entities conversion to usize",
            })?;
        // Push in descending order so pop() allocates sequentially starting at slot 0.
        let free_indices: Vec<u32> = (0..max_entities).rev().collect();
        Ok(Self {
            max_entities,
            entity_table: vec![UNASSIGNED_ENTITY_INDEX; len],
            entity_row: vec![UNASSIGNED_ENTITY_INDEX; len],
            entity_alive: vec![0; len],
            entity_generation: vec![1; len],
            free_indices,
        })
    }

    /// Maximum concurrent entity slots tracked by this index.
    #[must_use]
    pub const fn max_entities(&self) -> u32 {
        self.max_entities
    }

    /// Number of currently unallocated entity slots in the free-list.
    #[must_use]
    pub fn available_slots(&self) -> u32 {
        self.free_indices.len() as u32
    }

    /// Number of slots currently marked alive.
    #[must_use]
    pub fn alive_slot_count(&self) -> u32 {
        self.entity_alive.iter().filter(|&&flag| flag != 0).count() as u32
    }

    /// Total GPU buffer footprint of the 4 dense `u32` arrays in bytes.
    pub fn byte_footprint(&self) -> Result<u64, SwarmError> {
        u64::from(self.max_entities)
            .checked_mul(16)
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "dense entity index byte footprint",
            })
    }

    /// Allocate a slot referencing `(table, row)` and mark it alive.
    pub fn allocate(&mut self, table: ArchetypeKind, row: u32) -> Result<EntityId, SwarmError> {
        let Some(index) = self.free_indices.pop() else {
            return Err(SwarmError::EntityPoolExhausted {
                max_entities: self.max_entities,
            });
        };
        let slot = index as usize;
        let generation = self.entity_generation[slot];
        self.entity_table[slot] = table.index() as u32;
        self.entity_row[slot] = row;
        self.entity_alive[slot] = 1;
        Ok(EntityId { index, generation })
    }

    /// Checked lookup returning `(archetype, row)` or failing closed on OOB, stale generation,
    /// dead flag, or corrupted table/row sentinel.
    pub fn lookup(&self, entity: EntityId) -> Result<(ArchetypeKind, u32), SwarmError> {
        let slot = usize::try_from(entity.index)
            .ok()
            .ok_or(SwarmError::InvalidEntity {
                entity_index: entity.index,
                generation: entity.generation,
            })?;
        if slot >= self.max_entities as usize {
            return Err(SwarmError::InvalidEntity {
                entity_index: entity.index,
                generation: entity.generation,
            });
        }
        if self.entity_generation[slot] != entity.generation || self.entity_alive[slot] == 0 {
            return Err(SwarmError::InvalidEntity {
                entity_index: entity.index,
                generation: entity.generation,
            });
        }
        let table_raw = self.entity_table[slot];
        let row = self.entity_row[slot];
        let Some(table) = ArchetypeKind::from_index(table_raw) else {
            return Err(SwarmError::InvalidArchetypeIndex { index: table_raw });
        };
        if row == UNASSIGNED_ENTITY_INDEX {
            return Err(SwarmError::InvalidEntity {
                entity_index: entity.index,
                generation: entity.generation,
            });
        }
        Ok((table, row))
    }

    /// Update the dense `(table, row)` mapping for a compacted surviving entity.
    pub fn update_row_checked(
        &mut self,
        entity_index: u32,
        table: ArchetypeKind,
        new_row: u32,
    ) -> Result<(), SwarmError> {
        let slot = entity_index as usize;
        if slot >= self.max_entities as usize {
            return Err(SwarmError::InvalidEntity {
                entity_index,
                generation: 0,
            });
        }
        self.entity_table[slot] = table.index() as u32;
        self.entity_row[slot] = new_row;
        self.entity_alive[slot] = 1;
        Ok(())
    }

    /// Mark an entity logically dead and return its current `(table, row)` so the active read
    /// bank can flag the corresponding row for compaction.
    pub fn mark_dead_checked(
        &mut self,
        entity: EntityId,
    ) -> Result<(ArchetypeKind, u32), SwarmError> {
        let (table, row) = self.lookup(entity)?;
        let slot = entity.index as usize;
        self.entity_alive[slot] = 0;
        Ok((table, row))
    }

    /// Clear dense indirection state after compaction removes a dead row.
    pub(crate) fn clear_after_compaction(&mut self, entity_index: u32) -> Result<(), SwarmError> {
        let slot = entity_index as usize;
        if slot >= self.max_entities as usize {
            return Err(SwarmError::InvalidEntity {
                entity_index,
                generation: 0,
            });
        }
        self.entity_alive[slot] = 0;
        self.entity_table[slot] = UNASSIGNED_ENTITY_INDEX;
        self.entity_row[slot] = UNASSIGNED_ENTITY_INDEX;
        Ok(())
    }

    /// Return a compacted-out slot to the free-list and bump its generation tag during an
    /// explicit `sync` reconciliation barrier.
    pub fn reclaim_dead_checked(&mut self, entity_index: u32) -> Result<(), SwarmError> {
        let slot = entity_index as usize;
        if slot >= self.max_entities as usize {
            return Err(SwarmError::InvalidEntity {
                entity_index,
                generation: 0,
            });
        }
        if self.entity_alive[slot] != 0 {
            return Err(SwarmError::InvalidEntity {
                entity_index,
                generation: self.entity_generation[slot],
            });
        }
        let next_gen =
            self.entity_generation[slot]
                .checked_add(1)
                .ok_or(SwarmError::ArithmeticOverflow {
                    context: "entity slot generation exhausted",
                })?;
        self.entity_generation[slot] = next_gen;
        self.entity_table[slot] = UNASSIGNED_ENTITY_INDEX;
        self.entity_row[slot] = UNASSIGNED_ENTITY_INDEX;
        self.free_indices.push(entity_index);
        Ok(())
    }

    /// Verify all dense index arrays share exact length `max_entities` and alive counts do not
    /// exceed total allocated capacity.
    pub fn verify_invariants(&self) -> Result<(), SwarmError> {
        let expected = self.max_entities as usize;
        if self.entity_table.len() != expected
            || self.entity_row.len() != expected
            || self.entity_alive.len() != expected
            || self.entity_generation.len() != expected
        {
            return Err(SwarmError::InvalidCapacity {
                detail: "dense entity index column length diverged from max_entities",
            });
        }
        if u64::from(self.alive_slot_count()) + u64::from(self.available_slots())
            > u64::from(self.max_entities)
        {
            return Err(SwarmError::InvalidCapacity {
                detail: "dense entity alive + free slots exceeded max_entities",
            });
        }
        Ok(())
    }
}
