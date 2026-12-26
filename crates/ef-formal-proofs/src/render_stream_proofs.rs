//! Bounded G31–G33 virtual-geometry, streaming, VRPT ray-budget, and GPU ECS invariant models
//! with zero-assumption formal verification harnesses.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Cluster page size in bytes for virtual geometry streaming (64 KiB, aligned with G31).
pub const CLUSTER_PAGE_BYTES: u64 = 65_536;

/// Desktop per-frame streaming upload cap in bytes (4 MiB, aligned with G31).
pub const DESKTOP_UPLOAD_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

/// Mobile/WebGPU per-frame streaming upload cap in bytes (1.5 MiB, aligned with G31).
pub const MOBILE_UPLOAD_BUDGET_BYTES: u64 = 1_536 * 1024;

/// Default 1D compute workgroup size used by GPU ECS indirect dispatch (aligned with G33).
pub const GPU_ECS_WORKGROUP_SIZE_1D: u32 = 64;

/// Typed errors emitted by G31–G33 formal invariant models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RenderProofError {
    /// Requested page or slot index is outside fixed pool bounds.
    #[error("index {index} out of bounds for capacity {capacity}")]
    IndexOutOfBounds {
        /// Requested index.
        index: usize,
        /// Fixed pool capacity.
        capacity: usize,
    },
    /// Allocation would exceed the 64 KiB cluster page boundary or overflow `u64`.
    #[error("cluster page {page_index} capacity exceeded")]
    PageOverflow {
        /// Page index where allocation failed.
        page_index: usize,
    },
    /// Free request exceeded bytes currently allocated in the page.
    #[error("cluster page {page_index} underflow")]
    PageUnderflow {
        /// Page index where free failed.
        page_index: usize,
    },
    /// Streaming upload request exceeded the active per-frame upload budget.
    #[error("streaming upload budget {cap_bytes} exceeded")]
    BudgetExceeded {
        /// Active per-frame byte ceiling.
        cap_bytes: u64,
    },
    /// GPU ECS spawn would exceed fixed swarm capacity or overflow `u32`.
    #[error("GPU ECS swarm capacity {capacity} exceeded")]
    SwarmCapacityExceeded {
        /// Configured maximum live entity count.
        capacity: u32,
    },
    /// GPU ECS despawn exceeded currently live entities.
    #[error("GPU ECS swarm live counter underflow")]
    SwarmUnderflow,
}

/// Fixed-page virtual geometry pool proving 64 KiB cluster page bounds and capacity conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshletPagePool<const PAGES: usize> {
    allocated_bytes: [u64; PAGES],
}

