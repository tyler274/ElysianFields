//! Deterministic CR 706 die-roll overrides, CR 705 coin flips, numeric choice-amount
//! queues (X-costs, distribute damage/counters, pay-life/mana amounts), and CR 730
//! day/night tracking.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Hard cap on queued die-roll or choice-amount overrides preventing unbounded growth.
pub const MAX_QUEUED_OVERRIDES: usize = 256;

/// Default deterministic seed for [`DieRollQueue`] fallback generation.
pub const DEFAULT_DIE_ROLL_SEED: u64 = 0x517c_c1b7_2722_0a95;

/// Deterministic CR 706 die-roll and CR 705 coin-flip queue with an explicit FIFO
/// override list backed by a SplitMix64 seeded PRNG fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DieRollQueue {
    overrides: VecDeque<u32>,
    seed_state: u64,
    rolls_made: u64,
}

impl Default for DieRollQueue {
    fn default() -> Self {
        Self::new(DEFAULT_DIE_ROLL_SEED)
    }
}

impl DieRollQueue {
    /// Creates a new queue initialized with a deterministic SplitMix64 seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            overrides: VecDeque::new(),
            seed_state: seed,
            rolls_made: 0,
        }
    }

    /// Enqueues a single CR 706.2 die-roll or coin-flip override.
    ///
    /// Returns `false` if the queue has already reached [`MAX_QUEUED_OVERRIDES`].
    pub fn set_die_roll_result(&mut self, value: u32) -> bool {
        if self.overrides.len() >= MAX_QUEUED_OVERRIDES {
            return false;
        }
        self.overrides.push_back(value);
        true
    }

    /// Enqueues multiple overrides in FIFO order, returning how many were accepted.
    pub fn set_die_roll_results(&mut self, values: impl IntoIterator<Item = u32>) -> usize {
        let mut added = 0usize;
        for value in values {
            if !self.set_die_roll_result(value) {
                break;
            }
            added += 1;
        }
        added
    }

    /// Number of queued overrides remaining.
    #[must_use]
    pub fn queued_len(&self) -> usize {
        self.overrides.len()
    }

    /// Total number of rolls and flips performed so far.
    #[must_use]
    pub const fn rolls_made(&self) -> u64 {
        self.rolls_made
    }

    /// Current internal SplitMix64 state word.
    #[must_use]
    pub const fn seed_state(&self) -> u64 {
        self.seed_state
    }

    /// Drops all pending overrides without resetting the seeded PRNG state.
    pub fn clear_overrides(&mut self) {
        self.overrides.clear();
    }

    /// Rolls a die with `sides` faces (`sides == 0` is treated as `1`), consuming a
    /// queued override clamped to `1..=sides` if present or using the seeded fallback.
    pub fn roll_die(&mut self, sides: u32) -> u32 {
        let faces = sides.max(1);
        self.rolls_made = self.rolls_made.saturating_add(1);
        if let Some(forced) = self.overrides.pop_front() {
            return forced.clamp(1, faces);
        }
        let sample = self.next_u64();
        ((sample % u64::from(faces)) as u32) + 1
    }

    /// Rolls a standard six-sided die (`1..=6`, CR 706).
    pub fn roll_d6(&mut self) -> u32 {
        self.roll_die(6)
    }

    /// Rolls a standard twenty-sided die (`1..=20`, CR 706).
    pub fn roll_d20(&mut self) -> u32 {
        self.roll_die(20)
    }

    /// Flips a coin (CR 705), returning `true` for heads and `false` for tails.
    ///
    /// When an override is queued, `0` yields tails (`false`) and any nonzero value
    /// yields heads (`true`).
    pub fn flip_coin(&mut self) -> bool {
        self.rolls_made = self.rolls_made.saturating_add(1);
        if let Some(forced) = self.overrides.pop_front() {
            return forced != 0;
        }
        (self.next_u64() & 1) == 1
    }

    fn next_u64(&mut self) -> u64 {
        self.seed_state = self.seed_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Deterministic FIFO queue of numeric player choices (X-costs, distributed damage or
/// counters, pay-life/mana amounts).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChoiceAmountQueue {
    queued: VecDeque<u32>,
    choices_consumed: u64,
}

impl ChoiceAmountQueue {
    /// Creates an empty choice-amount queue.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            queued: VecDeque::new(),
            choices_consumed: 0,
        }
    }

    /// Enqueues a single numeric choice amount.
    ///
    /// Returns `false` if [`MAX_QUEUED_OVERRIDES`] has already been reached.
    pub fn set_choice_amount(&mut self, amount: u32) -> bool {
        if self.queued.len() >= MAX_QUEUED_OVERRIDES {
            return false;
        }
        self.queued.push_back(amount);
        true
    }

    /// Enqueues multiple choice amounts in FIFO order, returning how many were accepted.
    pub fn set_choice_amounts(&mut self, amounts: impl IntoIterator<Item = u32>) -> usize {
        let mut added = 0usize;
        for amount in amounts {
            if !self.set_choice_amount(amount) {
                break;
            }
            added += 1;
        }
        added
    }

    /// Consumes and returns the next queued choice amount, if any.
    pub fn take_choice_amount(&mut self) -> Option<u32> {
        let next = self.queued.pop_front()?;
        self.choices_consumed = self.choices_consumed.saturating_add(1);
        Some(next)
    }

    /// Consumes the next queued choice amount, or returns `fallback` if the queue is empty.
    pub fn take_choice_amount_or(&mut self, fallback: u32) -> u32 {
        self.take_choice_amount().unwrap_or(fallback)
    }

    /// Consumes the next queued choice amount (or `fallback`) clamped to `min..=max`.
    pub fn take_choice_amount_clamped(&mut self, min: u32, max: u32, fallback: u32) -> u32 {
        let lo = min.min(max);
        let hi = min.max(max);
        self.take_choice_amount_or(fallback).clamp(lo, hi)
    }

    /// Peeks at the next queued choice amount without consuming it.
    #[must_use]
    pub fn peek(&self) -> Option<u32> {
        self.queued.front().copied()
    }

    /// Number of queued choice amounts remaining.
    #[must_use]
    pub fn queued_len(&self) -> usize {
        self.queued.len()
    }

    /// Total number of queued choices consumed so far.
    #[must_use]
    pub const fn choices_consumed(&self) -> u64 {
        self.choices_consumed
    }

    /// Removes all pending queued choice amounts.
    pub fn clear(&mut self) {
        self.queued.clear();
    }
}

/// Global day/night designation state tracked by [`crate::state::GameState`] (CR 730).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DayNightState {
    /// Neither day nor night has been set in this game.
    #[default]
    Neither,
    /// It is currently day (CR 730.1).
    Day,
    /// It is currently night (CR 730.1).
    Night,
}

impl DayNightState {
    /// Flips `Day <-> Night`; `Neither` remains `Neither`.
    #[must_use]
    pub const fn flip(self) -> Self {
        match self {
            Self::Neither => Self::Neither,
            Self::Day => Self::Night,
            Self::Night => Self::Day,
        }
    }
}
