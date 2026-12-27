//! Pure-integer fixed-timestep tick accumulator clamping (spiral-of-death guard),
//! monotonic tick sequence counters, and bounded input queue ring invariants for
//! `ef-live-client-loop`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::driver::DEFAULT_FRAME_DELTA_TICKS`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::driver::DEFAULT_FRAME_DELTA_TICKS;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const CLIENT_LOOP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Default fixed simulation step in ticks, reused from `crate::driver`.
pub const FIXED_STEP_TICKS: u32 = DEFAULT_FRAME_DELTA_TICKS;
/// Minimum allowed fixed simulation step in ticks.
pub const MIN_FIXED_STEP_TICKS: u32 = 1;
/// Maximum allowed fixed simulation step in ticks.
pub const MAX_FIXED_STEP_TICKS: u32 = 1_000;

/// Spiral-of-death guard ceiling on accumulated frame ticks.
pub const MAX_ACCUMULATOR_TICKS: u64 = 250;
/// Hard ceiling on simulation catch-up steps executed in a single frame.
pub const MAX_STEPS_PER_FRAME: u32 = 16;

/// Minimum bounded input queue ring capacity.
pub const MIN_INPUT_QUEUE_CAP: usize = 1;
/// Default bounded input queue ring capacity.
pub const DEFAULT_INPUT_QUEUE_CAP: usize = 64;
/// Maximum bounded input queue ring capacity.
pub const MAX_INPUT_QUEUE_CAP: usize = 256;

/// Fail-closed error variants for fixed-timestep ticking and bounded input queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClientLoopBoundsError {
    #[error("tick sequence exhausted: current={current}, delta={delta}")]
    TickSequenceExhausted { current: u64, delta: u64 },
    #[error("tick sequence regression rejected: previous={previous}, next={next}")]
    TickSequenceRegression { previous: u64, next: u64 },
    #[error("invalid input queue capacity {capacity} (expected 1..={MAX_INPUT_QUEUE_CAP})")]
    InvalidQueueCapacity { capacity: usize },
    #[error("input queue ring is full ({len}/{capacity})")]
    InputQueueFull { len: usize, capacity: usize },
    #[error("input queue ring is empty")]
    InputQueueEmpty,
    #[error("invalid input queue ring state: head={head}, len={len}, capacity={capacity}")]
    InvalidQueueState {
        head: usize,
        len: usize,
        capacity: usize,
    },
}

/// Result of advancing a fixed-timestep accumulator with spiral-of-death clamping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedTimestepOutcome {
    pub steps_executed: u32,
    pub clamped_total_ticks: u64,
    pub accumulator_ticks: u64,
    pub tick_sequence: u64,
    pub dropped_delta_ticks: u64,
}

/// Stateful fixed-timestep loop tracker with monotonic tick sequence accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedTimestepState {
    pub accumulator_ticks: u64,
    pub tick_sequence: u64,
    pub fixed_step_ticks: u32,
    pub dropped_delta_ticks: u64,
}

impl Default for FixedTimestepState {
    fn default() -> Self {
        Self::new(FIXED_STEP_TICKS)
    }
}

impl FixedTimestepState {
    /// Constructs a new fixed-timestep state with clamped step size.
    #[must_use]
    pub const fn new(fixed_step_ticks: u32) -> Self {
        Self {
            accumulator_ticks: 0,
            tick_sequence: 0,
            fixed_step_ticks: clamp_fixed_step_ticks(fixed_step_ticks),
            dropped_delta_ticks: 0,
        }
    }

