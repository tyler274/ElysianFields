//! Async network seat command queue and abrupt disconnect drain.
//!
//! Guarantees strict FIFO command ordering, bounded queue depth, zero lost
//! wakeups for async receivers, and fail-closed rejection after disconnect.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, AtomicBool, AtomicU64, Mutex, Ordering, TaskWaker, lock_unpoisoned};

/// Errors produced by seat command queue operations.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetHandoffError {
    #[error("seat command queue capacity must be non-zero")]
    ZeroCapacity,
    #[error("seat command queue reached capacity {capacity}")]
    QueueFull { capacity: usize },
    #[error("seat {seat_id} is disconnected")]
    SeatDisconnected { seat_id: u8 },
}

/// Command submitted by a connected seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatCommand {
    pub seat_id: u8,
    pub seq: u64,
    pub payload_tag: u32,
}

impl SeatCommand {
    pub fn new(seat_id: u8, seq: u64, payload_tag: u32) -> Self {
        Self {
            seat_id,
            seq,
            payload_tag,
        }
    }
}

/// Snapshot of runtime counters for a seat command queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetHandoffMetrics {
    pub seat_id: u8,
    pub capacity: usize,
    pub queued: usize,
    pub peak_depth: usize,
    pub enqueued_total: u64,
    pub dequeued_total: u64,
    pub drained_on_disconnect: u64,
    pub rejected_after_disconnect: u64,
    pub rejected_full: u64,
    pub disconnected: bool,
}

#[derive(Debug)]
struct QueueState {
    commands: VecDeque<SeatCommand>,
    peak_depth: usize,
}

#[derive(Debug)]
struct NetHandoffInner {
    seat_id: u8,
    capacity: usize,
    disconnected: AtomicBool,
    state: Mutex<QueueState>,
    enqueued_total: AtomicU64,
    dequeued_total: AtomicU64,
    drained_on_disconnect: AtomicU64,
    rejected_after_disconnect: AtomicU64,
    rejected_full: AtomicU64,
    cmd_waker: TaskWaker,
    space_waker: TaskWaker,
}

/// Shared bounded FIFO command queue for a single network seat.
#[derive(Debug, Clone)]
pub struct SeatCommandQueue {
    inner: Arc<NetHandoffInner>,
}

impl SeatCommandQueue {
    /// Creates a bounded FIFO queue for `seat_id` with maximum depth `capacity`.
    pub fn new(seat_id: u8, capacity: usize) -> Result<Self, NetHandoffError> {
        if capacity == 0 {
            return Err(NetHandoffError::ZeroCapacity);
        }
        Ok(Self {
            inner: Arc::new(NetHandoffInner {
                seat_id,
                capacity,
                disconnected: AtomicBool::new(false),
                state: Mutex::new(QueueState {
                    commands: VecDeque::with_capacity(capacity.min(4_096)),
                    peak_depth: 0,
                }),
                enqueued_total: AtomicU64::new(0),
                dequeued_total: AtomicU64::new(0),
                drained_on_disconnect: AtomicU64::new(0),
                rejected_after_disconnect: AtomicU64::new(0),
                rejected_full: AtomicU64::new(0),
                cmd_waker: TaskWaker::new(),
                space_waker: TaskWaker::new(),
            }),
        })
    }

    /// Returns the owning seat identifier.
    pub fn seat_id(&self) -> u8 {
        self.inner.seat_id
    }

    /// Returns the configured queue bound.
    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    /// Returns `true` if the seat has been marked disconnected.
    pub fn is_disconnected(&self) -> bool {
        self.inner.disconnected.load(Ordering::Acquire)
    }

    /// Returns the current queued command count.
    pub fn len(&self) -> usize {
        lock_unpoisoned(&self.inner.state).commands.len()
    }

