//! 64 KB demand-paged GPU cluster residency pool audited via `ef-gpu-arena-verifier`.

use std::collections::BTreeMap;

use ef_gpu_arena_verifier::{
    GpuArenaAllocator, GpuArenaKind, GpuResourceHandle, range_end_checked, ranges_overlap,
};
use serde::{Deserialize, Serialize};

use crate::VirtualGeometryError;

/// Exact byte size of one demand-paged cluster residency page (64 KB).
pub const CLUSTER_PAGE_BYTES: u64 = 65_536;

/// Handle pointing to a live 64 KB resident cluster page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterPageHandle {
    /// Logical page slot index (`0..page_capacity`).
    pub page_index: u32,
    /// Exact byte offset within the backing arena (always a multiple of `CLUSTER_PAGE_BYTES`).
    pub byte_offset: u64,
    /// Active payload bytes stored inside the 64 KB page.
    pub payload_bytes: u64,
    /// Underlying generation-tagged arena allocation handle.
    pub arena_handle: GpuResourceHandle,
}

/// Live entry inside the cluster residency page table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentPageEntry {
    /// Cluster currently mapped into this page.
    pub cluster_id: u32,
    /// Last frame counter on which this cluster was requested.
    pub last_used_frame: u64,
    /// Backing page handle.
    pub handle: ClusterPageHandle,
}

/// Deterministic residency and conservation metrics for [`ClusterResidencyPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolStats {
    /// Maximum number of resident 64 KB pages.
    pub page_capacity: usize,
    /// Current number of resident pages.
    pub resident_pages: usize,
    /// High-water mark of resident pages observed.
    pub peak_resident_pages: usize,
    /// Total backing arena bytes (`page_capacity * CLUSTER_PAGE_BYTES`).
    pub total_bytes: u64,
    /// Current live allocated bytes inside the backing arena.
    pub live_bytes: u64,
    /// Cumulative cache hits.
    pub hits: u64,
    /// Cumulative cache misses.
    pub misses: u64,
    /// Cumulative LRU evictions.
    pub evictions: u64,
    /// Whether arena byte conservation succeeded.
    pub conservation_ok: bool,
}

