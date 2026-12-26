//! Concurrent fence-pinned LRU cache verified with Loom 0.7 (G31).
//!
//! Guarantees that no resident slot with `pinned_until_fence > completed_fence`
//! is ever evicted, and that async eviction waiters experience no lost wakeups.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, Mutex, TaskWaker, lock_unpoisoned};

/// Number of cache slots modeled in [`FencePinnedLruCache`].
pub const FENCE_LRU_SLOT_COUNT: usize = 2;

/// Errors returned by fence-pinned LRU cache operations.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FenceLruError {
    #[error("LRU slot index {index} out of bounds for capacity {capacity}")]
    InvalidSlot { index: usize, capacity: usize },
    #[error("LRU slot {index} is not currently occupied")]
    SlotEmpty { index: usize },
}

/// Record emitted whenever a slot is safely evicted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvictedSlot {
    pub slot_index: usize,
    pub pinned_until_fence: u64,
    pub evicted_at_fence: u64,
}

/// Runtime metrics snapshot for [`FencePinnedLruCache`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceLruMetrics {
    pub completed_fence: u64,
    pub occupied_count: usize,
    pub evicted_count: u64,
    pub uaf_violations: u64,
}

#[derive(Debug, Clone, Copy)]
struct SlotRecord {
    occupied: bool,
    pinned_until_fence: u64,
    last_used_tick: u64,
}

#[derive(Debug)]
struct FenceLruState {
    completed_fence: u64,
    slots: [SlotRecord; FENCE_LRU_SLOT_COUNT],
    evicted_count: u64,
    uaf_violations: u64,
}

#[derive(Debug)]
struct FenceLruInner {
    state: Mutex<FenceLruState>,
    evict_waker: TaskWaker,
}

/// Thread-safe fence-pinned LRU cache shared by GPU fence completion and async streaming eviction.
#[derive(Debug, Clone)]
pub struct FencePinnedLruCache {
    inner: Arc<FenceLruInner>,
}

impl FencePinnedLruCache {
    /// Creates a populated 2-slot cache with initial fence pins and LRU access ticks.
    pub fn new(
        initial_pins: [u64; FENCE_LRU_SLOT_COUNT],
        initial_ticks: [u64; FENCE_LRU_SLOT_COUNT],
    ) -> Self {
        let slots = [
            SlotRecord {
                occupied: true,
                pinned_until_fence: initial_pins[0],
                last_used_tick: initial_ticks[0],
            },
            SlotRecord {
                occupied: true,
                pinned_until_fence: initial_pins[1],
                last_used_tick: initial_ticks[1],
            },
        ];
        Self {
            inner: Arc::new(FenceLruInner {
                state: Mutex::new(FenceLruState {
                    completed_fence: 0,
                    slots,
                    evicted_count: 0,
                    uaf_violations: 0,
                }),
                evict_waker: TaskWaker::new(),
            }),
        }
    }

    /// Monotonically advances the GPU completed fence and wakes any waiting evictor task.
    pub fn advance_fence(&self, fence: u64) {
        {
            let mut state = lock_unpoisoned(&self.inner.state);
            if fence > state.completed_fence {
                state.completed_fence = fence;
            }
        }
        self.inner.evict_waker.wake();
    }

    /// Extends the pin fence of an occupied slot monotonically (`max(old, fence)`).
    pub fn pin_slot(&self, slot_index: usize, fence: u64, tick: u64) -> Result<u64, FenceLruError> {
        if slot_index >= FENCE_LRU_SLOT_COUNT {
            return Err(FenceLruError::InvalidSlot {
                index: slot_index,
                capacity: FENCE_LRU_SLOT_COUNT,
            });
        }
        let mut state = lock_unpoisoned(&self.inner.state);
        let slot = &mut state.slots[slot_index];
        if !slot.occupied {
            return Err(FenceLruError::SlotEmpty { index: slot_index });
        }
        if fence > slot.pinned_until_fence {
            slot.pinned_until_fence = fence;
        }
        slot.last_used_tick = tick;
        Ok(slot.pinned_until_fence)
    }

    /// Attempts to evict the least-recently-used slot with `pinned_until_fence <= completed_fence`.
    pub fn try_evict_lru(&self) -> Option<EvictedSlot> {
        let mut state = lock_unpoisoned(&self.inner.state);
        let completed = state.completed_fence;
        let mut best: Option<(usize, u64)> = None;
        for (idx, slot) in state.slots.iter().enumerate() {
            if slot.occupied && slot.pinned_until_fence <= completed {
                let replace = match best {
                    None => true,
                    Some((_, best_tick)) => slot.last_used_tick < best_tick,
                };
                if replace {
                    best = Some((idx, slot.last_used_tick));
                }
            }
        }
        let (idx, _) = best?;
        let pinned_until_fence = state.slots[idx].pinned_until_fence;
        if pinned_until_fence > completed {
            state.uaf_violations = state.uaf_violations.saturating_add(1);
            return None;
        }
        state.slots[idx].occupied = false;
        state.slots[idx].pinned_until_fence = 0;
        state.evicted_count = state.evicted_count.saturating_add(1);
        Some(EvictedSlot {
            slot_index: idx,
            pinned_until_fence,
            evicted_at_fence: completed,
        })
    }

    /// Waits asynchronously until at least one occupied slot becomes safely evictable.
    pub fn wait_and_evict(&self) -> WaitEvictFuture {
        WaitEvictFuture {
            cache: self.clone(),
        }
    }

    /// Returns a point-in-time snapshot of cache metrics.
    pub fn metrics(&self) -> FenceLruMetrics {
        let state = lock_unpoisoned(&self.inner.state);
        let occupied_count = state.slots.iter().filter(|s| s.occupied).count();
        FenceLruMetrics {
            completed_fence: state.completed_fence,
            occupied_count,
            evicted_count: state.evicted_count,
            uaf_violations: state.uaf_violations,
        }
    }
}

/// Async future returned by [`FencePinnedLruCache::wait_and_evict`].
#[derive(Debug)]
pub struct WaitEvictFuture {
    cache: FencePinnedLruCache,
}

impl Future for WaitEvictFuture {
    type Output = EvictedSlot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(evicted) = self.cache.try_evict_lru() {
            return Poll::Ready(evicted);
        }
        self.cache.inner.evict_waker.register(cx.waker());
        if let Some(evicted) = self.cache.try_evict_lru() {
            Poll::Ready(evicted)
        } else {
            Poll::Pending
        }
    }
}
