//! Dual-TLAS ping-pong buffer swap primitive verified with Loom 0.7 (G32).
//!
//! Ensures active ray-tracing readers hold a lease pinning the current front
//! TLAS while an async builder writes into the back TLAS and atomically swaps
//! once the back buffer has zero active readers.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, Mutex, TaskWaker, lock_unpoisoned};

/// Errors produced by [`DualTlasSwap`] operations.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DualTlasError {
    #[error("back TLAS buffer {back_index} still has {active_readers} active reader lease(s)")]
    BackBufferInUse {
        back_index: usize,
        active_readers: usize,
    },
}

/// Checksummed snapshot of one TLAS buffer slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlasSnapshot {
    pub buffer_index: usize,
    pub generation: u64,
    pub instance_count: u32,
    pub checksum: u64,
}

impl TlasSnapshot {
    /// Returns `true` iff the snapshot checksum matches `(buffer_index, generation, instance_count)`.
    #[must_use]
    pub const fn is_intact(&self) -> bool {
        self.checksum
            == compute_tlas_checksum(self.buffer_index, self.generation, self.instance_count)
    }
}

/// Computes a deterministic mixing checksum for a TLAS snapshot.
#[must_use]
pub const fn compute_tlas_checksum(
    buffer_index: usize,
    generation: u64,
    instance_count: u32,
) -> u64 {
    let mut h = 0x9E37_79B9_7F4A_7C15_u64;
    h ^= (buffer_index as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = h.rotate_left(17) ^ generation.wrapping_mul(0x94D0_49BB_1331_11EB);
    h.rotate_left(23) ^ (instance_count as u64).wrapping_mul(0x517C_C1B7_2722_0A95)
}

/// Snapshot of [`DualTlasSwap`] buffer conservation counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualTlasMetrics {
    pub front_index: usize,
    pub back_index: usize,
    pub active_readers: usize,
    pub swaps_committed: u64,
    pub swaps_rejected_busy: u64,
    pub front_snapshot: TlasSnapshot,
}

#[derive(Debug, Clone, Copy)]
struct TlasBuffer {
    generation: u64,
    instance_count: u32,
    checksum: u64,
    readers: usize,
}

#[derive(Debug)]
struct DualTlasState {
    front_index: usize,
    next_generation: u64,
    buffers: [TlasBuffer; 2],
    swaps_committed: u64,
    swaps_rejected_busy: u64,
}

#[derive(Debug)]
struct DualTlasInner {
    state: Mutex<DualTlasState>,
    swap_waker: TaskWaker,
}

/// Thread-safe Dual-TLAS ping-pong swap controller.
#[derive(Debug, Clone)]
pub struct DualTlasSwap {
    inner: Arc<DualTlasInner>,
}

impl DualTlasSwap {
    /// Creates a Dual-TLAS pair initialized with front buffer `0` at generation `1`.
    pub fn new(initial_instances: u32) -> Self {
        let initial_checksum = compute_tlas_checksum(0, 1, initial_instances);
        let back_checksum = compute_tlas_checksum(1, 0, 0);
        Self {
            inner: Arc::new(DualTlasInner {
                state: Mutex::new(DualTlasState {
                    front_index: 0,
                    next_generation: 2,
                    buffers: [
                        TlasBuffer {
                            generation: 1,
                            instance_count: initial_instances,
                            checksum: initial_checksum,
                            readers: 0,
                        },
                        TlasBuffer {
                            generation: 0,
                            instance_count: 0,
                            checksum: back_checksum,
                            readers: 0,
                        },
                    ],
                    swaps_committed: 0,
                    swaps_rejected_busy: 0,
                }),
                swap_waker: TaskWaker::new(),
            }),
        }
    }

    /// Acquires a scoped reader lease pinning the current front TLAS buffer.
    pub fn acquire_front_lease(&self) -> TlasReadLease {
        let mut state = lock_unpoisoned(&self.inner.state);
        let idx = state.front_index;
        state.buffers[idx].readers = state.buffers[idx].readers.saturating_add(1);
        let buf = state.buffers[idx];
        TlasReadLease {
            controller: self.clone(),
            snapshot: TlasSnapshot {
                buffer_index: idx,
                generation: buf.generation,
                instance_count: buf.instance_count,
                checksum: buf.checksum,
            },
        }
    }

