//! Async GPU frame-fence and staging slot ring.
//!
//! Uses a safe, lock-free single-producer / single-consumer (SPSC) ring backed
//! by `AtomicU64` slot fields published with `Release` / `Acquire` cursor
//! barriers, paired with a cancel-safe `StagingPermit` pool whose `Drop`
//! implementation reclaims un-committed permits atomically.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, AtomicBool, AtomicU64, AtomicUsize, Ordering, TaskWaker};

/// Errors produced by GPU frame-handoff operations.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuHandoffError {
    #[error("ring capacity {0} must be a non-zero power of two")]
    CapacityMustBePowerOfTwo(usize),
    #[error("staging ring is full")]
    RingFull,
    #[error("no staging permits are currently available")]
    NoStagingPermits,
    #[error("gpu frame handoff ring is closed")]
    Closed,
}

/// Metadata descriptor for a single GPU frame published across the SPSC ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuFrameSlot {
    pub frame_index: u64,
    pub fence_value: u64,
    pub bytes: u64,
    pub checksum: u64,
}

impl GpuFrameSlot {
    /// Constructs a new frame descriptor with a deterministic integrity checksum.
    pub fn new(frame_index: u64, fence_value: u64, bytes: u64) -> Self {
        Self {
            frame_index,
            fence_value,
            bytes,
            checksum: compute_frame_checksum(frame_index, fence_value, bytes),
        }
    }

    /// Returns `true` if `checksum` matches the frame payload fields.
    pub fn is_intact(self) -> bool {
        self.checksum == compute_frame_checksum(self.frame_index, self.fence_value, self.bytes)
    }
}

/// Deterministic non-zero mixing checksum used to catch torn reads under Loom.
pub fn compute_frame_checksum(frame_index: u64, fence_value: u64, bytes: u64) -> u64 {
    let mut x = frame_index.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ fence_value.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ bytes.wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ 0xD6E8_FEB8_6659_FD93;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Debug)]
struct AtomicFrameSlot {
    frame_index: AtomicU64,
    fence_value: AtomicU64,
    bytes: AtomicU64,
    checksum: AtomicU64,
}

impl AtomicFrameSlot {
    fn empty() -> Self {
        Self {
            frame_index: AtomicU64::new(0),
            fence_value: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            checksum: AtomicU64::new(0),
        }
    }

    fn write_relaxed(&self, slot: GpuFrameSlot) {
        self.frame_index.store(slot.frame_index, Ordering::Relaxed);
        self.fence_value.store(slot.fence_value, Ordering::Relaxed);
        self.bytes.store(slot.bytes, Ordering::Relaxed);
        self.checksum.store(slot.checksum, Ordering::Relaxed);
    }

    fn read_relaxed(&self) -> GpuFrameSlot {
        GpuFrameSlot {
            frame_index: self.frame_index.load(Ordering::Relaxed),
            fence_value: self.fence_value.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            checksum: self.checksum.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug)]
struct GpuHandoffInner {
    capacity: usize,
    mask: usize,
    slots: Box<[AtomicFrameSlot]>,
    head: AtomicUsize,
    tail: AtomicUsize,
    closed: AtomicBool,
    completed_fence: AtomicU64,
    max_permits: usize,
    available_permits: AtomicUsize,
    acquired_permits: AtomicU64,
    released_permits: AtomicU64,
    cancelled_permits: AtomicU64,
    published_frames: AtomicU64,
    consumed_frames: AtomicU64,
    frame_waker: TaskWaker,
    permit_waker: TaskWaker,
}

impl GpuHandoffInner {
    fn try_push_raw(&self, frame: GpuFrameSlot) -> Result<(), GpuHandoffError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(GpuHandoffError::Closed);
        }

        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= self.capacity {
            return Err(GpuHandoffError::RingFull);
        }

        let idx = head & self.mask;
        self.slots[idx].write_relaxed(frame);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        self.published_frames.fetch_add(1, Ordering::Relaxed);
        self.frame_waker.wake();
        Ok(())
    }

    fn try_pop_raw(&self) -> Option<GpuFrameSlot> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }

        let idx = tail & self.mask;
        let frame = self.slots[idx].read_relaxed();
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        self.completed_fence
            .store(frame.fence_value, Ordering::Release);
        self.consumed_frames.fetch_add(1, Ordering::Relaxed);
        self.permit_waker.wake();
        Some(frame)
    }

    fn try_take_permit(&self) -> bool {
        let mut current = self.available_permits.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_sub(1) else {
                return false;
            };
            match self.available_permits.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(observed) => current = observed,
            }
        }
    }

    fn release_permit(&self, cancelled: bool) {
        let prev = self.available_permits.fetch_add(1, Ordering::AcqRel);
        debug_assert!(prev < self.max_permits, "permit count exceeded max_permits");
        self.released_permits.fetch_add(1, Ordering::Relaxed);
        if cancelled {
            self.cancelled_permits.fetch_add(1, Ordering::Relaxed);
        }
        self.permit_waker.wake();
    }
}

