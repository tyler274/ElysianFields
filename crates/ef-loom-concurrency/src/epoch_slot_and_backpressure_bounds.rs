#![forbid(unsafe_code)]
//! Bounded queue backpressure watermark clamping (`low <= high <= cap`),
//! epoch-slot ring index wraparound (`0..slot_count`), and exact
//! enqueue/dequeue/dropped conservation invariants.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::fence_lru::FENCE_LRU_SLOT_COUNT;

/// Minimum allowed bounded queue capacity.
pub const MIN_BACKPRESSURE_QUEUE_CAP: u32 = 1;

/// Default bounded queue capacity.
pub const DEFAULT_BACKPRESSURE_QUEUE_CAP: u32 = 256;

/// Hard upper bound for bounded queue capacity.
pub const MAX_BACKPRESSURE_QUEUE_CAP: u32 = 4_096;

/// Default epoch-slot ring size reused from [`FENCE_LRU_SLOT_COUNT`].
pub const DEFAULT_EPOCH_SLOT_COUNT: usize = FENCE_LRU_SLOT_COUNT;

/// Hard upper bound for epoch-slot ring size.
pub const MAX_EPOCH_SLOT_COUNT: usize = 256;

/// Clamped backpressure watermarks obeying `low_watermark <= high_watermark <= capacity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackpressureWatermarks {
    pub low_watermark: u32,
    pub high_watermark: u32,
    pub capacity: u32,
}

/// Monotonic backpressure classification derived from current queue depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum BackpressureState {
    Normal = 0,
    Pressured = 1,
    Saturated = 2,
}

/// Deterministic error emitted by bounded queue flow accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueFlowError {
    /// Attempted enqueue/dequeue counter update would overflow `u64`.
    CounterOverflow,
    /// Attempted to dequeue from an empty queue.
    QueueEmpty,
}

/// Outcome of attempting to enqueue items into a bounded queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnqueueOutcome {
    pub accepted: u32,
    pub dropped: u32,
    pub depth_after: u32,
}

/// Exact flow ledger obeying `enqueued == dequeued + dropped + u64::from(depth)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueFlowAccounting {
    pub enqueued: u64,
    pub dequeued: u64,
    pub dropped: u64,
    pub depth: u32,
    pub capacity: u32,
}

impl QueueFlowAccounting {
    /// Constructs an empty flow ledger with capacity clamped to
    /// `[MIN_BACKPRESSURE_QUEUE_CAP, MAX_BACKPRESSURE_QUEUE_CAP]`.
    #[must_use]
    pub const fn new_clamped(requested_capacity: u32) -> Self {
        Self {
            enqueued: 0,
            dequeued: 0,
            dropped: 0,
            depth: 0,
            capacity: clamp_queue_capacity_pure(requested_capacity),
        }
    }

    /// Returns `true` iff `depth <= capacity` and
    /// `enqueued == dequeued + dropped + u64::from(depth)`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        if self.depth > self.capacity {
            return false;
        }
        let Some(dd) = self.dequeued.checked_add(self.dropped) else {
            return false;
        };
        let Some(rhs) = dd.checked_add(self.depth as u64) else {
            return false;
        };
        self.enqueued == rhs
    }
}

/// Clamps a queue capacity into `[MIN_BACKPRESSURE_QUEUE_CAP, MAX_BACKPRESSURE_QUEUE_CAP]`.
#[must_use]
pub const fn clamp_queue_capacity_pure(requested_cap: u32) -> u32 {
    if requested_cap < MIN_BACKPRESSURE_QUEUE_CAP {
        MIN_BACKPRESSURE_QUEUE_CAP
    } else if requested_cap > MAX_BACKPRESSURE_QUEUE_CAP {
        MAX_BACKPRESSURE_QUEUE_CAP
    } else {
        requested_cap
    }
}

/// Clamps `(low, high, cap)` into a valid [`BackpressureWatermarks`] satisfying
/// `low_watermark <= high_watermark <= capacity`.
#[must_use]
pub const fn clamp_backpressure_watermarks_pure(
    requested_low: u32,
    requested_high: u32,
    requested_cap: u32,
) -> BackpressureWatermarks {
    let capacity = clamp_queue_capacity_pure(requested_cap);
    let high_watermark = if requested_high > capacity {
        capacity
    } else {
        requested_high
    };
    let low_watermark = if requested_low > high_watermark {
        high_watermark
    } else {
        requested_low
    };
    BackpressureWatermarks {
        low_watermark,
        high_watermark,
        capacity,
    }
}

/// Classifies queue depth against validated backpressure watermarks.
#[must_use]
pub const fn classify_backpressure_pure(
    depth: u32,
    watermarks: BackpressureWatermarks,
) -> BackpressureState {
    if depth >= watermarks.capacity {
        BackpressureState::Saturated
    } else if depth >= watermarks.high_watermark {
        BackpressureState::Pressured
    } else {
        BackpressureState::Normal
    }
}

/// Clamps an epoch-slot ring size into `[1, MAX_EPOCH_SLOT_COUNT]`.
#[must_use]
pub const fn clamp_epoch_slot_count_pure(slot_count: usize) -> usize {
    if slot_count == 0 {
        1
    } else if slot_count > MAX_EPOCH_SLOT_COUNT {
        MAX_EPOCH_SLOT_COUNT
    } else {
        slot_count
    }
}

