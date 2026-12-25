//! Deterministic London Mulligan engine (CR 103.5) with free-first-mulligan support.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default opening hand size in Magic: The Gathering.
pub const DEFAULT_OPENING_HAND_SIZE: usize = 7;

/// Lightweight deterministic `SplitMix64` PRNG requiring zero external dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new generator seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the generator and returns the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic value in `0..upper_exclusive`.
    pub fn gen_range(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() % upper_exclusive as u64) as usize
    }

    /// Deterministically shuffles `slice` in place using Fisher-Yates.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        if slice.len() <= 1 {
            return;
        }
        for i in (1..slice.len()).rev() {
            let j = self.gen_range(i + 1);
            slice.swap(i, j);
        }
    }
}

/// Lifecycle phase of a [`LondonMulliganState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MulliganPhase {
    /// Library shuffled; waiting for initial `draw_opening_hand`.
    ReadyToDraw,
    /// Opening hand drawn; player may either `mulligan` or `keep`.
    DecisionPending,
    /// Opening hand has been kept and bottomed cards placed beneath the library.
    Kept,
}

/// Finalized hand and library state returned when keeping a hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHandResult {
    /// Cards retained in the opening hand.
    pub hand: Vec<String>,
    /// Remaining library with index `0` as the top card.
    pub library: Vec<String>,
    /// Total number of mulligans taken.
    pub mulligans_taken: usize,
    /// Cards moved to the bottom of the library in the exact order chosen.
    pub bottomed_cards: Vec<String>,
}

/// Errors emitted by [`LondonMulliganState`] transitions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MulliganError {
    /// Action is invalid for the current mulligan phase.
    #[error("cannot perform action in phase {actual:?}; expected {expected:?}")]
    InvalidPhase {
        /// Phase required by the operation.
        expected: MulliganPhase,
        /// Current state phase.
        actual: MulliganPhase,
    },
    /// Number of bottomed indices did not match [`LondonMulliganState::required_bottom_count`].
    #[error("expected exactly {expected} bottomed card indices, got {actual}")]
    WrongBottomCount {
        /// Required bottom count.
        expected: usize,
        /// Provided index count.
        actual: usize,
    },
    /// Provided bottom indices contained a duplicate entry.
    #[error("duplicate bottom index {index}")]
    DuplicateBottomIndex {
        /// Duplicated index.
        index: usize,
    },
    /// Provided bottom index exceeded hand bounds.
    #[error("bottom index {index} out of bounds for hand size {hand_size}")]
    OutOfBoundsBottomIndex {
        /// Offending index.
        index: usize,
        /// Current hand length.
        hand_size: usize,
    },
    /// Cannot mulligan further once keeping would leave zero cards.
    #[error("cannot mulligan again when hand would be reduced below zero cards")]
    CannotMulliganFurther,
}

/// Deterministic London Mulligan state machine (CR 103.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LondonMulliganState {
    /// Initial PRNG seed.
    pub seed: u64,
    /// Active deterministic PRNG state.
    pub rng: SplitMix64,
    /// Original unshuffled deck list snapshot.
    pub initial_deck: Vec<String>,
    /// Current library (`index 0` is the top card).
    pub library: Vec<String>,
    /// Current drawn opening hand.
    pub hand: Vec<String>,
    /// Cards drawn on each mulligan step (default `7`).
    pub opening_hand_size: usize,
    /// When `true`, the first mulligan does not require bottoming a card (Commander/casual).
    pub free_first_mulligan: bool,
    /// Count of mulligans already taken.
    pub mulligans_taken: usize,
    /// Current state-machine phase.
    pub phase: MulliganPhase,
}

impl LondonMulliganState {
    /// Creates a new mulligan state and performs the initial seeded shuffle.
    #[must_use]
    pub fn new(deck: Vec<String>, seed: u64, free_first_mulligan: bool) -> Self {
        let mut rng = SplitMix64::new(seed);
        let mut library = deck.clone();
        rng.shuffle(&mut library);
        Self {
            seed,
            rng,
            initial_deck: deck,
            library,
            hand: Vec::new(),
            opening_hand_size: DEFAULT_OPENING_HAND_SIZE,
            free_first_mulligan,
            mulligans_taken: 0,
            phase: MulliganPhase::ReadyToDraw,
        }
    }