/// Snapshot of runtime counters for the GPU handoff ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuHandoffMetrics {
    pub capacity: usize,
    pub max_permits: usize,
    pub available_permits: usize,
    pub in_flight_permits: usize,
    pub acquired_permits: u64,
    pub released_permits: u64,
    pub cancelled_permits: u64,
    pub published_frames: u64,
    pub consumed_frames: u64,
    pub completed_fence: u64,
    pub closed: bool,
}

/// Cancel-safe staging reservation guard.
///
/// Dropping a `StagingPermit` before calling [`Self::commit`] automatically
/// returns the permit to the pool and wakes any waiting producer task.
#[derive(Debug)]
pub struct StagingPermit {
    inner: Arc<GpuHandoffInner>,
    slot_bytes: u64,
    active: bool,
}

impl StagingPermit {
    /// Returns the reserved byte budget associated with this staging permit.
    pub fn slot_bytes(&self) -> u64 {
        self.slot_bytes
    }

    /// Explicitly cancels this staging reservation and returns its permit.
    pub fn cancel(mut self) {
        if self.active {
            self.active = false;
            self.inner.release_permit(true);
        }
    }

    /// Publishes `frame` into the SPSC ring and releases the permit.
    ///
    /// On error, the permit is still released so no staging slot can leak.
    pub fn commit(mut self, frame: GpuFrameSlot) -> Result<(), GpuHandoffError> {
        let result = self.inner.try_push_raw(frame);
        self.active = false;
        self.inner.release_permit(result.is_err());
        result
    }
}

impl Drop for StagingPermit {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            self.inner.release_permit(true);
        }
    }
}

/// Hard upper bound on GPU frame ring slots preventing OOM allocations.
const MAX_GPU_RING_CAPACITY: usize = 1 << 20;

/// Shared bounded SPSC GPU frame-fence ring with cancel-safe staging permits.
#[derive(Debug, Clone)]
pub struct GpuFrameRing {
    inner: Arc<GpuHandoffInner>,
}