impl<const PAGES: usize> Default for MeshletPagePool<PAGES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const PAGES: usize> MeshletPagePool<PAGES> {
    /// Creates an empty cluster page pool with `PAGES` 64 KiB pages.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            allocated_bytes: [0; PAGES],
        }
    }

    /// Computes a checked pool-wide byte offset for `(page_index, local_offset)`.
    ///
    /// Returns `None` if `page_index >= PAGES` or `local_offset >= CLUSTER_PAGE_BYTES`.
    #[must_use]
    pub const fn checked_pool_offset(page_index: usize, local_offset: u64) -> Option<u64> {
        if page_index >= PAGES || local_offset >= CLUSTER_PAGE_BYTES {
            return None;
        }
        let Some(base) = (page_index as u64).checked_mul(CLUSTER_PAGE_BYTES) else {
            return None;
        };
        base.checked_add(local_offset)
    }

    /// Allocates `bytes` sequentially inside `page_index`, returning the absolute pool byte offset.
    ///
    /// Fails closed without mutating state if the allocation would exceed [`CLUSTER_PAGE_BYTES`].
    pub fn alloc_in_page(
        &mut self,
        page_index: usize,
        bytes: u64,
    ) -> Result<u64, RenderProofError> {
        if page_index >= PAGES {
            return Err(RenderProofError::IndexOutOfBounds {
                index: page_index,
                capacity: PAGES,
            });
        }
        let prev = self.allocated_bytes[page_index];
        let next = prev
            .checked_add(bytes)
            .filter(|&total| total <= CLUSTER_PAGE_BYTES)
            .ok_or(RenderProofError::PageOverflow { page_index })?;
        let base = (page_index as u64)
            .checked_mul(CLUSTER_PAGE_BYTES)
            .ok_or(RenderProofError::PageOverflow { page_index })?;
        let abs_offset = base
            .checked_add(prev)
            .ok_or(RenderProofError::PageOverflow { page_index })?;
        self.allocated_bytes[page_index] = next;
        Ok(abs_offset)
    }

    /// Frees `bytes` from `page_index`, failing closed on underflow.
    pub fn free_in_page(&mut self, page_index: usize, bytes: u64) -> Result<(), RenderProofError> {
        if page_index >= PAGES {
            return Err(RenderProofError::IndexOutOfBounds {
                index: page_index,
                capacity: PAGES,
            });
        }
        let next = self.allocated_bytes[page_index]
            .checked_sub(bytes)
            .ok_or(RenderProofError::PageUnderflow { page_index })?;
        self.allocated_bytes[page_index] = next;
        Ok(())
    }

    /// Bytes currently allocated inside `page_index`, if in bounds.
    #[must_use]
    pub const fn page_used_bytes(&self, page_index: usize) -> Option<u64> {
        if page_index >= PAGES {
            return None;
        }
        Some(self.allocated_bytes[page_index])
    }

    /// Sum of allocated bytes across all pages in the pool.
    #[must_use]
    pub fn total_used_bytes(&self) -> u64 {
        let mut sum = 0u64;
        let mut i = 0;
        while i < PAGES {
            sum = sum.saturating_add(self.allocated_bytes[i]);
            i += 1;
        }
        sum
    }

    /// Sum of remaining free bytes across all pages in the pool.
    #[must_use]
    pub fn total_free_bytes(&self) -> u64 {
        let mut sum = 0u64;
        let mut i = 0;
        while i < PAGES {
            sum = sum.saturating_add(CLUSTER_PAGE_BYTES.saturating_sub(self.allocated_bytes[i]));
            i += 1;
        }
        sum
    }

    /// Total byte capacity of the pool (`PAGES * CLUSTER_PAGE_BYTES`).
    #[must_use]
    pub const fn total_capacity_bytes() -> u64 {
        (PAGES as u64) * CLUSTER_PAGE_BYTES
    }
}

/// Per-frame streaming upload budget ledger enforcing Desktop (4 MiB) / Mobile (1.5 MiB) caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamingBudgetLedger {
    cap_bytes: u64,
    uploaded_bytes: u64,
    deferred_count: u64,
}

impl StreamingBudgetLedger {
    /// Creates a ledger with the Desktop 4 MiB per-frame upload cap.
    #[must_use]
    pub const fn new_desktop() -> Self {
        Self::new(DESKTOP_UPLOAD_BUDGET_BYTES)
    }

    /// Creates a ledger with the Mobile/WebGPU 1.5 MiB per-frame upload cap.
    #[must_use]
    pub const fn new_mobile() -> Self {
        Self::new(MOBILE_UPLOAD_BUDGET_BYTES)
    }

    /// Creates a ledger with an explicit byte cap per frame.
    #[must_use]
    pub const fn new(cap_bytes: u64) -> Self {
        Self {
            cap_bytes,
            uploaded_bytes: 0,
            deferred_count: 0,
        }
    }