    /// Advances the accumulator by `raw_delta_ticks`, clamping spikes and updating sequence.
    pub const fn advance_frame(
        &mut self,
        raw_delta_ticks: u64,
    ) -> Result<FixedTimestepOutcome, ClientLoopBoundsError> {
        let outcome = match step_fixed_timestep_pure(
            self.accumulator_ticks,
            raw_delta_ticks,
            self.fixed_step_ticks,
            self.tick_sequence,
        ) {
            Ok(out) => out,
            Err(err) => return Err(err),
        };
        self.accumulator_ticks = outcome.accumulator_ticks;
        self.tick_sequence = outcome.tick_sequence;
        self.dropped_delta_ticks = self
            .dropped_delta_ticks
            .saturating_add(outcome.dropped_delta_ticks);
        Ok(outcome)
    }
    /// Clears any leftover sub-step accumulator ticks while preserving monotonic sequence
    /// counters and clamped step size.
    pub const fn clear_accumulator(&mut self) {
        self.accumulator_ticks = 0;
        self.fixed_step_ticks = clamp_fixed_step_ticks(self.fixed_step_ticks);
    }
}

#[derive(Deserialize)]
struct RawInputQueueRingState {
    head: usize,
    len: usize,
    capacity: usize,
    dropped_events: u64,
}

/// Pure index/accounting state for a bounded ring input queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawInputQueueRingState")]
pub struct InputQueueRingState {
    head: usize,
    len: usize,
    capacity: usize,
    dropped_events: u64,
}

impl TryFrom<RawInputQueueRingState> for InputQueueRingState {
    type Error = ClientLoopBoundsError;

    fn try_from(raw: RawInputQueueRingState) -> Result<Self, Self::Error> {
        if raw.capacity < MIN_INPUT_QUEUE_CAP || raw.capacity > MAX_INPUT_QUEUE_CAP {
            return Err(ClientLoopBoundsError::InvalidQueueCapacity {
                capacity: raw.capacity,
            });
        }
        if raw.head >= raw.capacity || raw.len > raw.capacity {
            return Err(ClientLoopBoundsError::InvalidQueueState {
                head: raw.head,
                len: raw.len,
                capacity: raw.capacity,
            });
        }
        Ok(Self {
            head: raw.head,
            len: raw.len,
            capacity: raw.capacity,
            dropped_events: raw.dropped_events,
        })
    }
}

impl Default for InputQueueRingState {
    fn default() -> Self {
        Self::with_clamped_capacity(DEFAULT_INPUT_QUEUE_CAP)
    }
}

impl InputQueueRingState {
    /// Creates an empty ring state enforcing `1..=MAX_INPUT_QUEUE_CAP`.
    pub const fn new(capacity: usize) -> Result<Self, ClientLoopBoundsError> {
        if capacity < MIN_INPUT_QUEUE_CAP || capacity > MAX_INPUT_QUEUE_CAP {
            return Err(ClientLoopBoundsError::InvalidQueueCapacity { capacity });
        }
        Ok(Self {
            head: 0,
            len: 0,
            capacity,
            dropped_events: 0,
        })
    }

    /// Creates an empty ring state using `clamp_input_queue_cap(requested)`.
    #[must_use]
    pub const fn with_clamped_capacity(requested: usize) -> Self {
        Self {
            head: 0,
            len: 0,
            capacity: clamp_input_queue_cap(requested),
            dropped_events: 0,
        }
    }

