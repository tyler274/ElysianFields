//! Fence-pinned LRU physical VRAM tile pool eviction with fail-closed
//! `PoolExhausted` semantics and explicit use-after-free invariant auditing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::StreamingError;
use crate::virtual_texture::{PageKey, PhysicalSlot};

/// Lifecycle state of a single physical tile pool slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotState {
    /// Slot holds no page and is available for immediate allocation.
    Free,
    /// Slot holds a resident page that may be evicted once `completed_fence >= pinned_until_fence`.
    Resident,
}

/// Metadata record owned by one slot inside [`FencePinnedLruPool`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SlotRecord {
    state: SlotState,
    generation: u32,
    page: Option<PageKey>,
    pinned_until_fence: u64,
    last_used_frame: u64,
    last_used_seq: u64,
}

/// Record describing one slot reclaimed during [`FencePinnedLruPool::evict_lru`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvictedSlot {
    /// Reclaimed slot index.
    pub slot_index: u32,
    /// Generation tag before eviction (now invalidated for stale handles).
    pub generation_before: u32,
    /// New generation tag assigned after eviction.
    pub generation_after: u32,
    /// Virtual page evicted from the slot.
    pub page: PageKey,
    /// Frame when the page was most recently touched.
    pub last_used_frame: u64,
    /// Fence pin value that was proven `<= completed_fence` at eviction time.
    pub pinned_until_fence: u64,
    /// Completed GPU fence value that authorized the eviction.
    pub evicted_at_fence: u64,
}

/// Deterministic fence-pinned LRU physical slot pool for virtual textures.
///
/// Safety invariant: no slot with `pinned_until_fence > completed_fence` may ever
/// be evicted. If insufficient unpinned slots exist, eviction fails closed with
/// [`StreamingError::PoolExhausted`] without mutating the pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FencePinnedLruPool {
    slots: Vec<SlotRecord>,
    page_to_slot: BTreeMap<PageKey, u32>,
    next_access_seq: u64,
    eviction_log: Vec<EvictedSlot>,
}

impl FencePinnedLruPool {
    /// Allocate a new empty pool with `capacity` physical slots.
    pub fn new(capacity: u32) -> Result<Self, StreamingError> {
        if capacity == 0 {
            return Err(StreamingError::InvalidTextureConfig {
                reason: "LRU pool capacity must be non-zero".to_owned(),
            });
        }
        let slots = (0..capacity)
            .map(|_| SlotRecord {
                state: SlotState::Free,
                generation: 1,
                page: None,
                pinned_until_fence: 0,
                last_used_frame: 0,
                last_used_seq: 0,
            })
            .collect();
        Ok(Self {
            slots,
            page_to_slot: BTreeMap::new(),
            next_access_seq: 1,
            eviction_log: Vec::new(),
        })
    }

