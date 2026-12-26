//! Async asset streaming residency handle with packed `(generation, flags)` atomics.
//!
//! Prevents stale/use-after-free reads and ABA races across slot recycles by
//! guarding every publish, read, and recycle with a strictly monotonic
//! generation counter packed into a single `AtomicU64`.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, AtomicU64, Mutex, Ordering, TaskWaker, lock_unpoisoned};

const READY_BIT: u64 = 1 << 0;
const LOADING_BIT: u64 = 1 << 1;
const GEN_SHIFT: u32 = 2;
const MAX_GENERATION: u64 = u64::MAX >> GEN_SHIFT;

/// Errors produced by asset streaming residency operations.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetStreamError {
    #[error("asset residency generation counter exhausted")]
    GenerationOverflow,
    #[error("asset slot is already loading or resident")]
    SlotBusy,
    #[error("stale asset handle generation {expected_gen} (current {current_gen})")]
    StaleHandle { expected_gen: u64, current_gen: u64 },
}

/// Generation-tagged residency handle handed to loaders and render consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetHandle {
    pub asset_id: u32,
    pub generation: u64,
}

/// Published asset payload stored inside a resident slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPayload {
    pub asset_id: u32,
    pub generation: u64,
    pub version_tag: u64,
}

/// Snapshot of runtime counters for an asset residency slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetStreamMetrics {
    pub generation: u64,
    pub ready: bool,
    pub loading: bool,
    pub loads_started: u64,
    pub publishes_succeeded: u64,
    pub reads_succeeded: u64,
    pub stale_rejections: u64,
    pub recycles: u64,
}

/// Packs `(generation, ready, loading)` into a single `u64` state word.
pub fn pack_residency_state(
    generation: u64,
    ready: bool,
    loading: bool,
) -> Result<u64, AssetStreamError> {
    if generation == 0 || generation > MAX_GENERATION {
        return Err(AssetStreamError::GenerationOverflow);
    }
    let mut word = generation << GEN_SHIFT;
    if ready {
        word |= READY_BIT;
    }
    if loading {
        word |= LOADING_BIT;
    }
    Ok(word)
}

/// Unpacks a `u64` residency word into `(generation, ready, loading)`.
pub fn unpack_residency_state(word: u64) -> (u64, bool, bool) {
    let generation = word >> GEN_SHIFT;
    let ready = (word & READY_BIT) != 0;
    let loading = (word & LOADING_BIT) != 0;
    (generation, ready, loading)
}

#[derive(Debug)]
struct AssetResidencyInner {
    packed_state: AtomicU64,
    payload: Mutex<Option<AssetPayload>>,
    ready_waker: TaskWaker,
    loads_started: AtomicU64,
    publishes_succeeded: AtomicU64,
    reads_succeeded: AtomicU64,
    stale_rejections: AtomicU64,
    recycles: AtomicU64,
}

/// Shared concurrent loader / render consumer residency slot.
#[derive(Debug, Clone)]
pub struct AssetResidencySlot {
    inner: Arc<AssetResidencyInner>,
}

impl AssetResidencySlot {
    /// Creates a new idle residency slot starting at generation `1`.
    pub fn new() -> Self {
        let initial = pack_residency_state(1, false, false).unwrap_or(1 << GEN_SHIFT);
        Self {
            inner: Arc::new(AssetResidencyInner {
                packed_state: AtomicU64::new(initial),
                payload: Mutex::new(None),
                ready_waker: TaskWaker::new(),
                loads_started: AtomicU64::new(0),
                publishes_succeeded: AtomicU64::new(0),
                reads_succeeded: AtomicU64::new(0),
                stale_rejections: AtomicU64::new(0),
                recycles: AtomicU64::new(0),
            }),
        }
    }

    /// Returns the unpacked `(generation, ready, loading)` state word.
    pub fn state(&self) -> (u64, bool, bool) {
        unpack_residency_state(self.inner.packed_state.load(Ordering::Acquire))
    }

