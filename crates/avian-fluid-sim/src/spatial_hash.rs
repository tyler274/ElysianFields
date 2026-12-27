//! Deterministic `O(N)` count-sort spatial-hash neighbor grid.
//!
//! Provides a zero-allocation-per-step CPU reference grid alongside a
//! GPU buffer layout descriptor ([`SpatialHashBufferLayout`]) matching
//! standard count-sort / prefix-sum / scatter compute passes.

use serde::{Deserialize, Serialize};

use crate::{FluidSimError, check_positive_finite, vec3_len_sq, vec3_sub};

const HASH_PRIME_X: u32 = 73_856_093;
const HASH_PRIME_Y: u32 = 19_349_663;
const HASH_PRIME_Z: u32 = 83_492_791;

/// Configuration for [`SpatialHashGrid`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialHashConfig {
    /// Uniform grid cell edge length in meters (typically equal to smoothing length `h`).
    pub cell_size: f32,
    /// Power-of-two hash table bucket count.
    pub table_size: usize,
    /// Default cap for bounded neighbor queries (`0` means unbounded).
    pub max_neighbors: usize,
}

impl Default for SpatialHashConfig {
    fn default() -> Self {
        Self {
            cell_size: 0.1,
            table_size: 4096,
            max_neighbors: 64,
        }
    }
}

impl SpatialHashConfig {
    /// Validates cell size and table size invariants.
    pub fn validate(&self) -> Result<(), FluidSimError> {
        check_positive_finite("cell_size", self.cell_size)?;
        if self.table_size == 0 || !self.table_size.is_power_of_two() {
            return Err(FluidSimError::InvalidTableSize(self.table_size));
        }
        Ok(())
    }
}

/// GPU storage-buffer layout descriptor for count-sort spatial hashing in `RenderApp`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialHashBufferLayout {
    /// Uniform cell edge length in meters.
    pub cell_size: f32,
    /// Hash table bucket count (power of two).
    pub table_size: u32,
    /// Number of indexed particles.
    pub particle_count: u32,
    /// Byte size of the per-bucket count buffer (`table_size * 4`).
    pub counts_bytes: u64,
    /// Byte size of the per-bucket exclusive prefix-sum offset buffer (`table_size * 4`).
    pub offsets_bytes: u64,
    /// Byte size of the sorted particle-index buffer (`particle_count * 4`).
    pub sorted_indices_bytes: u64,
    /// Byte size of the sorted packed position buffer (`particle_count * 16`, `vec4<f32>`).
    pub sorted_positions_bytes: u64,
    /// Byte size of the per-particle hash buffer (`particle_count * 4`).
    pub particle_hashes_bytes: u64,
    /// Recommended compute workgroup size for count/scatter passes.
    pub workgroup_size: u32,
}

impl SpatialHashBufferLayout {
    /// Total GPU bytes required across all spatial-hash buffers.
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.counts_bytes
            + self.offsets_bytes
            + self.sorted_indices_bytes
            + self.sorted_positions_bytes
            + self.particle_hashes_bytes
    }
}

/// Computes integer cell coordinates for a world-space point given `inv_cell_size = 1.0 / cell_size`.
#[inline]
#[must_use]
pub fn cell_coords(position: [f32; 3], inv_cell_size: f32) -> [i32; 3] {
    [
        (position[0] * inv_cell_size).floor() as i32,
        (position[1] * inv_cell_size).floor() as i32,
        (position[2] * inv_cell_size).floor() as i32,
    ]
}

/// Deterministic prime-XOR spatial hash mapped onto a power-of-two table mask.
#[inline]
#[must_use]
pub fn cell_hash(coords: [i32; 3], table_mask: u32) -> usize {
    let hx = (coords[0] as u32).wrapping_mul(HASH_PRIME_X);
    let hy = (coords[1] as u32).wrapping_mul(HASH_PRIME_Y);
    let hz = (coords[2] as u32).wrapping_mul(HASH_PRIME_Z);
    ((hx ^ hy ^ hz) & table_mask) as usize
}

/// Deterministic `O(N)` count-sort spatial-hash neighbor grid.
///
/// Once capacity is reserved via [`SpatialHashGrid::with_capacity`] or after the first
/// [`SpatialHashGrid::rebuild`] of a given size, subsequent rebuilds perform zero heap allocations.
#[derive(Debug, Clone)]
pub struct SpatialHashGrid {
    config: SpatialHashConfig,
    inv_cell_size: f32,
    table_mask: u32,
    particle_count: usize,
    cell_counts: Vec<u32>,
    cell_offsets: Vec<u32>,
    write_cursors: Vec<u32>,
    particle_hashes: Vec<u32>,
    sorted_indices: Vec<u32>,
    sorted_positions: Vec<[f32; 3]>,
}