    /// Total physical slot capacity.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.slots.len() as u32
    }

    /// Count of currently free slots.
    #[must_use]
    pub fn free_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| s.state == SlotState::Free)
            .count()
    }

    /// Count of currently occupied resident slots.
    #[must_use]
    pub fn occupied_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| s.state == SlotState::Resident)
            .count()
    }

    /// Count of occupied slots strictly pinned beyond `completed_fence`.
    #[must_use]
    pub fn pinned_count(&self, completed_fence: u64) -> usize {
        self.slots
            .iter()
            .filter(|s| s.state == SlotState::Resident && s.pinned_until_fence > completed_fence)
            .count()
    }

    /// Count of occupied slots eligible for eviction at `completed_fence`.
    #[must_use]
    pub fn evictable_count(&self, completed_fence: u64) -> usize {
        self.slots
            .iter()
            .filter(|s| s.state == SlotState::Resident && s.pinned_until_fence <= completed_fence)
            .count()
    }

    /// Read the current fence pin deadline for a valid live slot.
    pub fn slot_pinned_fence(&self, slot: PhysicalSlot) -> Result<u64, StreamingError> {
        let rec = self.get_live_record(slot)?;
        Ok(rec.pinned_until_fence)
    }

    /// Look up the live physical slot assigned to `page`, if resident.
    #[must_use]
    pub fn slot_for_page(&self, page: PageKey) -> Option<PhysicalSlot> {
        let &slot_index = self.page_to_slot.get(&page)?;
        let rec = self.slots.get(slot_index as usize)?;
        (rec.state == SlotState::Resident && rec.page == Some(page))
            .then_some(PhysicalSlot::new(slot_index, rec.generation))
    }

    /// Allocate a free physical slot for `page`, pinning it until `initial_fence`.
    /// Fails closed with [`StreamingError::PoolExhausted`] if no free slot exists.
    pub fn allocate_slot(
        &mut self,
        page: PageKey,
        frame: u64,
        initial_fence: u64,
    ) -> Result<PhysicalSlot, StreamingError> {
        if let Some(&existing_slot) = self.page_to_slot.get(&page) {
            return Err(StreamingError::DuplicateResidentPage {
                page,
                existing_slot,
                duplicate_slot: existing_slot,
            });
        }

        let Some(idx) = self.slots.iter().position(|s| s.state == SlotState::Free) else {
            return Err(StreamingError::PoolExhausted {
                needed_slots: 1,
                free_slots: 0,
                evictable_slots: self.evictable_count(initial_fence),
                pinned_slots: self.pinned_count(initial_fence),
                completed_fence: initial_fence,
            });
        };

        let seq = self.next_seq()?;
        let rec = &mut self.slots[idx];
        rec.state = SlotState::Resident;
        rec.page = Some(page);
        rec.pinned_until_fence = initial_fence;
        rec.last_used_frame = frame;
        rec.last_used_seq = seq;
        let handle = PhysicalSlot::new(idx as u32, rec.generation);
        let _ = self.page_to_slot.insert(page, idx as u32);
        Ok(handle)
    }

    /// Monotonically extend the GPU fence pin deadline on a live slot.
    pub fn pin_slot(&mut self, slot: PhysicalSlot, fence: u64) -> Result<u64, StreamingError> {
        let rec = self.get_live_record_mut(slot)?;
        rec.pinned_until_fence = rec.pinned_until_fence.max(fence);
        Ok(rec.pinned_until_fence)
    }

    /// Record a usage touch on a live slot to refresh its LRU position.
    pub fn touch_slot(&mut self, slot: PhysicalSlot, frame: u64) -> Result<(), StreamingError> {
        let _ = self.get_live_record(slot)?;
        let seq = self.next_seq()?;
        let rec = self.get_live_record_mut(slot)?;
        rec.last_used_frame = rec.last_used_frame.max(frame);
        rec.last_used_seq = seq;
        Ok(())
    }

    /// Atomically evict exactly `needed_slots` least-recently-used unpinned slots.
    ///
    /// Strictly refuses to evict any slot where `pinned_until_fence > completed_fence`.
    /// If fewer than `needed_slots` eligible slots exist, fails closed with
    /// [`StreamingError::PoolExhausted`] and leaves the pool untouched.
    pub fn evict_lru(
        &mut self,
        completed_fence: u64,
        needed_slots: usize,
    ) -> Result<Vec<EvictedSlot>, StreamingError> {
        if needed_slots == 0 {
            return Ok(Vec::new());
        }

        let mut candidates: Vec<(u64, u64, u32)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(idx, rec)| {
                if rec.state == SlotState::Resident && rec.pinned_until_fence <= completed_fence {
                    Some((rec.last_used_frame, rec.last_used_seq, idx as u32))
                } else {
                    None
                }
            })
            .collect();

        if candidates.len() < needed_slots {
            return Err(StreamingError::PoolExhausted {
                needed_slots,
                free_slots: self.free_count(),
                evictable_slots: candidates.len(),
                pinned_slots: self.pinned_count(completed_fence),
                completed_fence,
            });
        }

        // Strict deterministic LRU order: oldest frame, oldest access sequence, lowest slot index.
        candidates.sort_unstable();
        candidates.truncate(needed_slots);

        // Pre-validate every candidate before mutating any slot so overflow fails atomically.
        for &(_frame, _seq, slot_index) in &candidates {
            let rec = &self.slots[slot_index as usize];
            if rec.page.is_none() {
                return Err(StreamingError::SlotNotOccupied { slot_index });
            }
            if rec.generation.checked_add(1).is_none() {
                return Err(StreamingError::ArithmeticOverflow {
                    context: "slot generation counter".to_owned(),
                });
            }
        }

        let mut evicted = Vec::with_capacity(needed_slots);
        for (_frame, _seq, slot_index) in candidates {
            let rec = &mut self.slots[slot_index as usize];
            let page = rec
                .page
                .take()
                .ok_or(StreamingError::SlotNotOccupied { slot_index })?;
            let generation_before = rec.generation;
            let generation_after = generation_before.checked_add(1).ok_or_else(|| {
                StreamingError::ArithmeticOverflow {
                    context: "slot generation counter".to_owned(),
                }
            })?;
            let pinned_until_fence = rec.pinned_until_fence;
            let last_used_frame = rec.last_used_frame;

            rec.state = SlotState::Free;
            rec.generation = generation_after;
            rec.pinned_until_fence = 0;
            rec.last_used_frame = 0;
            rec.last_used_seq = 0;
            let _ = self.page_to_slot.remove(&page);

            let record = EvictedSlot {
                slot_index,
                generation_before,
                generation_after,
                page,
                last_used_frame,
                pinned_until_fence,
                evicted_at_fence: completed_fence,
            };
            self.eviction_log.push(record);
            evicted.push(record);
        }

        Ok(evicted)
    }

    /// Validate that a caller-provided [`PhysicalSlot`] handle is in bounds, live,
    /// and matches the slot's current generation tag.
    pub fn verify_slot_live(&self, slot: PhysicalSlot) -> Result<(), StreamingError> {
        let _ = self.get_live_record(slot)?;
        Ok(())
    }

    /// Read-only view of all historical eviction records.
    #[must_use]
    pub fn eviction_log(&self) -> &[EvictedSlot] {
        &self.eviction_log
    }

    /// Audit the entire pool and eviction history to prove zero use-after-free violations.
    pub fn verify_no_use_after_free(&self) -> Result<(), StreamingError> {
        let mut seen_pages: BTreeMap<PageKey, u32> = BTreeMap::new();
        let mut free_count = 0_usize;
        let mut occupied_count = 0_usize;

        for (idx, rec) in self.slots.iter().enumerate() {
            let slot_index = idx as u32;
            match rec.state {
                SlotState::Free => {
                    free_count += 1;
                    if rec.page.is_some() {
                        return Err(StreamingError::UseAfterFreeDetected {
                            detail: format!("free slot {slot_index} still references a page"),
                        });
                    }
                    if rec.pinned_until_fence != 0 {
                        return Err(StreamingError::UseAfterFreeDetected {
                            detail: format!(
                                "free slot {slot_index} retains non-zero pin fence {}",
                                rec.pinned_until_fence
                            ),
                        });
                    }
                }
                SlotState::Resident => {
                    occupied_count += 1;
                    let page = rec
                        .page
                        .ok_or_else(|| StreamingError::UseAfterFreeDetected {
                            detail: format!("resident slot {slot_index} missing page key"),
                        })?;
                    if let Some(&existing_slot) = seen_pages.get(&page) {
                        return Err(StreamingError::DuplicateResidentPage {
                            page,
                            existing_slot,
                            duplicate_slot: slot_index,
                        });
                    }
                    let _ = seen_pages.insert(page, slot_index);
                    if self.page_to_slot.get(&page).copied() != Some(slot_index) {
                        return Err(StreamingError::UseAfterFreeDetected {
                            detail: format!(
                                "page_to_slot index mismatch for slot {slot_index} page {page:?}"
                            ),
                        });
                    }
                }
            }
        }

        if free_count.saturating_add(occupied_count) != self.slots.len()
            || seen_pages.len() != self.page_to_slot.len()
        {
            return Err(StreamingError::UseAfterFreeDetected {
                detail: "slot or page map conservation mismatch".to_owned(),
            });
        }

        for ev in &self.eviction_log {
            if ev.pinned_until_fence > ev.evicted_at_fence {
                return Err(StreamingError::UseAfterFreeDetected {
                    detail: format!(
                        "slot {} evicted at fence {} while pinned until {}",
                        ev.slot_index, ev.evicted_at_fence, ev.pinned_until_fence
                    ),
                });
            }
            if ev.generation_after <= ev.generation_before {
                return Err(StreamingError::UseAfterFreeDetected {
                    detail: format!(
                        "slot {} generation did not advance on eviction ({} -> {})",
                        ev.slot_index, ev.generation_before, ev.generation_after
                    ),
                });
            }
        }

        Ok(())
    }

    fn next_seq(&mut self) -> Result<u64, StreamingError> {
        let seq = self.next_access_seq;
        self.next_access_seq = self.next_access_seq.checked_add(1).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "LRU access sequence".to_owned(),
            }
        })?;
        Ok(seq)
    }

    fn get_live_record(&self, slot: PhysicalSlot) -> Result<&SlotRecord, StreamingError> {
        let capacity = self.capacity();
        let rec =
            self.slots
                .get(slot.slot_index as usize)
                .ok_or(StreamingError::SlotOutOfBounds {
                    slot_index: slot.slot_index,
                    capacity,
                })?;
        if rec.generation != slot.generation {
            return Err(StreamingError::StaleSlotGeneration {
                slot_index: slot.slot_index,
                handle_generation: slot.generation,
                current_generation: rec.generation,
            });
        }
        if rec.state != SlotState::Resident {
            return Err(StreamingError::SlotNotOccupied {
                slot_index: slot.slot_index,
            });
        }
        Ok(rec)
    }

    fn get_live_record_mut(
        &mut self,
        slot: PhysicalSlot,
    ) -> Result<&mut SlotRecord, StreamingError> {
        let capacity = self.capacity();
        let rec = self.slots.get_mut(slot.slot_index as usize).ok_or(
            StreamingError::SlotOutOfBounds {
                slot_index: slot.slot_index,
                capacity,
            },
        )?;
        if rec.generation != slot.generation {
            return Err(StreamingError::StaleSlotGeneration {
                slot_index: slot.slot_index,
                handle_generation: slot.generation,
                current_generation: rec.generation,
            });
        }
        if rec.state != SlotState::Resident {
            return Err(StreamingError::SlotNotOccupied {
                slot_index: slot.slot_index,
            });
        }
        Ok(rec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evict_lru_is_atomic_on_generation_overflow() {
        let mut pool = FencePinnedLruPool::new(2).expect("pool of 2");
        let p0 = PageKey::new(1, 0, 0, 0);
        let p1 = PageKey::new(1, 0, 1, 0);
        let s0 = pool.allocate_slot(p0, 1, 5).expect("s0");
        let s1 = pool.allocate_slot(p1, 2, 5).expect("s1");

        pool.slots[s1.slot_index as usize].generation = u32::MAX;
        let snapshot = pool.clone();

        assert!(matches!(
            pool.evict_lru(10, 2),
            Err(StreamingError::ArithmeticOverflow { .. })
        ));
        assert_eq!(pool, snapshot);
        assert!(pool.verify_slot_live(s0).is_ok());
        assert!(pool.verify_no_use_after_free().is_ok());
    }
}