    /// Attempts to consume `bytes` from this frame's upload budget without overflowing.
    pub fn try_upload(&mut self, bytes: u64) -> Result<u64, RenderProofError> {
        let Some(next) = self.uploaded_bytes.checked_add(bytes) else {
            self.deferred_count = self.deferred_count.saturating_add(1);
            return Err(RenderProofError::BudgetExceeded {
                cap_bytes: self.cap_bytes,
            });
        };
        if next > self.cap_bytes {
            self.deferred_count = self.deferred_count.saturating_add(1);
            return Err(RenderProofError::BudgetExceeded {
                cap_bytes: self.cap_bytes,
            });
        }
        self.uploaded_bytes = next;
        Ok(next)
    }

    /// Resets per-frame accounting for the next frame tick.
    pub const fn reset_frame(&mut self) {
        self.uploaded_bytes = 0;
        self.deferred_count = 0;
    }

    /// Active per-frame cap in bytes.
    #[must_use]
    pub const fn cap_bytes(&self) -> u64 {
        self.cap_bytes
    }

    /// Bytes committed in the current frame (`<= cap_bytes`).
    #[must_use]
    pub const fn uploaded_bytes(&self) -> u64 {
        self.uploaded_bytes
    }

    /// Remaining unspent bytes in the current frame (`cap_bytes - uploaded_bytes`).
    #[must_use]
    pub const fn remaining_bytes(&self) -> u64 {
        self.cap_bytes.saturating_sub(self.uploaded_bytes)
    }

    /// Number of uploads deferred because they exceeded the remaining cap.
    #[must_use]
    pub const fn deferred_count(&self) -> u64 {
        self.deferred_count
    }
}

/// Single slot tracked by [`FencePinnedLruModel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LruSlotEntry {
    occupied: bool,
    pinned_until_fence: u64,
    last_used_tick: u64,
}

impl LruSlotEntry {
    const EMPTY: Self = Self {
        occupied: false,
        pinned_until_fence: 0,
        last_used_tick: 0,
    };
}

/// Bounded fence-pinned LRU cache proving no slot with `pinned_until_fence > completed_fence`
/// can ever be evicted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FencePinnedLruModel<const SLOTS: usize> {
    slots: [LruSlotEntry; SLOTS],
}