impl SpatialHashGrid {
    /// Creates a new empty spatial-hash grid with validated configuration.
    pub fn new(config: SpatialHashConfig) -> Result<Self, FluidSimError> {
        config.validate()?;
        let table_size = config.table_size;
        Ok(Self {
            config,
            inv_cell_size: 1.0 / config.cell_size,
            table_mask: (table_size - 1) as u32,
            particle_count: 0,
            cell_counts: vec![0; table_size],
            cell_offsets: vec![0; table_size],
            write_cursors: vec![0; table_size],
            particle_hashes: Vec::new(),
            sorted_indices: Vec::new(),
            sorted_positions: Vec::new(),
        })
    }

    /// Creates a new grid pre-allocated for `particle_capacity` items.
    pub fn with_capacity(
        config: SpatialHashConfig,
        particle_capacity: usize,
    ) -> Result<Self, FluidSimError> {
        let mut grid = Self::new(config)?;
        grid.reserve(particle_capacity);
        Ok(grid)
    }

    /// Reserves backing storage for `particle_capacity` particles.
    pub fn reserve(&mut self, particle_capacity: usize) {
        if self.particle_hashes.capacity() < particle_capacity {
            self.particle_hashes
                .reserve(particle_capacity - self.particle_hashes.capacity());
        }
        if self.sorted_indices.capacity() < particle_capacity {
            self.sorted_indices
                .reserve(particle_capacity - self.sorted_indices.capacity());
        }
        if self.sorted_positions.capacity() < particle_capacity {
            self.sorted_positions
                .reserve(particle_capacity - self.sorted_positions.capacity());
        }
    }

    /// Returns the grid configuration.
    #[must_use]
    pub const fn config(&self) -> &SpatialHashConfig {
        &self.config
    }

    /// Returns the number of particles currently indexed.
    #[must_use]
    pub const fn particle_count(&self) -> usize {
        self.particle_count
    }

    /// Rebuilds the spatial hash in deterministic `O(N + T)` count-sort order.
    ///
    /// Performs zero heap allocations when `positions.len()` fits inside already reserved capacity.
    pub fn rebuild(&mut self, positions: &[[f32; 3]]) {
        let count = positions.len();
        self.particle_count = count;

        self.cell_counts.fill(0);
        self.particle_hashes.clear();
        self.sorted_indices.resize(count, 0);
        self.sorted_positions.resize(count, [0.0; 3]);

        // Pass 1: hash particles and count bucket occupancies.
        for pos in positions {
            let coords = cell_coords(*pos, self.inv_cell_size);
            let bucket = cell_hash(coords, self.table_mask);
            self.particle_hashes.push(bucket as u32);
            self.cell_counts[bucket] += 1;
        }

        // Pass 2: exclusive prefix sum into bucket offsets.
        let mut running = 0u32;
        for (slot, &bucket_count) in self.cell_counts.iter().enumerate() {
            self.cell_offsets[slot] = running;
            self.write_cursors[slot] = running;
            running += bucket_count;
        }

        // Pass 3: stable scatter preserving input order within every bucket.
        for (index, pos) in positions.iter().enumerate() {
            let bucket = self.particle_hashes[index] as usize;
            let dst = self.write_cursors[bucket] as usize;
            self.write_cursors[bucket] += 1;
            self.sorted_indices[dst] = index as u32;
            self.sorted_positions[dst] = *pos;
        }
    }

    /// Returns the exact GPU buffer layout descriptor for the current grid state.
    #[must_use]
    pub fn gpu_buffer_layout(&self) -> SpatialHashBufferLayout {
        let table_size = self.config.table_size as u32;
        let particle_count = self.particle_count as u32;
        SpatialHashBufferLayout {
            cell_size: self.config.cell_size,
            table_size,
            particle_count,
            counts_bytes: u64::from(table_size) * 4,
            offsets_bytes: u64::from(table_size) * 4,
            sorted_indices_bytes: u64::from(particle_count) * 4,
            sorted_positions_bytes: u64::from(particle_count) * 16,
            particle_hashes_bytes: u64::from(particle_count) * 4,
            workgroup_size: 256,
        }
    }