    #[must_use]
    pub const fn head(&self) -> usize {
        self.head
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub const fn dropped_events(&self) -> u64 {
        self.dropped_events
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len >= self.capacity
    }

    /// Computes the next write slot index in `0..capacity` without mutating state.
    #[must_use]
    pub const fn tail_index(&self) -> usize {
        let sum = self.head + (self.len % self.capacity);
        if sum >= self.capacity {
            sum - self.capacity
        } else {
            sum
        }
    }

    /// Reserves a slot at the tail, failing closed when the ring is full.
    pub const fn push_back(&mut self) -> Result<usize, ClientLoopBoundsError> {
        if self.len >= self.capacity {
            return Err(ClientLoopBoundsError::InputQueueFull {
                len: self.len,
                capacity: self.capacity,
            });
        }
        let slot = self.tail_index();
        self.len += 1;
        Ok(slot)
    }

    /// Reserves a slot at the tail, overwriting the oldest entry when full.
    #[must_use]
    pub const fn push_overwrite_oldest(&mut self) -> usize {
        if self.len >= self.capacity {
            let slot = self.head;
            let next_head = self.head + 1;
            self.head = if next_head >= self.capacity {
                0
            } else {
                next_head
            };
            self.dropped_events = self.dropped_events.saturating_add(1);
            slot
        } else {
            let slot = self.tail_index();
            self.len += 1;
            slot
        }
    }

    /// Removes and returns the front slot index, failing closed when empty.
    pub const fn pop_front(&mut self) -> Result<usize, ClientLoopBoundsError> {
        if self.len == 0 {
            return Err(ClientLoopBoundsError::InputQueueEmpty);
        }
        let slot = self.head;
        let next_head = self.head + 1;
        self.head = if next_head >= self.capacity {
            0
        } else {
            next_head
        };
        self.len -= 1;
        Ok(slot)
    }

    /// Drops all occupied ring slots while preserving configured capacity and drop accounting.
    pub const fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `usize`.
#[must_use]
pub const fn clamp_usize(value: usize, lo: usize, hi: usize) -> usize {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a fixed simulation step size into `[MIN_FIXED_STEP_TICKS, MAX_FIXED_STEP_TICKS]`.
#[must_use]
pub const fn clamp_fixed_step_ticks(requested: u32) -> u32 {
    clamp_u32(requested, MIN_FIXED_STEP_TICKS, MAX_FIXED_STEP_TICKS)
}

/// Clamps accumulated frame ticks into `[0, MAX_ACCUMULATOR_TICKS]`.
#[must_use]
pub const fn clamp_accumulator_ticks(raw_ticks: u64) -> u64 {
    clamp_u64(raw_ticks, 0, MAX_ACCUMULATOR_TICKS)
}

/// Clamps a requested input queue ring capacity into `[MIN_INPUT_QUEUE_CAP, MAX_INPUT_QUEUE_CAP]`.
#[must_use]
pub const fn clamp_input_queue_cap(requested: usize) -> usize {
    clamp_usize(requested, MIN_INPUT_QUEUE_CAP, MAX_INPUT_QUEUE_CAP)
}

/// Advances a monotonic tick sequence counter with overflow protection.
pub const fn advance_tick_sequence(current: u64, delta: u64) -> Result<u64, ClientLoopBoundsError> {
    match current.checked_add(delta) {
        Some(next) => Ok(next),
        None => Err(ClientLoopBoundsError::TickSequenceExhausted { current, delta }),
    }
}

/// Validates that `next >= previous` for monotonic tick sequence counters.
pub const fn check_tick_sequence_monotonic(
    previous: u64,
    next: u64,
) -> Result<u64, ClientLoopBoundsError> {
    if next < previous {
        return Err(ClientLoopBoundsError::TickSequenceRegression { previous, next });
    }
    Ok(next)
}

/// Pure fixed-timestep step function with spiral-of-death clamping and exact tick conservation:
/// `steps_executed * step + accumulator_ticks == clamped_total_ticks <= MAX_ACCUMULATOR_TICKS`.
pub const fn step_fixed_timestep_pure(
    acc_ticks: u64,
    raw_delta_ticks: u64,
    fixed_step_ticks: u32,
    current_seq: u64,
) -> Result<FixedTimestepOutcome, ClientLoopBoundsError> {
    let step = clamp_fixed_step_ticks(fixed_step_ticks) as u64;
    let pre_acc = clamp_accumulator_ticks(acc_ticks);
    let headroom = MAX_ACCUMULATOR_TICKS - pre_acc;

    let (clamped_total_ticks, dropped_delta_ticks) = if raw_delta_ticks > headroom {
        (MAX_ACCUMULATOR_TICKS, raw_delta_ticks - headroom)
    } else {
        (pre_acc + raw_delta_ticks, 0)
    };

    let raw_steps = clamped_total_ticks / step;
    let max_steps = MAX_STEPS_PER_FRAME as u64;
    let steps = if raw_steps > max_steps {
        max_steps
    } else {
        raw_steps
    };
    let consumed = steps * step;
    let accumulator_ticks = clamped_total_ticks - consumed;
    let tick_sequence = match advance_tick_sequence(current_seq, steps) {
        Ok(next) => next,
        Err(err) => return Err(err),
    };

    Ok(FixedTimestepOutcome {
        steps_executed: steps as u32,
        clamped_total_ticks,
        accumulator_ticks,
        tick_sequence,
        dropped_delta_ticks,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_fixed_timestep_spiral_guard_and_monotonic_seq() {
        let acc_ticks: u64 = kani::any();
        let raw_delta_ticks: u64 = kani::any();
        let fixed_step_ticks: u32 = kani::any();
        let current_seq: u64 = kani::any();

        let step = clamp_fixed_step_ticks(fixed_step_ticks) as u64;
        match step_fixed_timestep_pure(acc_ticks, raw_delta_ticks, fixed_step_ticks, current_seq) {
            Ok(outcome) => {
                assert!(outcome.steps_executed <= MAX_STEPS_PER_FRAME);
                assert!(outcome.clamped_total_ticks <= MAX_ACCUMULATOR_TICKS);
                assert!(outcome.accumulator_ticks <= MAX_ACCUMULATOR_TICKS);
                assert!(
                    (outcome.steps_executed as u64) * step + outcome.accumulator_ticks
                        == outcome.clamped_total_ticks
                );
                assert!(outcome.tick_sequence >= current_seq);
                assert!(outcome.tick_sequence - current_seq == outcome.steps_executed as u64);
                assert!(check_tick_sequence_monotonic(current_seq, outcome.tick_sequence).is_ok());
            }
            Err(ClientLoopBoundsError::TickSequenceExhausted { current, delta }) => {
                assert!(current == current_seq);
                assert!(current_seq.checked_add(delta).is_none());
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_input_queue_ring_bounds_and_conservation() {
        let raw_cap: usize = kani::any();
        let raw_head: usize = kani::any();
        let raw_len: usize = kani::any();

        let capacity = clamp_input_queue_cap(raw_cap);
        let head = raw_head % capacity;
        let len = raw_len % (capacity + 1);
        let base = InputQueueRingState {
            head,
            len,
            capacity,
            dropped_events: 0,
        };

        let mut push_state = base;
        match push_state.push_back() {
            Ok(slot) => {
                assert!(len < capacity);
                assert!(slot < capacity);
                assert!(push_state.len() == len + 1);
                assert!(push_state.len() <= capacity);
                assert!(push_state.head() == head);
            }
            Err(ClientLoopBoundsError::InputQueueFull {
                len: err_len,
                capacity: err_cap,
            }) => {
                assert!(len == capacity);
                assert!(err_len == len && err_cap == capacity);
                assert!(push_state == base);
            }
            Err(_) => unreachable!(),
        }

        let mut pop_state = base;
        match pop_state.pop_front() {
            Ok(slot) => {
                assert!(len > 0);
                assert!(slot == head && slot < capacity);
                assert!(pop_state.len() == len - 1);
                assert!(pop_state.head() < capacity);
            }
            Err(ClientLoopBoundsError::InputQueueEmpty) => {
                assert!(len == 0);
                assert!(pop_state == base);
            }
            Err(_) => unreachable!(),
        }

        let mut overwrite_state = base;
        let ow_slot = overwrite_state.push_overwrite_oldest();
        assert!(ow_slot < capacity);
        assert!(overwrite_state.head() < capacity);
        assert!(overwrite_state.len() <= capacity);
        if len == capacity {
            assert!(overwrite_state.len() == capacity);
            assert!(overwrite_state.dropped_events() == 1);
        } else {
            assert!(overwrite_state.len() == len + 1);
            assert!(overwrite_state.dropped_events() == 0);
        }
    }
}