    /// Overrides the opening hand size (default `7`).
    #[must_use]
    pub const fn with_opening_hand_size(mut self, size: usize) -> Self {
        self.opening_hand_size = size;
        self
    }

    /// Number of cards that must be placed on the bottom of the library if keeping now.
    #[must_use]
    pub fn required_bottom_count(&self) -> usize {
        let raw = if self.mulligans_taken == 0 {
            0
        } else if self.free_first_mulligan {
            self.mulligans_taken.saturating_sub(1)
        } else {
            self.mulligans_taken
        };
        raw.min(self.hand.len())
    }

    /// Draws the initial opening hand from the top of the library.
    pub fn draw_opening_hand(&mut self) -> Result<&[String], MulliganError> {
        if self.phase != MulliganPhase::ReadyToDraw {
            return Err(MulliganError::InvalidPhase {
                expected: MulliganPhase::ReadyToDraw,
                actual: self.phase,
            });
        }
        let draw_count = self.opening_hand_size.min(self.library.len());
        self.hand = self.library.drain(..draw_count).collect();
        self.phase = MulliganPhase::DecisionPending;
        Ok(&self.hand)
    }

    /// Takes a London Mulligan: returns hand to library, reshuffles, and draws a fresh hand.
    pub fn mulligan(&mut self) -> Result<&[String], MulliganError> {
        if self.phase != MulliganPhase::DecisionPending {
            return Err(MulliganError::InvalidPhase {
                expected: MulliganPhase::DecisionPending,
                actual: self.phase,
            });
        }

        let next_mulligans = self.mulligans_taken.saturating_add(1);
        let next_required = if self.free_first_mulligan {
            next_mulligans.saturating_sub(1)
        } else {
            next_mulligans
        };
        let max_keepable = self.opening_hand_size.min(self.initial_deck.len());
        if next_required > max_keepable {
            return Err(MulliganError::CannotMulliganFurther);
        }

        self.library = self.initial_deck.clone();
        self.rng.shuffle(&mut self.library);
        self.mulligans_taken = next_mulligans;
        let draw_count = self.opening_hand_size.min(self.library.len());
        self.hand = self.library.drain(..draw_count).collect();
        Ok(&self.hand)
    }

    /// Keeps the current hand and moves `bottom_indices` to the bottom of the library in order.
    pub fn keep(&mut self, bottom_indices: &[usize]) -> Result<OpeningHandResult, MulliganError> {
        if self.phase != MulliganPhase::DecisionPending {
            return Err(MulliganError::InvalidPhase {
                expected: MulliganPhase::DecisionPending,
                actual: self.phase,
            });
        }

        let required = self.required_bottom_count();
        if bottom_indices.len() != required {
            return Err(MulliganError::WrongBottomCount {
                expected: required,
                actual: bottom_indices.len(),
            });
        }

        let hand_size = self.hand.len();
        let mut seen = BTreeSet::new();
        for &index in bottom_indices {
            if index >= hand_size {
                return Err(MulliganError::OutOfBoundsBottomIndex { index, hand_size });
            }
            if !seen.insert(index) {
                return Err(MulliganError::DuplicateBottomIndex { index });
            }
        }

        let mut bottomed_cards = Vec::with_capacity(bottom_indices.len());
        for &index in bottom_indices {
            bottomed_cards.push(self.hand[index].clone());
        }

        let mut kept_hand = Vec::with_capacity(hand_size.saturating_sub(bottom_indices.len()));
        for (idx, card) in self.hand.drain(..).enumerate() {
            if !seen.contains(&idx) {
                kept_hand.push(card);
            }
        }

        self.library.extend(bottomed_cards.iter().cloned());
        self.hand = kept_hand.clone();
        self.phase = MulliganPhase::Kept;

        Ok(OpeningHandResult {
            hand: kept_hand,
            library: self.library.clone(),
            mulligans_taken: self.mulligans_taken,
            bottomed_cards,
        })
    }
}
