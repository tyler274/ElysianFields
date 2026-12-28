//! Async UI mode-transition and cancel arbiter.
//!
//! Encodes `(epoch, mode, transitioning, cancel_requested)` inside a single
//! `AtomicU64` word so concurrent input events, async transitions, and
//! pause/cancel signals never produce torn transitions or leave the arbiter
//! stuck in a transitioning state when a future is cancelled.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, AtomicU64, Ordering, TaskWaker};

const MODE_MASK: u64 = 0xFF;
const TRANSITIONING_BIT: u64 = 1 << 8;
const CANCEL_BIT: u64 = 1 << 9;
const EPOCH_SHIFT: u32 = 10;
const MAX_EPOCH: u64 = u64::MAX >> EPOCH_SHIFT;

/// High-level client UI modes managed by [`UiModeArbiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum UiMode {
    Boot = 0,
    Title = 1,
    Lobby = 2,
    ActiveMatch = 3,
    Paused = 4,
    Disconnected = 5,
    Shutdown = 6,
}

impl UiMode {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Boot,
            1 => Self::Title,
            2 => Self::Lobby,
            3 => Self::ActiveMatch,
            4 => Self::Paused,
            5 => Self::Disconnected,
            _ => Self::Shutdown,
        }
    }
}

/// Errors produced by UI mode arbitration.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiArbiterError {
    #[error("illegal UI transition from {from:?} to {target:?}")]
    IllegalTransition { from: UiMode, target: UiMode },
    #[error("another UI transition is already in progress")]
    TransitionInProgress,
    #[error("UI transition was cancelled before commit")]
    TransitionCancelled,
    #[error("UI transition epoch overflowed")]
    EpochOverflow,
}

/// Immutable snapshot decoded from the packed atomic arbiter word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiModeSnapshot {
    pub epoch: u64,
    pub mode: UiMode,
    pub transitioning: bool,
    pub cancel_requested: bool,
}

/// Snapshot of runtime counters for [`UiModeArbiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiArbiterMetrics {
    pub epoch: u64,
    pub mode: UiMode,
    pub transitioning: bool,
    pub cancel_requested: bool,
    pub transitions_started: u64,
    pub transitions_committed: u64,
    pub transitions_rolled_back: u64,
    pub cancel_signals: u64,
}

/// Returns `true` if `from -> target` is a permitted UI state transition.
pub fn is_valid_ui_transition(from: UiMode, target: UiMode) -> bool {
    if target == UiMode::Shutdown {
        return true;
    }
    matches!(
        (from, target),
        (UiMode::Boot, UiMode::Title)
            | (UiMode::Title, UiMode::Lobby | UiMode::ActiveMatch)
            | (
                UiMode::Lobby,
                UiMode::Title | UiMode::ActiveMatch | UiMode::Disconnected
            )
            | (
                UiMode::ActiveMatch,
                UiMode::Paused | UiMode::Title | UiMode::Disconnected
            )
            | (
                UiMode::Paused,
                UiMode::ActiveMatch | UiMode::Title | UiMode::Disconnected
            )
            | (UiMode::Disconnected, UiMode::Title | UiMode::Lobby)
    )
}

fn pack_state(epoch: u64, mode: UiMode, transitioning: bool, cancel_requested: bool) -> u64 {
    let mut word = (epoch << EPOCH_SHIFT) | (mode as u64);
    if transitioning {
        word |= TRANSITIONING_BIT;
    }
    if cancel_requested {
        word |= CANCEL_BIT;
    }
    word
}

fn unpack_state(word: u64) -> UiModeSnapshot {
    UiModeSnapshot {
        epoch: word >> EPOCH_SHIFT,
        mode: UiMode::from_u8((word & MODE_MASK) as u8),
        transitioning: (word & TRANSITIONING_BIT) != 0,
        cancel_requested: (word & CANCEL_BIT) != 0,
    }
}

#[derive(Debug)]
struct UiArbiterInner {
    packed_state: AtomicU64,
    transitions_started: AtomicU64,
    transitions_committed: AtomicU64,
    transitions_rolled_back: AtomicU64,
    cancel_signals: AtomicU64,
    state_waker: TaskWaker,
}