    /// Claims the current idle generation for loading `asset_id`.
    pub fn begin_load(&self, asset_id: u32) -> Result<AssetHandle, AssetStreamError> {
        let current = self.inner.packed_state.load(Ordering::Acquire);
        let (generation, ready, loading) = unpack_residency_state(current);
        if ready || loading {
            return Err(AssetStreamError::SlotBusy);
        }
        let next = pack_residency_state(generation, false, true)?;
        if self
            .inner
            .packed_state
            .compare_exchange(current, next, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AssetStreamError::SlotBusy);
        }
        self.inner.loads_started.fetch_add(1, Ordering::Relaxed);
        Ok(AssetHandle {
            asset_id,
            generation,
        })
    }

    /// Publishes a loaded payload for `handle` if its generation is still active.
    pub fn publish(&self, handle: AssetHandle, version_tag: u64) -> Result<(), AssetStreamError> {
        let current = self.inner.packed_state.load(Ordering::Acquire);
        let (current_gen, ready, loading) = unpack_residency_state(current);
        if current_gen != handle.generation || !loading || ready {
            self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
            return Err(AssetStreamError::StaleHandle {
                expected_gen: handle.generation,
                current_gen,
            });
        }

        let payload = AssetPayload {
            asset_id: handle.asset_id,
            generation: handle.generation,
            version_tag,
        };
        let committed = {
            let mut guard = lock_unpoisoned(&self.inner.payload);
            // Re-check inside lock so a recycled generation can never be overwritten.
            let latest = self.inner.packed_state.load(Ordering::Acquire);
            let (latest_gen, latest_ready, latest_loading) = unpack_residency_state(latest);
            if latest_gen != handle.generation || !latest_loading || latest_ready {
                Err(AssetStreamError::StaleHandle {
                    expected_gen: handle.generation,
                    current_gen: latest_gen,
                })
            } else {
                let next = pack_residency_state(handle.generation, true, false)?;
                *guard = Some(payload);
                match self.inner.packed_state.compare_exchange(
                    latest,
                    next,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => Ok(()),
                    Err(observed) => Err(AssetStreamError::StaleHandle {
                        expected_gen: handle.generation,
                        current_gen: unpack_residency_state(observed).0,
                    }),
                }
            }
        };

        match committed {
            Ok(()) => {
                self.inner
                    .publishes_succeeded
                    .fetch_add(1, Ordering::Relaxed);
                self.inner.ready_waker.wake();
                Ok(())
            }
            Err(err) => {
                self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
                Err(err)
            }
        }
    }

    /// Attempts to read the payload matching `handle`. Returns `None` if not ready or stale.
    pub fn try_read(&self, handle: AssetHandle) -> Option<AssetPayload> {
        let word = self.inner.packed_state.load(Ordering::Acquire);
        let (gen_now, ready, _) = unpack_residency_state(word);
        if gen_now != handle.generation {
            self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        if !ready {
            return None;
        }

        let guard = lock_unpoisoned(&self.inner.payload);
        let payload = (*guard)?;
        if payload.generation != handle.generation || payload.asset_id != handle.asset_id {
            self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let recheck = self.inner.packed_state.load(Ordering::Acquire);
        let (gen_after, ready_after, _) = unpack_residency_state(recheck);
        if gen_after != handle.generation || !ready_after {
            self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        self.inner.reads_succeeded.fetch_add(1, Ordering::Relaxed);
        Some(payload)
    }

    /// Recycles the slot from `expected_gen` to `expected_gen + 1` in idle state.
    ///
    /// Returns the new idle generation number, or `Err(StaleHandle)` if another
    /// thread already recycled past `expected_gen`.
    pub fn recycle(&self, expected_gen: u64) -> Result<u64, AssetStreamError> {
        let next_gen = expected_gen
            .checked_add(1)
            .ok_or(AssetStreamError::GenerationOverflow)?;
        let next_word = pack_residency_state(next_gen, false, false)?;

        let result = {
            let mut guard = lock_unpoisoned(&self.inner.payload);
            let current = self.inner.packed_state.load(Ordering::Acquire);
            let (current_gen, _, _) = unpack_residency_state(current);
            if current_gen != expected_gen {
                Err(current_gen)
            } else {
                *guard = None;
                self.inner
                    .packed_state
                    .compare_exchange(current, next_word, Ordering::AcqRel, Ordering::Acquire)
                    .map_err(|observed| unpack_residency_state(observed).0)
            }
        };

        match result {
            Ok(_) => {
                self.inner.recycles.fetch_add(1, Ordering::Relaxed);
                self.inner.ready_waker.wake();
                Ok(next_gen)
            }
            Err(current_gen) => {
                self.inner.stale_rejections.fetch_add(1, Ordering::Relaxed);
                Err(AssetStreamError::StaleHandle {
                    expected_gen,
                    current_gen,
                })
            }
        }
    }

    /// Asynchronously waits until `handle` becomes resident or is invalidated by a recycle.
    pub fn wait_ready(&self, handle: AssetHandle) -> WaitReadyFuture<'_> {
        WaitReadyFuture { slot: self, handle }
    }

    /// Captures an atomic metrics snapshot for this residency slot.
    pub fn metrics(&self) -> AssetStreamMetrics {
        let (generation, ready, loading) = self.state();
        AssetStreamMetrics {
            generation,
            ready,
            loading,
            loads_started: self.inner.loads_started.load(Ordering::Relaxed),
            publishes_succeeded: self.inner.publishes_succeeded.load(Ordering::Relaxed),
            reads_succeeded: self.inner.reads_succeeded.load(Ordering::Relaxed),
            stale_rejections: self.inner.stale_rejections.load(Ordering::Relaxed),
            recycles: self.inner.recycles.load(Ordering::Relaxed),
        }
    }
}

impl Default for AssetResidencySlot {
    fn default() -> Self {
        Self::new()
    }
}

/// Future returned by [`AssetResidencySlot::wait_ready`].
#[derive(Debug)]
pub struct WaitReadyFuture<'a> {
    slot: &'a AssetResidencySlot,
    handle: AssetHandle,
}

impl Future for WaitReadyFuture<'_> {
    type Output = Result<AssetPayload, AssetStreamError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(payload) = self.slot.try_read(self.handle) {
            return Poll::Ready(Ok(payload));
        }
        let (current_gen, _, _) = self.slot.state();
        if current_gen != self.handle.generation {
            return Poll::Ready(Err(AssetStreamError::StaleHandle {
                expected_gen: self.handle.generation,
                current_gen,
            }));
        }

        self.slot.inner.ready_waker.register(cx.waker());

        if let Some(payload) = self.slot.try_read(self.handle) {
            return Poll::Ready(Ok(payload));
        }
        let (current_gen, _, _) = self.slot.state();
        if current_gen != self.handle.generation {
            return Poll::Ready(Err(AssetStreamError::StaleHandle {
                expected_gen: self.handle.generation,
                current_gen,
            }));
        }
        Poll::Pending
    }
}