impl<const SLOTS: usize> Default for FencePinnedLruModel<SLOTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const SLOTS: usize> FencePinnedLruModel<SLOTS> {
    /// Creates an empty fence-pinned LRU cache with `SLOTS` entries.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [LruSlotEntry::EMPTY; SLOTS],
        }
    }

    /// Inserts or updates `slot`, raising its fence pin monotonically to `max(old, fence)`.
    pub fn pin_slot(
        &mut self,
        slot: usize,
        pinned_until_fence: u64,
        last_used_tick: u64,
    ) -> Result<(), RenderProofError> {
        if slot >= SLOTS {
            return Err(RenderProofError::IndexOutOfBounds {
                index: slot,
                capacity: SLOTS,
            });
        }
        let prev_pin = if self.slots[slot].occupied {
            self.slots[slot].pinned_until_fence
        } else {
            0
        };
        let effective_pin = if prev_pin > pinned_until_fence {
            prev_pin
        } else {
            pinned_until_fence
        };
        self.slots[slot] = LruSlotEntry {
            occupied: true,
            pinned_until_fence: effective_pin,
            last_used_tick,
        };
        Ok(())
    }

    /// Evicts the least-recently-used occupied slot whose `pinned_until_fence <= completed_fence`.
    ///
    /// Returns `Some((slot_index, evicted_pinned_fence))` or `None` when every occupied slot is
    /// still pinned past `completed_fence`.
    pub fn try_evict_lru(&mut self, completed_fence: u64) -> Option<(usize, u64)> {
        let mut best_idx: Option<usize> = None;
        let mut best_tick = 0u64;
        let mut i = 0;
        while i < SLOTS {
            let entry = self.slots[i];
            if entry.occupied && entry.pinned_until_fence <= completed_fence {
                match best_idx {
                    None => {
                        best_idx = Some(i);
                        best_tick = entry.last_used_tick;
                    }
                    Some(_) if entry.last_used_tick < best_tick => {
                        best_idx = Some(i);
                        best_tick = entry.last_used_tick;
                    }
                    Some(_) => {}
                }
            }
            i += 1;
        }
        let idx = best_idx?;
        let evicted_pin = self.slots[idx].pinned_until_fence;
        self.slots[idx] = LruSlotEntry::EMPTY;
        Some((idx, evicted_pin))
    }

    /// Returns the number of currently occupied slots.
    #[must_use]
    pub fn occupied_count(&self) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < SLOTS {
            if self.slots[i].occupied {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Returns `true` iff every occupied slot has `pinned_until_fence > completed_fence`.
    #[must_use]
    pub fn all_occupied_pinned_past(&self, completed_fence: u64) -> bool {
        let mut i = 0;
        while i < SLOTS {
            let entry = self.slots[i];
            if entry.occupied && entry.pinned_until_fence <= completed_fence {
                return false;
            }
            i += 1;
        }
        true
    }
}

/// Exact VRPT ray-budget allocator conserving `sum(allocated) == total_budget` (G32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VrptRayBudgetModel;

impl VrptRayBudgetModel {
    /// Sequentially satisfies pass ray requests up to `total_budget`, returning `(granted, reserve)`.
    ///
    /// Guarantees `sum(granted) + reserve == total_budget` and `granted[i] <= requests[i]`.
    #[must_use]
    pub fn allocate_with_caps<const PASSES: usize>(
        total_budget: u32,
        requests: [u32; PASSES],
    ) -> ([u32; PASSES], u32) {
        let mut granted = [0u32; PASSES];
        let mut remaining = total_budget;
        let mut i = 0;
        while i < PASSES {
            let req = requests[i];
            let take = if req < remaining { req } else { remaining };
            granted[i] = take;
            remaining -= take;
            i += 1;
        }
        (granted, remaining)
    }

    /// Distributes `total_budget` across `PASSES` proportionally to `weights`, assigning any
    /// integer-division remainder to the first pass so `sum(allocated) == total_budget` holds
    /// exactly even when all weights are zero.
    #[must_use]
    pub fn allocate_exact_proportional<const PASSES: usize>(
        total_budget: u32,
        weights: [u32; PASSES],
    ) -> [u32; PASSES] {
        let mut out = [0u32; PASSES];
        if PASSES == 0 {
            return out;
        }
        let mut weight_sum = 0u64;
        let mut i = 0;
        while i < PASSES {
            weight_sum = weight_sum.saturating_add(u64::from(weights[i]));
            i += 1;
        }
        if weight_sum == 0 {
            out[0] = total_budget;
            return out;
        }

        let mut remaining = total_budget;
        let mut j = 0;
        while j < PASSES {
            let share = (u64::from(total_budget) * u64::from(weights[j])) / weight_sum;
            #[allow(clippy::cast_possible_truncation)]
            let share_u32 = share as u32;
            let take = if share_u32 <= remaining {
                share_u32
            } else {
                remaining
            };
            out[j] = take;
            remaining -= take;
            j += 1;
        }

        out[0] = out[0].saturating_add(remaining);
        out
    }
}

/// Overflow-free integer ceiling division matching `ef-gpu-ecs-swarms::ceil_div_checked`.
#[must_use]
pub const fn ceil_div_checked(count: u32, workgroup_size: u32) -> Option<u32> {
    if workgroup_size == 0 {
        return None;
    }
    let q = count / workgroup_size;
    let r = count % workgroup_size;
    Some(if r == 0 { q } else { q + 1 })
}

/// Bounded GPU ECS live-entity counter paired with checked `ceil_div(n, 64)` dispatch sizing (G33).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuEcsSwarmCounter {
    capacity: u32,
    live_count: u32,
}