    /// Rebuilds the back buffer and atomically swaps it to front if zero readers pin it.
    pub fn try_publish_and_swap(&self, instance_count: u32) -> Result<TlasSnapshot, DualTlasError> {
        let snapshot = {
            let mut state = lock_unpoisoned(&self.inner.state);
            let back_idx = 1 - state.front_index;
            let active_readers = state.buffers[back_idx].readers;
            if active_readers > 0 {
                state.swaps_rejected_busy = state.swaps_rejected_busy.saturating_add(1);
                return Err(DualTlasError::BackBufferInUse {
                    back_index: back_idx,
                    active_readers,
                });
            }
            let generation = state.next_generation;
            state.next_generation = state.next_generation.saturating_add(1);
            let checksum = compute_tlas_checksum(back_idx, generation, instance_count);
            state.buffers[back_idx] = TlasBuffer {
                generation,
                instance_count,
                checksum,
                readers: 0,
            };
            state.front_index = back_idx;
            state.swaps_committed = state.swaps_committed.saturating_add(1);
            TlasSnapshot {
                buffer_index: back_idx,
                generation,
                instance_count,
                checksum,
            }
        };
        self.inner.swap_waker.wake();
        Ok(snapshot)
    }

    /// Waits asynchronously until the front TLAS generation is at least `min_generation`.
    pub fn wait_for_generation(&self, min_generation: u64) -> WaitTlasGenerationFuture {
        WaitTlasGenerationFuture {
            controller: self.clone(),
            min_generation,
        }
    }

    /// Returns the current front TLAS snapshot without pinning a lease.
    pub fn front_snapshot(&self) -> TlasSnapshot {
        let state = lock_unpoisoned(&self.inner.state);
        let idx = state.front_index;
        let buf = state.buffers[idx];
        TlasSnapshot {
            buffer_index: idx,
            generation: buf.generation,
            instance_count: buf.instance_count,
            checksum: buf.checksum,
        }
    }

    /// Returns a point-in-time snapshot of Dual-TLAS conservation metrics.
    pub fn metrics(&self) -> DualTlasMetrics {
        let state = lock_unpoisoned(&self.inner.state);
        let front_index = state.front_index;
        let back_index = 1 - front_index;
        let buf = state.buffers[front_index];
        DualTlasMetrics {
            front_index,
            back_index,
            active_readers: state.buffers[0]
                .readers
                .saturating_add(state.buffers[1].readers),
            swaps_committed: state.swaps_committed,
            swaps_rejected_busy: state.swaps_rejected_busy,
            front_snapshot: TlasSnapshot {
                buffer_index: front_index,
                generation: buf.generation,
                instance_count: buf.instance_count,
                checksum: buf.checksum,
            },
        }
    }
}

/// Scoped reader lease preventing the pinned TLAS buffer from being overwritten on swap.
#[derive(Debug)]
pub struct TlasReadLease {
    controller: DualTlasSwap,
    snapshot: TlasSnapshot,
}

impl TlasReadLease {
    /// Returns the checksummed TLAS snapshot pinned by this lease.
    #[must_use]
    pub const fn snapshot(&self) -> TlasSnapshot {
        self.snapshot
    }
}

impl Drop for TlasReadLease {
    fn drop(&mut self) {
        let mut state = lock_unpoisoned(&self.controller.inner.state);
        let idx = self.snapshot.buffer_index;
        state.buffers[idx].readers = state.buffers[idx].readers.saturating_sub(1);
    }
}

/// Async future returned by [`DualTlasSwap::wait_for_generation`].
#[derive(Debug)]
pub struct WaitTlasGenerationFuture {
    controller: DualTlasSwap,
    min_generation: u64,
}

impl Future for WaitTlasGenerationFuture {
    type Output = TlasSnapshot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let snap = self.controller.front_snapshot();
        if snap.generation >= self.min_generation {
            return Poll::Ready(snap);
        }
        self.controller.inner.swap_waker.register(cx.waker());
        let recheck = self.controller.front_snapshot();
        if recheck.generation >= self.min_generation {
            Poll::Ready(recheck)
        } else {
            Poll::Pending
        }
    }
}