    /// Iterates every particle within `radius` (inclusive) of `query_pos`.
    ///
    /// Exact Euclidean filtering guarantees identical results to a brute-force search
    /// even when distinct cells share a hash bucket.
    ///
    /// Calls `visitor(original_index, particle_position, distance_sq)`.
    pub fn for_each_neighbor_exact<F>(&self, query_pos: [f32; 3], radius: f32, mut visitor: F)
    where
        F: FnMut(usize, [f32; 3], f32),
    {
        if self.particle_count == 0 || !radius.is_finite() || radius < 0.0 {
            return;
        }
        let radius_sq = radius * radius;
        let min_c = cell_coords(
            [
                query_pos[0] - radius,
                query_pos[1] - radius,
                query_pos[2] - radius,
            ],
            self.inv_cell_size,
        );
        let max_c = cell_coords(
            [
                query_pos[0] + radius,
                query_pos[1] + radius,
                query_pos[2] + radius,
            ],
            self.inv_cell_size,
        );

        let span_x = (max_c[0] - min_c[0]).saturating_add(1);
        let span_y = (max_c[1] - min_c[1]).saturating_add(1);
        let span_z = (max_c[2] - min_c[2]).saturating_add(1);

        // If the query covers too many cells, scan sorted array directly to stay safe and exact.
        if i64::from(span_x) * i64::from(span_y) * i64::from(span_z)
            >= self.config.table_size as i64
        {
            for slot in 0..self.particle_count {
                let p = self.sorted_positions[slot];
                let d_sq = vec3_len_sq(vec3_sub(p, query_pos));
                if d_sq <= radius_sq {
                    visitor(self.sorted_indices[slot] as usize, p, d_sq);
                }
            }
            return;
        }

        for cz in min_c[2]..=max_c[2] {
            for cy in min_c[1]..=max_c[1] {
                for cx in min_c[0]..=max_c[0] {
                    let bucket = cell_hash([cx, cy, cz], self.table_mask);
                    // Avoid double-visiting a bucket when multiple query cells collide onto it.
                    if self.cell_counts[bucket] == 0
                        || Self::bucket_seen_earlier(
                            bucket,
                            [cx, cy, cz],
                            min_c,
                            max_c,
                            self.table_mask,
                        )
                    {
                        continue;
                    }
                    let start = self.cell_offsets[bucket] as usize;
                    let end = start + self.cell_counts[bucket] as usize;
                    for slot in start..end {
                        let p = self.sorted_positions[slot];
                        let d_sq = vec3_len_sq(vec3_sub(p, query_pos));
                        if d_sq <= radius_sq {
                            visitor(self.sorted_indices[slot] as usize, p, d_sq);
                        }
                    }
                }
            }
        }
    }

    /// Iterates neighbors within `radius`, stopping once `max_neighbors` hits are yielded.
    ///
    /// When `max_neighbors == 0`, no cap is applied.
    pub fn for_each_neighbor_bounded<F>(
        &self,
        query_pos: [f32; 3],
        radius: f32,
        max_neighbors: usize,
        mut visitor: F,
    ) where
        F: FnMut(usize, [f32; 3], f32),
    {
        if max_neighbors == 0 {
            self.for_each_neighbor_exact(query_pos, radius, visitor);
            return;
        }
        if self.particle_count == 0 || !radius.is_finite() || radius < 0.0 {
            return;
        }
        let radius_sq = radius * radius;
        let min_c = cell_coords(
            [
                query_pos[0] - radius,
                query_pos[1] - radius,
                query_pos[2] - radius,
            ],
            self.inv_cell_size,
        );
        let max_c = cell_coords(
            [
                query_pos[0] + radius,
                query_pos[1] + radius,
                query_pos[2] + radius,
            ],
            self.inv_cell_size,
        );

        let mut yielded = 0usize;
        for cz in min_c[2]..=max_c[2] {
            for cy in min_c[1]..=max_c[1] {
                for cx in min_c[0]..=max_c[0] {
                    let bucket = cell_hash([cx, cy, cz], self.table_mask);
                    if self.cell_counts[bucket] == 0
                        || Self::bucket_seen_earlier(
                            bucket,
                            [cx, cy, cz],
                            min_c,
                            max_c,
                            self.table_mask,
                        )
                    {
                        continue;
                    }
                    let start = self.cell_offsets[bucket] as usize;
                    let end = start + self.cell_counts[bucket] as usize;
                    for slot in start..end {
                        let p = self.sorted_positions[slot];
                        let d_sq = vec3_len_sq(vec3_sub(p, query_pos));
                        if d_sq <= radius_sq {
                            visitor(self.sorted_indices[slot] as usize, p, d_sq);
                            yielded += 1;
                            if yielded >= max_neighbors {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Collects neighbor indices within `radius` into caller-owned `out` (cleared first).
    pub fn query_neighbors(&self, query_pos: [f32; 3], radius: f32, out: &mut Vec<usize>) {
        out.clear();
        self.for_each_neighbor_exact(query_pos, radius, |idx, _pos, _d_sq| {
            out.push(idx);
        });
    }

    #[inline]
    fn bucket_seen_earlier(
        bucket: usize,
        current: [i32; 3],
        min_c: [i32; 3],
        max_c: [i32; 3],
        table_mask: u32,
    ) -> bool {
        for z in min_c[2]..=current[2] {
            let y_end = if z == current[2] {
                current[1]
            } else {
                max_c[1]
            };
            for y in min_c[1]..=y_end {
                let x_end = if z == current[2] && y == current[1] {
                    current[0] - 1
                } else {
                    max_c[0]
                };
                for x in min_c[0]..=x_end {
                    if cell_hash([x, y, z], table_mask) == bucket {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Returns bucket count slice (exposed for diagnostics and verification).
    #[must_use]
    pub fn cell_counts(&self) -> &[u32] {
        &self.cell_counts
    }

    /// Returns bucket offset slice (exposed for diagnostics and verification).
    #[must_use]
    pub fn cell_offsets(&self) -> &[u32] {
        &self.cell_offsets
    }

    /// Returns sorted particle indices slice (exposed for diagnostics and verification).
    #[must_use]
    pub fn sorted_indices(&self) -> &[u32] {
        &self.sorted_indices[..self.particle_count]
    }
}