/// Demand-paged 64 KB cluster residency pool with deterministic LRU eviction and arena audits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterResidencyPool {
    arena: GpuArenaAllocator,
    page_capacity: usize,
    total_bytes: u64,
    pages: Vec<Option<ResidentPageEntry>>,
    cluster_to_page: BTreeMap<u32, u32>,
    peak_resident_pages: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl ClusterResidencyPool {
    /// Create a new 64 KB demand-paged pool holding up to `page_capacity` resident clusters.
    pub fn new(page_capacity: usize) -> Result<Self, VirtualGeometryError> {
        if page_capacity == 0 {
            return Err(VirtualGeometryError::InvalidInput(
                "cluster pool page_capacity must be non-zero",
            ));
        }
        let total_bytes = (page_capacity as u64)
            .checked_mul(CLUSTER_PAGE_BYTES)
            .ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
        let arena =
            GpuArenaAllocator::new(GpuArenaKind::TextureLruPool, total_bytes, page_capacity)?;
        Ok(Self {
            arena,
            page_capacity,
            total_bytes,
            pages: vec![None; page_capacity],
            cluster_to_page: BTreeMap::new(),
            peak_resident_pages: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
        })
    }

    /// Begin a new residency frame on the backing arena.
    pub fn begin_frame(&mut self) -> Result<(), VirtualGeometryError> {
        self.arena.begin_frame()?;
        Ok(())
    }

    /// Close the active residency frame and verify conservation.
    pub fn end_frame(&mut self) -> Result<(), VirtualGeometryError> {
        self.arena.end_frame()?;
        self.check_invariants()
    }

    /// Request residency for `cluster_id`, evicting the deterministic LRU page if full.
    pub fn request_cluster(
        &mut self,
        cluster_id: u32,
        payload_bytes: u64,
    ) -> Result<ClusterPageHandle, VirtualGeometryError> {
        if payload_bytes == 0 || payload_bytes > CLUSTER_PAGE_BYTES {
            return Err(VirtualGeometryError::InvalidInput(
                "cluster payload_bytes must be within 1..=65536",
            ));
        }
        let frame = self.arena.current_frame();

        if let Some(&page_idx) = self.cluster_to_page.get(&cluster_id) {
            let entry = self.pages[page_idx as usize].as_mut().ok_or(
                VirtualGeometryError::PoolInvariant("cluster_to_page referenced empty slot"),
            )?;
            if payload_bytes != entry.handle.payload_bytes {
                entry.handle.payload_bytes = payload_bytes;
            }
            entry.last_used_frame = frame;
            self.hits += 1;
            return Ok(entry.handle);
        }

        self.misses += 1;

        if self.cluster_to_page.len() >= self.page_capacity {
            let victim_cluster = self
                .pages
                .iter()
                .flatten()
                .min_by_key(|e| (e.last_used_frame, e.cluster_id))
                .map(|e| e.cluster_id)
                .ok_or(VirtualGeometryError::PoolInvariant(
                    "full pool had no eviction candidate",
                ))?;
            let evicted = self.evict_cluster(victim_cluster)?;
            if !evicted {
                return Err(VirtualGeometryError::PoolInvariant(
                    "failed to evict selected victim cluster",
                ));
            }
            self.evictions += 1;
        }

        let arena_handle = self
            .arena
            .alloc(CLUSTER_PAGE_BYTES, CLUSTER_PAGE_BYTES, false)?;
        if !arena_handle.byte_offset.is_multiple_of(CLUSTER_PAGE_BYTES) {
            self.arena.free(arena_handle)?;
            return Err(VirtualGeometryError::PoolInvariant(
                "allocated page offset is not 64 KB aligned",
            ));
        }
        let end = range_end_checked(arena_handle.byte_offset, CLUSTER_PAGE_BYTES)
            .ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
        if end > self.total_bytes {
            self.arena.free(arena_handle)?;
            return Err(VirtualGeometryError::PoolOffsetOverflow);
        }

        let Ok(page_index) = u32::try_from(arena_handle.byte_offset / CLUSTER_PAGE_BYTES) else {
            self.arena.free(arena_handle)?;
            return Err(VirtualGeometryError::PoolOffsetOverflow);
        };
        if page_index as usize >= self.page_capacity || self.pages[page_index as usize].is_some() {
            self.arena.free(arena_handle)?;
            return Err(VirtualGeometryError::PoolInvariant(
                "computed page_index out of range or already occupied",
            ));
        }

        let handle = ClusterPageHandle {
            page_index,
            byte_offset: arena_handle.byte_offset,
            payload_bytes,
            arena_handle,
        };
        self.pages[page_index as usize] = Some(ResidentPageEntry {
            cluster_id,
            last_used_frame: frame,
            handle,
        });
        self.cluster_to_page.insert(cluster_id, page_index);
        self.peak_resident_pages = self.peak_resident_pages.max(self.cluster_to_page.len());
        Ok(handle)
    }

    /// Explicitly evict `cluster_id` from the pool, releasing its backing arena slot.
    pub fn evict_cluster(&mut self, cluster_id: u32) -> Result<bool, VirtualGeometryError> {
        let Some(page_index) = self.cluster_to_page.remove(&cluster_id) else {
            return Ok(false);
        };
        let Some(entry) = self.pages[page_index as usize].take() else {
            return Err(VirtualGeometryError::PoolInvariant(
                "evicted cluster mapped to empty page slot",
            ));
        };
        self.arena.free(entry.handle.arena_handle)?;
        Ok(true)
    }

    /// Return the checked absolute byte range `[start, end)` for a slice within a resident page.
    pub fn checked_slice_range(
        &self,
        cluster_id: u32,
        local_offset: u64,
        len: u64,
    ) -> Result<(u64, u64), VirtualGeometryError> {
        let &page_index =
            self.cluster_to_page
                .get(&cluster_id)
                .ok_or(VirtualGeometryError::InvalidInput(
                    "cluster is not resident",
                ))?;
        let entry =
            self.pages[page_index as usize]
                .as_ref()
                .ok_or(VirtualGeometryError::PoolInvariant(
                    "missing resident entry",
                ))?;
        let local_end =
            range_end_checked(local_offset, len).ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
        if local_end > entry.handle.payload_bytes || local_end > CLUSTER_PAGE_BYTES {
            return Err(VirtualGeometryError::PoolOffsetOverflow);
        }
        let abs_start = entry
            .handle
            .byte_offset
            .checked_add(local_offset)
            .ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
        let abs_end =
            range_end_checked(abs_start, len).ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
        if abs_end > self.total_bytes {
            return Err(VirtualGeometryError::PoolOffsetOverflow);
        }
        Ok((abs_start, abs_end))
    }

    /// Verify arena conservation, alignment, non-overlap, bounds, and page-table bijection.
    pub fn check_invariants(&self) -> Result<(), VirtualGeometryError> {
        self.arena.check_conservation()?;
        let mut live_ranges: Vec<(u64, u64)> = Vec::with_capacity(self.cluster_to_page.len());
        let mut counted = 0_usize;

        for (idx, slot) in self.pages.iter().enumerate() {
            if let Some(entry) = slot {
                counted += 1;
                if self.cluster_to_page.get(&entry.cluster_id) != Some(&(idx as u32)) {
                    return Err(VirtualGeometryError::PoolInvariant(
                        "cluster_to_page bijection violated",
                    ));
                }
                if entry.handle.page_index as usize != idx {
                    return Err(VirtualGeometryError::PoolInvariant("page_index mismatch"));
                }
                if !entry.handle.byte_offset.is_multiple_of(CLUSTER_PAGE_BYTES) {
                    return Err(VirtualGeometryError::PoolInvariant(
                        "resident page offset unaligned",
                    ));
                }
                if entry.handle.payload_bytes == 0
                    || entry.handle.payload_bytes > CLUSTER_PAGE_BYTES
                {
                    return Err(VirtualGeometryError::PoolInvariant(
                        "resident page payload_bytes out of bounds",
                    ));
                }
                let end = range_end_checked(entry.handle.byte_offset, CLUSTER_PAGE_BYTES)
                    .ok_or(VirtualGeometryError::PoolOffsetOverflow)?;
                if end > self.total_bytes {
                    return Err(VirtualGeometryError::PoolOffsetOverflow);
                }
                self.arena.verify_handle_live(entry.handle.arena_handle)?;
                live_ranges.push((entry.handle.byte_offset, CLUSTER_PAGE_BYTES));
            }
        }
        if counted != self.cluster_to_page.len() {
            return Err(VirtualGeometryError::PoolInvariant(
                "resident slot count mismatch",
            ));
        }
        for i in 0..live_ranges.len() {
            for j in (i + 1)..live_ranges.len() {
                if ranges_overlap(
                    live_ranges[i].0,
                    live_ranges[i].1,
                    live_ranges[j].0,
                    live_ranges[j].1,
                ) {
                    return Err(VirtualGeometryError::PoolInvariant(
                        "overlapping resident pages detected",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Snapshot current pool statistics and conservation status.
    #[must_use]
    pub fn stats(&self) -> PoolStats {
        PoolStats {
            page_capacity: self.page_capacity,
            resident_pages: self.cluster_to_page.len(),
            peak_resident_pages: self.peak_resident_pages,
            total_bytes: self.total_bytes,
            live_bytes: self.arena.live_bytes(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            conservation_ok: self.check_invariants().is_ok(),
        }
    }
}