impl GpuEcsSwarmCounter {
    /// Creates an empty GPU ECS swarm counter bounded at `capacity`.
    #[must_use]
    pub const fn new(capacity: u32) -> Self {
        Self {
            capacity,
            live_count: 0,
        }
    }

    /// Spawns `count` entities atomically, failing closed if `live_count + count > capacity`.
    pub fn spawn(&mut self, count: u32) -> Result<u32, RenderProofError> {
        let next = self
            .live_count
            .checked_add(count)
            .filter(|&total| total <= self.capacity)
            .ok_or(RenderProofError::SwarmCapacityExceeded {
                capacity: self.capacity,
            })?;
        self.live_count = next;
        Ok(next)
    }

    /// Despawns `count` entities atomically, failing closed on underflow.
    pub fn despawn(&mut self, count: u32) -> Result<u32, RenderProofError> {
        let next = self
            .live_count
            .checked_sub(count)
            .ok_or(RenderProofError::SwarmUnderflow)?;
        self.live_count = next;
        Ok(next)
    }

    /// Configured maximum live entity capacity.
    #[must_use]
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Currently live entities (`<= capacity`).
    #[must_use]
    pub const fn live_count(&self) -> u32 {
        self.live_count
    }

    /// Indirect compute workgroup count for [`GPU_ECS_WORKGROUP_SIZE_1D`].
    #[must_use]
    pub const fn dispatch_groups(&self) -> u32 {
        match ceil_div_checked(self.live_count, GPU_ECS_WORKGROUP_SIZE_1D) {
            Some(groups) => groups,
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshlet_page_pool_enforces_64k_bounds_and_conserves_capacity() {
        let mut pool: MeshletPagePool<4> = MeshletPagePool::new();
        assert_eq!(pool.alloc_in_page(0, 40_000), Ok(0));
        assert_eq!(pool.alloc_in_page(0, 25_536), Ok(40_000));
        assert_eq!(
            pool.alloc_in_page(0, 1),
            Err(RenderProofError::PageOverflow { page_index: 0 })
        );
        assert_eq!(
            MeshletPagePool::<4>::checked_pool_offset(0, CLUSTER_PAGE_BYTES),
            None
        );
        assert_eq!(
            pool.total_used_bytes() + pool.total_free_bytes(),
            MeshletPagePool::<4>::total_capacity_bytes()
        );
        assert_eq!(pool.free_in_page(0, 10_000), Ok(()));
        assert_eq!(pool.page_used_bytes(0), Some(55_536));
    }

    #[test]
    fn streaming_budget_ledger_caps_desktop_and_mobile_uploads() {
        let mut desktop = StreamingBudgetLedger::new_desktop();
        assert_eq!(desktop.cap_bytes(), 4 * 1024 * 1024);
        assert!(desktop.try_upload(3 * 1024 * 1024).is_ok());
        assert!(desktop.try_upload(2 * 1024 * 1024).is_err());
        assert_eq!(desktop.deferred_count(), 1);
        assert_eq!(
            desktop.uploaded_bytes() + desktop.remaining_bytes(),
            desktop.cap_bytes()
        );

        let mut mobile = StreamingBudgetLedger::new_mobile();
        assert_eq!(mobile.cap_bytes(), 1_536 * 1024);
        assert!(mobile.try_upload(1_536 * 1024).is_ok());
        assert!(mobile.try_upload(1).is_err());
        mobile.reset_frame();
        assert_eq!(mobile.uploaded_bytes(), 0);
    }

    #[test]
    fn fence_pinned_lru_evicts_oldest_unpinned_only() {
        let mut lru: FencePinnedLruModel<3> = FencePinnedLruModel::new();
        lru.pin_slot(0, 10, 5).expect("pin 0");
        lru.pin_slot(1, 20, 1).expect("pin 1");
        lru.pin_slot(2, 10, 2).expect("pin 2");
        assert_eq!(lru.try_evict_lru(9), None);
        assert!(lru.all_occupied_pinned_past(9));
        // At fence 10, slot 2 (tick 2) is older than slot 0 (tick 5); slot 1 stays pinned.
        assert_eq!(lru.try_evict_lru(10), Some((2, 10)));
        assert_eq!(lru.try_evict_lru(10), Some((0, 10)));
        assert_eq!(lru.try_evict_lru(10), None);
        assert_eq!(lru.occupied_count(), 1);
    }

    #[test]
    fn vrpt_ray_budget_conserves_exact_total() {
        let (granted, reserve) = VrptRayBudgetModel::allocate_with_caps(100, [40, 35, 50, 10]);
        assert_eq!(granted, [40, 35, 25, 0]);
        assert_eq!(reserve, 0);
        assert_eq!(granted.iter().sum::<u32>() + reserve, 100);

        let prop = VrptRayBudgetModel::allocate_exact_proportional(101, [1, 2, 1, 0]);
        assert_eq!(prop.iter().sum::<u32>(), 101);
        let zero = VrptRayBudgetModel::allocate_exact_proportional(50, [0, 0, 0, 0]);
        assert_eq!(zero, [50, 0, 0, 0]);
    }

    #[test]
    fn gpu_ecs_swarm_counter_bounds_and_ceil_div() {
        let mut swarm = GpuEcsSwarmCounter::new(130);
        assert_eq!(swarm.dispatch_groups(), 0);
        assert_eq!(swarm.spawn(65), Ok(65));
        assert_eq!(swarm.dispatch_groups(), 2);
        assert_eq!(
            swarm.spawn(66),
            Err(RenderProofError::SwarmCapacityExceeded { capacity: 130 })
        );
        assert_eq!(swarm.despawn(1), Ok(64));
        assert_eq!(swarm.dispatch_groups(), 1);
        assert_eq!(ceil_div_checked(u32::MAX, 64), Some(67_108_864));
        assert_eq!(ceil_div_checked(10, 0), None);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_meshlet_page_offset_bounds() {
        const PAGES: usize = 4;
        let mut pool: MeshletPagePool<PAGES> = MeshletPagePool::new();
        let page_idx = (kani::any::<u8>() as usize) % PAGES;
        let bytes_a = u64::from(kani::any::<u32>());
        let bytes_b = u64::from(kani::any::<u32>());
        let local_probe = u64::from(kani::any::<u32>());

        // Out-of-bounds page index and out-of-page local offset always fail closed.
        assert_eq!(
            pool.alloc_in_page(PAGES, 1),
            Err(RenderProofError::IndexOutOfBounds {
                index: PAGES,
                capacity: PAGES
            })
        );
        assert_eq!(
            MeshletPagePool::<PAGES>::checked_pool_offset(page_idx, CLUSTER_PAGE_BYTES),
            None
        );

        let checked = MeshletPagePool::<PAGES>::checked_pool_offset(page_idx, local_probe);
        if local_probe < CLUSTER_PAGE_BYTES {
            let page_base = (page_idx as u64) * CLUSTER_PAGE_BYTES;
            assert_eq!(checked, Some(page_base + local_probe));
        } else {
            assert_eq!(checked, None);
        }

        let snap_a = pool;
        match pool.alloc_in_page(page_idx, bytes_a) {
            Ok(abs_offset) => {
                let page_base = (page_idx as u64) * CLUSTER_PAGE_BYTES;
                assert!(abs_offset >= page_base);
                assert!(abs_offset <= page_base + CLUSTER_PAGE_BYTES);
                assert_eq!(pool.page_used_bytes(page_idx), Some(bytes_a));
            }
            Err(RenderProofError::PageOverflow { page_index }) => {
                assert_eq!(page_index, page_idx);
                assert!(bytes_a > CLUSTER_PAGE_BYTES);
                let mut k = 0;
                while k < PAGES {
                    assert_eq!(pool.page_used_bytes(k), snap_a.page_used_bytes(k));
                    k += 1;
                }
            }
            Err(_) => unreachable!(),
        }
        assert_eq!(
            pool.total_used_bytes() + pool.total_free_bytes(),
            MeshletPagePool::<PAGES>::total_capacity_bytes()
        );

        let snap_b = pool;
        if let Ok(abs_offset_b) = pool.alloc_in_page(page_idx, bytes_b) {
            let page_base = (page_idx as u64) * CLUSTER_PAGE_BYTES;
            assert!(abs_offset_b >= page_base);
            assert!(abs_offset_b <= page_base + CLUSTER_PAGE_BYTES);
            assert!(pool.page_used_bytes(page_idx).unwrap_or(u64::MAX) <= CLUSTER_PAGE_BYTES);
        } else {
            let mut k = 0;
            while k < PAGES {
                assert_eq!(pool.page_used_bytes(k), snap_b.page_used_bytes(k));
                k += 1;
            }
        }
        assert_eq!(
            pool.total_used_bytes() + pool.total_free_bytes(),
            MeshletPagePool::<PAGES>::total_capacity_bytes()
        );

        if let Some(used) = pool.page_used_bytes(page_idx) {
            assert!(pool.free_in_page(page_idx, used).is_ok());
            assert_eq!(pool.page_used_bytes(page_idx), Some(0));
            assert_eq!(
                pool.total_free_bytes(),
                MeshletPagePool::<PAGES>::total_capacity_bytes()
            );
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn verify_streaming_budget_conservation() {
        let is_mobile: bool = kani::any();
        let mut ledger = if is_mobile {
            StreamingBudgetLedger::new_mobile()
        } else {
            StreamingBudgetLedger::new_desktop()
        };
        let cap = ledger.cap_bytes();
        assert_eq!(
            cap,
            if is_mobile {
                MOBILE_UPLOAD_BUDGET_BYTES
            } else {
                DESKTOP_UPLOAD_BUDGET_BYTES
            }
        );

        let reqs: [u64; 3] = [kani::any(), kani::any(), kani::any()];
        let mut i = 0;
        while i < 3 {
            let before_uploaded = ledger.uploaded_bytes();
            let before_deferred = ledger.deferred_count();
            match ledger.try_upload(reqs[i]) {
                Ok(after) => {
                    assert_eq!(after, before_uploaded + reqs[i]);
                    assert!(after <= cap);
                    assert_eq!(ledger.deferred_count(), before_deferred);
                }
                Err(RenderProofError::BudgetExceeded { cap_bytes }) => {
                    assert_eq!(cap_bytes, cap);
                    assert_eq!(ledger.uploaded_bytes(), before_uploaded);
                    assert_eq!(ledger.deferred_count(), before_deferred + 1);
                    assert!(
                        before_uploaded
                            .checked_add(reqs[i])
                            .is_none_or(|sum| sum > cap)
                    );
                }
                Err(_) => unreachable!(),
            }
            assert!(ledger.uploaded_bytes() <= cap);
            assert_eq!(ledger.uploaded_bytes() + ledger.remaining_bytes(), cap);
            i += 1;
        }

        ledger.reset_frame();
        assert_eq!(ledger.uploaded_bytes(), 0);
        assert_eq!(ledger.remaining_bytes(), cap);
        assert_eq!(ledger.deferred_count(), 0);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_fence_pinned_lru_no_uaf() {
        const SLOTS: usize = 4;
        let mut lru: FencePinnedLruModel<SLOTS> = FencePinnedLruModel::new();
        let completed_fence: u64 = kani::any();

        let mut i = 0;
        while i < SLOTS {
            let pin: u64 = kani::any();
            let tick: u64 = kani::any();
            assert!(lru.pin_slot(i, pin, tick).is_ok());
            i += 1;
        }
        assert_eq!(lru.occupied_count(), SLOTS);

        let mut evicted_total = 0usize;
        let mut step = 0;
        while step < SLOTS {
            match lru.try_evict_lru(completed_fence) {
                Some((idx, evicted_pin)) => {
                    assert!(idx < SLOTS);
                    // Core safety invariant: never evict a slot pinned past completed_fence.
                    assert!(evicted_pin <= completed_fence);
                    evicted_total += 1;
                }
                None => {
                    assert!(lru.all_occupied_pinned_past(completed_fence));
                }
            }
            assert_eq!(lru.occupied_count() + evicted_total, SLOTS);
            step += 1;
        }
        assert!(lru.all_occupied_pinned_past(completed_fence));
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_vrpt_ray_budget_conservation() {
        // 1. Full u32 cap-based allocator conservation (zero division).
        let total_budget: u32 = kani::any();
        let requests = [
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
        ];
        let (granted, reserve) = VrptRayBudgetModel::allocate_with_caps(total_budget, requests);
        let mut sum = 0u64;
        let mut i = 0;
        while i < 4 {
            assert!(granted[i] <= requests[i]);
            sum += u64::from(granted[i]);
            i += 1;
        }
        assert_eq!(sum + u64::from(reserve), u64::from(total_budget));

        // 2. Exact proportional allocator conservation (bounded u8/4-bit domain for fast CBMC).
        let prop_budget = u32::from(kani::any::<u8>());
        let weights = [
            u32::from(kani::any::<u8>() & 0x0f),
            u32::from(kani::any::<u8>() & 0x0f),
            u32::from(kani::any::<u8>() & 0x0f),
            u32::from(kani::any::<u8>() & 0x0f),
        ];
        let alloc = VrptRayBudgetModel::allocate_exact_proportional(prop_budget, weights);
        let mut prop_sum = 0u64;
        let mut j = 0;
        while j < 4 {
            assert!(alloc[j] <= prop_budget);
            prop_sum += u64::from(alloc[j]);
            j += 1;
        }
        assert_eq!(prop_sum, u64::from(prop_budget));
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn verify_gpu_ecs_live_counter_and_dispatch_bounds() {
        let capacity: u32 = kani::any();
        let spawn_a: u32 = kani::any();
        let despawn_a: u32 = kani::any();
        let spawn_b: u32 = kani::any();

        let mut swarm = GpuEcsSwarmCounter::new(capacity);
        assert_eq!(swarm.live_count(), 0);
        assert_eq!(swarm.dispatch_groups(), 0);

        let snap_1 = swarm;
        if let Ok(after) = swarm.spawn(spawn_a) {
            assert_eq!(after, spawn_a);
            assert!(after <= capacity);
        } else {
            assert_eq!(swarm, snap_1);
        }

        let snap_2 = swarm;
        if let Ok(after) = swarm.despawn(despawn_a) {
            assert_eq!(after, snap_2.live_count() - despawn_a);
            assert!(after <= capacity);
        } else {
            assert!(despawn_a > snap_2.live_count());
            assert_eq!(swarm, snap_2);
        }

        let snap_3 = swarm;
        if let Ok(after) = swarm.spawn(spawn_b) {
            assert!(after <= capacity);
            assert_eq!(
                u64::from(after),
                u64::from(snap_3.live_count()) + u64::from(spawn_b)
            );
        } else {
            assert_eq!(swarm, snap_3);
        }

        // Verify checked ceil_div(live, 64) is exact, covering, and minimal over full u32.
        let live = swarm.live_count();
        let groups = swarm.dispatch_groups();
        assert_eq!(ceil_div_checked(live, 0), None);
        assert_eq!(groups == 0, live == 0);
        assert!(u64::from(groups) * u64::from(GPU_ECS_WORKGROUP_SIZE_1D) >= u64::from(live));
        if groups > 0 {
            assert!(u64::from(groups - 1) * u64::from(GPU_ECS_WORKGROUP_SIZE_1D) < u64::from(live));
        }
    }
}