impl GpuFrameRing {
    /// Creates a new ring with power-of-two `capacity` and `max_permits` budget.
    pub fn new(capacity: usize, max_permits: usize) -> Result<Self, GpuHandoffError> {
        if capacity == 0 || !capacity.is_power_of_two() || capacity > MAX_GPU_RING_CAPACITY {
            return Err(GpuHandoffError::CapacityMustBePowerOfTwo(capacity));
        }
        let permits = if max_permits == 0 {
            capacity
        } else {
            max_permits.min(capacity)
        };
        let mut slots = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            slots.push(AtomicFrameSlot::empty());
        }
        Ok(Self {
            inner: Arc::new(GpuHandoffInner {
                capacity,
                mask: capacity - 1,
                slots: slots.into_boxed_slice(),
                head: AtomicUsize::new(0),
                tail: AtomicUsize::new(0),
                closed: AtomicBool::new(false),
                completed_fence: AtomicU64::new(0),
                max_permits: permits,
                available_permits: AtomicUsize::new(permits),
                acquired_permits: AtomicU64::new(0),
                released_permits: AtomicU64::new(0),
                cancelled_permits: AtomicU64::new(0),
                published_frames: AtomicU64::new(0),
                consumed_frames: AtomicU64::new(0),
                frame_waker: TaskWaker::new(),
                permit_waker: TaskWaker::new(),
            }),
        })
    }

    /// Returns the fixed power-of-two ring capacity.
    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    /// Returns the number of currently buffered frames.
    pub fn len(&self) -> usize {
        let head = self.inner.head.load(Ordering::Acquire);
        let tail = self.inner.tail.load(Ordering::Acquire);
        head.wrapping_sub(tail)
    }

    /// Returns `true` if no frames are currently buffered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns `true` if the producer side has closed the ring.
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Returns the last fence value retired by the consumer.
    pub fn completed_fence(&self) -> u64 {
        self.inner.completed_fence.load(Ordering::Acquire)
    }

    /// Closes the ring and wakes any waiting consumer or producer tasks.
    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        self.inner.frame_waker.wake();
        self.inner.permit_waker.wake();
    }

    /// Directly pushes a frame in single-producer fast paths.
    pub fn try_push(&self, frame: GpuFrameSlot) -> Result<(), GpuHandoffError> {
        self.inner.try_push_raw(frame)
    }

    /// Attempts to pop the next published frame in FIFO order.
    pub fn try_pop(&self) -> Option<GpuFrameSlot> {
        self.inner.try_pop_raw()
    }

    /// Attempts to acquire a cancel-safe staging permit without blocking.
    pub fn try_acquire_permit(&self, slot_bytes: u64) -> Result<StagingPermit, GpuHandoffError> {
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(GpuHandoffError::Closed);
        }
        if !self.inner.try_take_permit() {
            return Err(GpuHandoffError::NoStagingPermits);
        }
        // Re-check closure after taking permit so closed rings never leak.
        if self.inner.closed.load(Ordering::Acquire) {
            self.inner.release_permit(true);
            return Err(GpuHandoffError::Closed);
        }
        self.inner.acquired_permits.fetch_add(1, Ordering::Relaxed);
        Ok(StagingPermit {
            inner: self.inner.clone(),
            slot_bytes,
            active: true,
        })
    }

    /// Asynchronously waits until a staging permit is available or the ring closes.
    pub fn acquire_permit(&self, slot_bytes: u64) -> AcquirePermitFuture<'_> {
        AcquirePermitFuture {
            ring: self,
            slot_bytes,
        }
    }

    /// Asynchronously waits for the next GPU frame, returning `None` once closed and drained.
    pub fn recv_frame(&self) -> RecvFrameFuture<'_> {
        RecvFrameFuture { ring: self }
    }

    /// Captures an atomic metrics snapshot of the ring and permit pool.
    pub fn metrics(&self) -> GpuHandoffMetrics {
        let available = self.inner.available_permits.load(Ordering::Acquire);
        GpuHandoffMetrics {
            capacity: self.inner.capacity,
            max_permits: self.inner.max_permits,
            available_permits: available,
            in_flight_permits: self.inner.max_permits.saturating_sub(available),
            acquired_permits: self.inner.acquired_permits.load(Ordering::Relaxed),
            released_permits: self.inner.released_permits.load(Ordering::Relaxed),
            cancelled_permits: self.inner.cancelled_permits.load(Ordering::Relaxed),
            published_frames: self.inner.published_frames.load(Ordering::Relaxed),
            consumed_frames: self.inner.consumed_frames.load(Ordering::Relaxed),
            completed_fence: self.inner.completed_fence.load(Ordering::Acquire),
            closed: self.inner.closed.load(Ordering::Acquire),
        }
    }
}

/// Future returned by [`GpuFrameRing::acquire_permit`].
#[derive(Debug)]
pub struct AcquirePermitFuture<'a> {
    ring: &'a GpuFrameRing,
    slot_bytes: u64,
}

impl Future for AcquirePermitFuture<'_> {
    type Output = Result<StagingPermit, GpuHandoffError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.ring.try_acquire_permit(self.slot_bytes) {
            Ok(permit) => return Poll::Ready(Ok(permit)),
            Err(GpuHandoffError::Closed) => return Poll::Ready(Err(GpuHandoffError::Closed)),
            Err(GpuHandoffError::NoStagingPermits | GpuHandoffError::RingFull) => {}
            Err(other) => return Poll::Ready(Err(other)),
        }

        self.ring.inner.permit_waker.register(cx.waker());

        match self.ring.try_acquire_permit(self.slot_bytes) {
            Ok(permit) => Poll::Ready(Ok(permit)),
            Err(GpuHandoffError::Closed) => Poll::Ready(Err(GpuHandoffError::Closed)),
            Err(GpuHandoffError::NoStagingPermits | GpuHandoffError::RingFull) => Poll::Pending,
            Err(other) => Poll::Ready(Err(other)),
        }
    }
}

/// Future returned by [`GpuFrameRing::recv_frame`].
#[derive(Debug)]
pub struct RecvFrameFuture<'a> {
    ring: &'a GpuFrameRing,
}

impl Future for RecvFrameFuture<'_> {
    type Output = Option<GpuFrameSlot>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(frame) = self.ring.try_pop() {
            return Poll::Ready(Some(frame));
        }
        if self.ring.is_closed() {
            return Poll::Ready(self.ring.try_pop());
        }

        self.ring.inner.frame_waker.register(cx.waker());

        if let Some(frame) = self.ring.try_pop() {
            return Poll::Ready(Some(frame));
        }
        if self.ring.is_closed() {
            return Poll::Ready(self.ring.try_pop());
        }
        Poll::Pending
    }
}