impl UiArbiterInner {
    fn rollback(&self, active_epoch: u64, from: UiMode) {
        let mut current = self.packed_state.load(Ordering::Acquire);
        loop {
            let snap = unpack_state(current);
            if snap.epoch != active_epoch || !snap.transitioning {
                return;
            }
            let Some(next_epoch) = active_epoch.checked_add(1).filter(|e| *e <= MAX_EPOCH) else {
                return;
            };
            let next_word = pack_state(next_epoch, from, false, false);
            match self.packed_state.compare_exchange_weak(
                current,
                next_word,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.transitions_rolled_back.fetch_add(1, Ordering::Relaxed);
                    self.state_waker.wake();
                    return;
                }
                Err(observed) => current = observed,
            }
        }
    }
}

/// Cancel-safe RAII guard representing an in-flight UI mode transition.
///
/// Dropping this guard without calling [`Self::commit`] rolls the arbiter
/// back to `from` atomically and wakes any awaiting observer tasks.
#[derive(Debug)]
pub struct TransitionGuard<'a> {
    inner: &'a UiArbiterInner,
    active_epoch: u64,
    from: UiMode,
    target: UiMode,
    finished: bool,
}

impl TransitionGuard<'_> {
    /// Returns the source mode held while transitioning.
    pub fn from_mode(&self) -> UiMode {
        self.from
    }

    /// Returns the requested destination mode.
    pub fn target_mode(&self) -> UiMode {
        self.target
    }

    /// Returns the reservation epoch owned by this guard.
    pub fn epoch(&self) -> u64 {
        self.active_epoch
    }

    /// Explicitly cancels and rolls back this transition.
    pub fn cancel(mut self) {
        if !self.finished {
            self.finished = true;
            self.inner.rollback(self.active_epoch, self.from);
        }
    }

    /// Commits the transition unless a concurrent pause/cancel signal arrived.
    pub fn commit(mut self) -> Result<UiModeSnapshot, UiArbiterError> {
        self.finished = true;
        let next_epoch = self
            .active_epoch
            .checked_add(1)
            .filter(|e| *e <= MAX_EPOCH)
            .ok_or(UiArbiterError::EpochOverflow)?;

        let expected = pack_state(self.active_epoch, self.from, true, false);
        let desired = pack_state(next_epoch, self.target, false, false);

        match self.inner.packed_state.compare_exchange(
            expected,
            desired,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                self.inner
                    .transitions_committed
                    .fetch_add(1, Ordering::Relaxed);
                self.inner.state_waker.wake();
                Ok(unpack_state(desired))
            }
            Err(_) => {
                self.inner.rollback(self.active_epoch, self.from);
                Err(UiArbiterError::TransitionCancelled)
            }
        }
    }
}

impl Drop for TransitionGuard<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.finished = true;
            self.inner.rollback(self.active_epoch, self.from);
        }
    }
}

/// Shared atomic arbiter coordinating UI transitions and pause/cancel signals.
#[derive(Debug, Clone)]
pub struct UiModeArbiter {
    inner: Arc<UiArbiterInner>,
}

impl UiModeArbiter {
    /// Creates a new arbiter starting at epoch `0` in `initial_mode`.
    pub fn new(initial_mode: UiMode) -> Self {
        Self {
            inner: Arc::new(UiArbiterInner {
                packed_state: AtomicU64::new(pack_state(0, initial_mode, false, false)),
                transitions_started: AtomicU64::new(0),
                transitions_committed: AtomicU64::new(0),
                transitions_rolled_back: AtomicU64::new(0),
                cancel_signals: AtomicU64::new(0),
                state_waker: TaskWaker::new(),
            }),
        }
    }

    /// Reads the current atomic UI snapshot.
    pub fn snapshot(&self) -> UiModeSnapshot {
        unpack_state(self.inner.packed_state.load(Ordering::Acquire))
    }

