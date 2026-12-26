//! Dual-backend safe synchronization adapter for `std` and `loom`.
//!
//! When compiled under test with `--cfg loom`, every primitive swaps to its
//! `loom` model-checked counterpart so concurrency proofs explore thread and
//! async future interleavings deterministically with zero `unsafe` code.

#[cfg(all(loom, test))]
pub(crate) use loom::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
#[cfg(all(loom, test))]
pub(crate) use loom::sync::{Arc, Mutex, MutexGuard};

#[cfg(not(all(loom, test)))]
pub(crate) use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
#[cfg(not(all(loom, test)))]
pub(crate) use std::sync::{Arc, Mutex, MutexGuard};

use std::task::Waker;

/// Lock-safe single-slot task waker adapter.
///
/// Under Loom tests, delegates directly to `loom::future::AtomicWaker`.
/// Outside Loom tests, stores the latest `Waker` behind a `Mutex` and always
/// invokes `wake()` after releasing the lock to prevent re-entrant deadlocks.
#[derive(Debug)]
pub(crate) struct TaskWaker {
    #[cfg(all(loom, test))]
    inner: loom::future::AtomicWaker,
    #[cfg(not(all(loom, test)))]
    inner: Mutex<Option<Waker>>,
}

impl TaskWaker {
    pub(crate) fn new() -> Self {
        #[cfg(all(loom, test))]
        {
            Self {
                inner: loom::future::AtomicWaker::new(),
            }
        }
        #[cfg(not(all(loom, test)))]
        {
            Self {
                inner: Mutex::new(None),
            }
        }
    }

    pub(crate) fn register(&self, waker: &Waker) {
        #[cfg(all(loom, test))]
        {
            self.inner.register_by_ref(waker);
        }
        #[cfg(not(all(loom, test)))]
        {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let should_replace = match guard.as_ref() {
                Some(existing) => !existing.will_wake(waker),
                None => true,
            };
            if should_replace {
                *guard = Some(waker.clone());
            }
        }
    }

    pub(crate) fn wake(&self) {
        if let Some(waker) = self.take_waker() {
            waker.wake();
        }
    }

    pub(crate) fn take_waker(&self) -> Option<Waker> {
        #[cfg(all(loom, test))]
        {
            self.inner.take_waker()
        }
        #[cfg(not(all(loom, test)))]
        {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.take()
        }
    }
}

impl Default for TaskWaker {
    fn default() -> Self {
        Self::new()
    }
}

/// Locks a `Mutex`, recovering cleanly from poisoning without panicking.
pub(crate) fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Minimal safe `block_on` helper for non-Loom unit tests and Miri.
#[cfg(all(test, not(loom)))]
pub(crate) fn block_on_local<F: std::future::Future>(future: F) -> F::Output {
    use std::pin::pin;
    use std::sync::{Arc as StdArc, Condvar, Mutex as StdMutex};
    use std::task::{Context, Poll, Wake};

    struct Signal {
        notified: StdMutex<bool>,
        cv: Condvar,
    }

    impl Signal {
        fn new() -> Self {
            Self {
                notified: StdMutex::new(false),
                cv: Condvar::new(),
            }
        }

        fn wait(&self) {
            let mut notified = self
                .notified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while !*notified {
                notified = self
                    .cv
                    .wait(notified)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            *notified = false;
        }
    }

    impl Wake for Signal {
        fn wake(self: StdArc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &StdArc<Self>) {
            let mut notified = self
                .notified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *notified = true;
            self.cv.notify_one();
        }
    }

    let signal = StdArc::new(Signal::new());
    let waker = Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);

    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => signal.wait(),
        }
    }
}