    /// Returns `true` if the queue currently holds no commands.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Attempts to enqueue `cmd` in FIFO order, failing closed if disconnected or full.
    pub fn try_enqueue(&self, cmd: SeatCommand) -> Result<(), NetHandoffError> {
        if self.inner.disconnected.load(Ordering::Acquire) {
            self.inner
                .rejected_after_disconnect
                .fetch_add(1, Ordering::Relaxed);
            return Err(NetHandoffError::SeatDisconnected {
                seat_id: self.inner.seat_id,
            });
        }

        let result = {
            let mut guard = lock_unpoisoned(&self.inner.state);
            if self.inner.disconnected.load(Ordering::Acquire) {
                self.inner
                    .rejected_after_disconnect
                    .fetch_add(1, Ordering::Relaxed);
                Err(NetHandoffError::SeatDisconnected {
                    seat_id: self.inner.seat_id,
                })
            } else if guard.commands.len() >= self.inner.capacity {
                self.inner.rejected_full.fetch_add(1, Ordering::Relaxed);
                Err(NetHandoffError::QueueFull {
                    capacity: self.inner.capacity,
                })
            } else {
                guard.commands.push_back(cmd);
                let depth = guard.commands.len();
                if depth > guard.peak_depth {
                    guard.peak_depth = depth;
                }
                self.inner.enqueued_total.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        };

        if result.is_ok() {
            self.inner.cmd_waker.wake();
        }
        result
    }

    /// Attempts to dequeue the oldest pending command.
    pub fn try_dequeue(&self) -> Option<SeatCommand> {
        let cmd = {
            let mut guard = lock_unpoisoned(&self.inner.state);
            guard.commands.pop_front()
        };
        if cmd.is_some() {
            self.inner.dequeued_total.fetch_add(1, Ordering::Relaxed);
            self.inner.space_waker.wake();
        }
        cmd
    }

    /// Marks the seat disconnected while allowing consumers to drain already-queued items.
    pub fn mark_disconnected(&self) {
        {
            let _guard = lock_unpoisoned(&self.inner.state);
            self.inner.disconnected.store(true, Ordering::Release);
        }
        self.inner.cmd_waker.wake();
        self.inner.space_waker.wake();
    }

    /// Marks the seat disconnected and atomically drains all remaining queued commands.
    pub fn disconnect_and_drain(&self) -> Vec<SeatCommand> {
        let drained: Vec<SeatCommand> = {
            let mut guard = lock_unpoisoned(&self.inner.state);
            self.inner.disconnected.store(true, Ordering::Release);
            guard.commands.drain(..).collect()
        };
        if !drained.is_empty() {
            self.inner
                .drained_on_disconnect
                .fetch_add(drained.len() as u64, Ordering::Relaxed);
        }
        self.inner.cmd_waker.wake();
        self.inner.space_waker.wake();
        drained
    }

    /// Asynchronously receives the next command, returning `None` once disconnected and empty.
    pub fn recv(&self) -> RecvCommandFuture<'_> {
        RecvCommandFuture { queue: self }
    }

    /// Asynchronously waits for capacity and enqueues `cmd`, failing if disconnected.
    pub fn send(&self, cmd: SeatCommand) -> SendCommandFuture<'_> {
        SendCommandFuture { queue: self, cmd }
    }

    /// Captures a metrics snapshot for this queue.
    pub fn metrics(&self) -> NetHandoffMetrics {
        let (queued, peak_depth) = {
            let guard = lock_unpoisoned(&self.inner.state);
            (guard.commands.len(), guard.peak_depth)
        };
        NetHandoffMetrics {
            seat_id: self.inner.seat_id,
            capacity: self.inner.capacity,
            queued,
            peak_depth,
            enqueued_total: self.inner.enqueued_total.load(Ordering::Relaxed),
            dequeued_total: self.inner.dequeued_total.load(Ordering::Relaxed),
            drained_on_disconnect: self.inner.drained_on_disconnect.load(Ordering::Relaxed),
            rejected_after_disconnect: self.inner.rejected_after_disconnect.load(Ordering::Relaxed),
            rejected_full: self.inner.rejected_full.load(Ordering::Relaxed),
            disconnected: self.inner.disconnected.load(Ordering::Acquire),
        }
    }
}

/// Future returned by [`SeatCommandQueue::recv`].
#[derive(Debug)]
pub struct RecvCommandFuture<'a> {
    queue: &'a SeatCommandQueue,
}

impl Future for RecvCommandFuture<'_> {
    type Output = Option<SeatCommand>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(cmd) = self.queue.try_dequeue() {
            return Poll::Ready(Some(cmd));
        }
        if self.queue.is_disconnected() {
            return Poll::Ready(self.queue.try_dequeue());
        }

        self.queue.inner.cmd_waker.register(cx.waker());

        if let Some(cmd) = self.queue.try_dequeue() {
            return Poll::Ready(Some(cmd));
        }
        if self.queue.is_disconnected() {
            return Poll::Ready(self.queue.try_dequeue());
        }
        Poll::Pending
    }
}

/// Future returned by [`SeatCommandQueue::send`].
#[derive(Debug)]
pub struct SendCommandFuture<'a> {
    queue: &'a SeatCommandQueue,
    cmd: SeatCommand,
}

impl Future for SendCommandFuture<'_> {
    type Output = Result<(), NetHandoffError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.queue.try_enqueue(self.cmd) {
            Ok(()) => return Poll::Ready(Ok(())),
            Err(err @ NetHandoffError::SeatDisconnected { .. }) => return Poll::Ready(Err(err)),
            Err(NetHandoffError::QueueFull { .. }) => {}
            Err(other) => return Poll::Ready(Err(other)),
        }

        self.queue.inner.space_waker.register(cx.waker());

        match self.queue.try_enqueue(self.cmd) {
            Ok(()) => Poll::Ready(Ok(())),
            Err(err @ NetHandoffError::SeatDisconnected { .. }) => Poll::Ready(Err(err)),
            Err(NetHandoffError::QueueFull { .. }) => Poll::Pending,
            Err(other) => Poll::Ready(Err(other)),
        }
    }
}