    /// Begins an async-safe transition from the current mode to `target`.
    pub fn begin_transition(&self, target: UiMode) -> Result<TransitionGuard<'_>, UiArbiterError> {
        let current = self.inner.packed_state.load(Ordering::Acquire);
        let snap = unpack_state(current);
        if snap.transitioning {
            return Err(UiArbiterError::TransitionInProgress);
        }
        if !is_valid_ui_transition(snap.mode, target) {
            return Err(UiArbiterError::IllegalTransition {
                from: snap.mode,
                target,
            });
        }
        let next_epoch = snap
            .epoch
            .checked_add(1)
            .filter(|e| *e <= MAX_EPOCH)
            .ok_or(UiArbiterError::EpochOverflow)?;
        let reserved = pack_state(next_epoch, snap.mode, true, false);
        if self
            .inner
            .packed_state
            .compare_exchange(current, reserved, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(UiArbiterError::TransitionInProgress);
        }
        self.inner
            .transitions_started
            .fetch_add(1, Ordering::Relaxed);
        Ok(TransitionGuard {
            inner: &self.inner,
            active_epoch: next_epoch,
            from: snap.mode,
            target,
            finished: false,
        })
    }

    /// Issues a concurrent pause or cancel signal.
    ///
    /// - If a transition is currently in flight, latches `cancel_requested`.
    /// - If idle in `ActiveMatch`, atomically pauses into `Paused`.
    pub fn request_cancel_or_pause(&self) -> UiModeSnapshot {
        let mut current = self.inner.packed_state.load(Ordering::Acquire);
        loop {
            let snap = unpack_state(current);
            let next_word = if snap.transitioning {
                if snap.cancel_requested {
                    return snap;
                }
                pack_state(snap.epoch, snap.mode, true, true)
            } else if snap.mode == UiMode::ActiveMatch {
                let Some(next_epoch) = snap.epoch.checked_add(1).filter(|e| *e <= MAX_EPOCH) else {
                    return snap;
                };
                pack_state(next_epoch, UiMode::Paused, false, false)
            } else {
                self.inner.cancel_signals.fetch_add(1, Ordering::Relaxed);
                return snap;
            };

            match self.inner.packed_state.compare_exchange_weak(
                current,
                next_word,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.inner.cancel_signals.fetch_add(1, Ordering::Relaxed);
                    self.inner.state_waker.wake();
                    return unpack_state(next_word);
                }
                Err(observed) => current = observed,
            }
        }
    }

    /// Asynchronously waits until the arbiter settles at an epoch strictly newer than `since_epoch`.
    pub fn wait_settled_after(&self, since_epoch: u64) -> WaitSettledFuture<'_> {
        WaitSettledFuture {
            arbiter: self,
            since_epoch,
        }
    }

    /// Captures a metrics snapshot of the arbiter.
    pub fn metrics(&self) -> UiArbiterMetrics {
        let snap = self.snapshot();
        UiArbiterMetrics {
            epoch: snap.epoch,
            mode: snap.mode,
            transitioning: snap.transitioning,
            cancel_requested: snap.cancel_requested,
            transitions_started: self.inner.transitions_started.load(Ordering::Relaxed),
            transitions_committed: self.inner.transitions_committed.load(Ordering::Relaxed),
            transitions_rolled_back: self.inner.transitions_rolled_back.load(Ordering::Relaxed),
            cancel_signals: self.inner.cancel_signals.load(Ordering::Relaxed),
        }
    }
}

/// Future returned by [`UiModeArbiter::wait_settled_after`].
#[derive(Debug)]
pub struct WaitSettledFuture<'a> {
    arbiter: &'a UiModeArbiter,
    since_epoch: u64,
}

impl Future for WaitSettledFuture<'_> {
    type Output = UiModeSnapshot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let snap = self.arbiter.snapshot();
        if snap.epoch > self.since_epoch && !snap.transitioning {
            return Poll::Ready(snap);
        }

        self.arbiter.inner.state_waker.register(cx.waker());

        let snap = self.arbiter.snapshot();
        if snap.epoch > self.since_epoch && !snap.transitioning {
            return Poll::Ready(snap);
        }
        Poll::Pending
    }
}