/// Maps an arbitrary `u64` epoch deterministically into `0..clamp(slot_count)`.
#[must_use]
pub const fn epoch_slot_index_pure(epoch: u64, slot_count: usize) -> usize {
    let eff = clamp_epoch_slot_count_pure(slot_count);
    (epoch % (eff as u64)) as usize
}

/// Advances a slot index around the ring with guaranteed wraparound in `0..clamp(slot_count)`.
#[must_use]
pub const fn next_epoch_slot_index_pure(current_slot: usize, slot_count: usize) -> usize {
    let eff = clamp_epoch_slot_count_pure(slot_count);
    ((current_slot % eff) + 1) % eff
}

/// Pure enqueue transition preserving `enqueued == dequeued + dropped + u64::from(depth)`.
pub const fn step_enqueue_pure(
    state: QueueFlowAccounting,
    incoming: u32,
) -> Result<(QueueFlowAccounting, EnqueueOutcome), QueueFlowError> {
    let eff_cap = clamp_queue_capacity_pure(state.capacity);
    let eff_depth = if state.depth > eff_cap {
        eff_cap
    } else {
        state.depth
    };
    let headroom = eff_cap - eff_depth;
    let accepted = if incoming <= headroom {
        incoming
    } else {
        headroom
    };
    let dropped = incoming - accepted;

    let Some(next_enqueued) = state.enqueued.checked_add(incoming as u64) else {
        return Err(QueueFlowError::CounterOverflow);
    };
    let Some(next_dropped) = state.dropped.checked_add(dropped as u64) else {
        return Err(QueueFlowError::CounterOverflow);
    };
    let next_depth = eff_depth + accepted;

    Ok((
        QueueFlowAccounting {
            enqueued: next_enqueued,
            dequeued: state.dequeued,
            dropped: next_dropped,
            depth: next_depth,
            capacity: eff_cap,
        },
        EnqueueOutcome {
            accepted,
            dropped,
            depth_after: next_depth,
        },
    ))
}

/// Pure single-item dequeue transition preserving `enqueued == dequeued + dropped + u64::from(depth)`.
pub const fn step_dequeue_one_pure(
    state: QueueFlowAccounting,
) -> Result<QueueFlowAccounting, QueueFlowError> {
    if state.depth == 0 {
        return Err(QueueFlowError::QueueEmpty);
    }
    let Some(next_dequeued) = state.dequeued.checked_add(1) else {
        return Err(QueueFlowError::CounterOverflow);
    };
    Ok(QueueFlowAccounting {
        enqueued: state.enqueued,
        dequeued: next_dequeued,
        dropped: state.dropped,
        depth: state.depth - 1,
        capacity: state.capacity,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_backpressure_watermarks_and_epoch_slot_bounds() {
        let low: u32 = kani::any();
        let high: u32 = kani::any();
        let cap: u32 = kani::any();

        let wm = clamp_backpressure_watermarks_pure(low, high, cap);
        assert!(wm.capacity >= MIN_BACKPRESSURE_QUEUE_CAP);
        assert!(wm.capacity <= MAX_BACKPRESSURE_QUEUE_CAP);
        assert!(wm.low_watermark <= wm.high_watermark);
        assert!(wm.high_watermark <= wm.capacity);

        let depth: u32 = kani::any();
        let state = classify_backpressure_pure(depth, wm);
        if depth >= wm.capacity {
            assert!(state == BackpressureState::Saturated);
        }

        let epoch: u64 = kani::any();
        let cur_slot: usize = kani::any();
        let slot_count: usize = kani::any();
        let eff = clamp_epoch_slot_count_pure(slot_count);
        assert!(eff >= 1 && eff <= MAX_EPOCH_SLOT_COUNT);
        let idx = epoch_slot_index_pure(epoch, slot_count);
        let next = next_epoch_slot_index_pure(cur_slot, slot_count);
        assert!(idx < eff);
        assert!(next < eff);
    }

    #[kani::proof]
    fn kani_queue_flow_exact_conservation() {
        let cap: u32 = kani::any();
        let first_in: u32 = kani::any();
        let second_in: u32 = kani::any();

        let init = QueueFlowAccounting::new_clamped(cap);
        assert!(init.is_conserved());

        if let Ok((after_enq, out1)) = step_enqueue_pure(init, first_in) {
            assert!(out1.accepted + out1.dropped == first_in);
            assert!(after_enq.depth <= after_enq.capacity);
            assert!(after_enq.is_conserved());

            let after_deq = match step_dequeue_one_pure(after_enq) {
                Ok(s) => {
                    assert!(s.is_conserved());
                    assert!(s.depth == after_enq.depth - 1);
                    s
                }
                Err(QueueFlowError::QueueEmpty) => {
                    assert!(after_enq.depth == 0);
                    after_enq
                }
                Err(_) => {
                    assert!(false);
                    return;
                }
            };

            if let Ok((final_state, out2)) = step_enqueue_pure(after_deq, second_in) {
                assert!(out2.accepted + out2.dropped == second_in);
                assert!(final_state.depth <= final_state.capacity);
                assert!(final_state.is_conserved());
            }
        }
    }
}
