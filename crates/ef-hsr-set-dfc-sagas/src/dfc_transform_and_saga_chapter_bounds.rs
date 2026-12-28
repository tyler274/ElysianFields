//! Pure-integer double-faced card (DFC) transform involution and Saga chapter
//! progression bounds for the core DFC/Saga expansion.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use core::fmt;

use serde::{Deserialize, Serialize};

use crate::EFX_SET_CODE;

/// Minimum allowed Saga chapter number.
pub const MIN_SAGA_CHAPTER: u8 = 1;
/// Hard ceiling on Saga final chapter count.
pub const MAX_SAGA_FINAL_CHAPTER: u8 = 6;
/// Standard Saga final chapter count.
pub const DEFAULT_SAGA_FINAL_CHAPTER: u8 = 3;
/// Number of unconditional Kani proof harnesses in this module.
pub const DFC_SAGA_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Active face of a transforming double-faced card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DfcFace {
    /// Front face (canonical entering face).
    Front,
    /// Back (transformed) face.
    Back,
}

impl DfcFace {
    /// Toggles between `Front` and `Back`.
    #[must_use]
    pub const fn transform(self) -> Self {
        match self {
            Self::Front => Self::Back,
            Self::Back => Self::Front,
        }
    }

    /// Returns `true` when on the front face.
    #[must_use]
    pub const fn is_front(self) -> bool {
        matches!(self, Self::Front)
    }

    /// Returns `true` when on the back face.
    #[must_use]
    pub const fn is_back(self) -> bool {
        matches!(self, Self::Back)
    }

    /// Returns `0` for `Front` and `1` for `Back`.
    #[must_use]
    pub const fn face_index(self) -> u8 {
        match self {
            Self::Front => 0,
            Self::Back => 1,
        }
    }
}

/// Errors returned by fail-closed DFC/Saga bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DfcSagaBoundsError {
    /// Final chapter fell outside `MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER`.
    InvalidFinalChapter {
        /// Requested final chapter count.
        final_chapter: u8,
    },
    /// Attempted to advance a Saga that already reached its final chapter.
    SagaAlreadyCompleted {
        /// Final chapter count.
        final_chapter: u8,
    },
    /// Lore counter count exceeded the Saga's final chapter.
    LoreExceedsFinalChapter {
        /// Provided lore counter count.
        lore_counters: u8,
        /// Final chapter count.
        final_chapter: u8,
    },
}

impl fmt::Display for DfcSagaBoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFinalChapter { final_chapter } => write!(
                f,
                "[{EFX_SET_CODE}] invalid Saga final chapter {final_chapter}; expected {MIN_SAGA_CHAPTER}..={MAX_SAGA_FINAL_CHAPTER}"
            ),
            Self::SagaAlreadyCompleted { final_chapter } => write!(
                f,
                "[{EFX_SET_CODE}] Saga already completed at chapter {final_chapter}"
            ),
            Self::LoreExceedsFinalChapter {
                lore_counters,
                final_chapter,
            } => write!(
                f,
                "[{EFX_SET_CODE}] lore counters {lore_counters} exceed final chapter {final_chapter}"
            ),
        }
    }
}

impl std::error::Error for DfcSagaBoundsError {}

/// Involutive pure transform toggle (`transform(transform(f)) == f`).
#[must_use]
pub const fn transform_dfc_face_pure(face: DfcFace) -> DfcFace {
    face.transform()
}

/// Clamps any raw Saga final chapter into `MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER`.
#[must_use]
pub const fn clamp_saga_final_chapter_pure(raw: u8) -> u8 {
    if raw < MIN_SAGA_CHAPTER {
        MIN_SAGA_CHAPTER
    } else if raw > MAX_SAGA_FINAL_CHAPTER {
        MAX_SAGA_FINAL_CHAPTER
    } else {
        raw
    }
}

/// Advances a Saga's lore counter monotonically within `1..=clamp(final_chapter)`.
///
/// Returns `(next_lore, completed)`.
#[must_use]
pub const fn advance_saga_lore_pure(current_lore: u8, final_chapter: u8) -> (u8, bool) {
    let safe_final = clamp_saga_final_chapter_pure(final_chapter);
    if current_lore >= safe_final {
        (safe_final, true)
    } else {
        let next = current_lore + 1;
        (next, next == safe_final)
    }
}

/// Tracks a DFC permanent's active face and transform toggle parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfcCardState {
    face: DfcFace,
    transform_count: u64,
}

impl DfcCardState {
    /// Creates a new DFC state on `initial_face` with zero transforms.
    #[must_use]
    pub const fn new(initial_face: DfcFace) -> Self {
        Self {
            face: initial_face,
            transform_count: 0,
        }
    }

    /// Returns the currently active face.
    #[must_use]
    pub const fn face(self) -> DfcFace {
        self.face
    }

    /// Returns total number of transforms applied.
    #[must_use]
    pub const fn transform_count(self) -> u64 {
        self.transform_count
    }

    /// Toggles the active face and increments the transform counter while preserving parity.
    pub fn toggle_transform(&mut self) -> DfcFace {
        self.face = transform_dfc_face_pure(self.face);
        self.transform_count = self.transform_count.wrapping_add(1);
        self.face
    }

    /// Checks whether the face matches the parity of `transform_count` relative to `initial_face`.
    #[must_use]
    pub const fn is_parity_consistent(self, initial_face: DfcFace) -> bool {
        let same_face = self.face.face_index() == initial_face.face_index();
        let even_flips = self.transform_count.is_multiple_of(2);
        same_face == even_flips
    }
}

/// Tracks a Saga permanent's lore counters and sacrifice completion flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaProgressState {
    lore_counters: u8,
    final_chapter: u8,
    sacrificed: bool,
}

impl SagaProgressState {
    /// Creates a new Saga with `0` lore counters and validated `final_chapter`.
    ///
    /// # Errors
    /// Returns [`DfcSagaBoundsError::InvalidFinalChapter`] when out of `1..=6`.
    pub const fn new(final_chapter: u8) -> Result<Self, DfcSagaBoundsError> {
        if final_chapter < MIN_SAGA_CHAPTER || final_chapter > MAX_SAGA_FINAL_CHAPTER {
            return Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter });
        }
        Ok(Self {
            lore_counters: 0,
            final_chapter,
            sacrificed: false,
        })
    }

    /// Current lore counter count.
    #[must_use]
    pub const fn lore_counters(self) -> u8 {
        self.lore_counters
    }

    /// Configured final chapter count.
    #[must_use]
    pub const fn final_chapter(self) -> u8 {
        self.final_chapter
    }

    /// Whether the Saga has reached its final chapter and is marked sacrificed.
    #[must_use]
    pub const fn sacrificed(self) -> bool {
        self.sacrificed
    }

    /// Checks all Saga progress invariants simultaneously.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.final_chapter >= MIN_SAGA_CHAPTER
            && self.final_chapter <= MAX_SAGA_FINAL_CHAPTER
            && self.lore_counters <= self.final_chapter
            && self.sacrificed == (self.lore_counters == self.final_chapter)
    }

    /// Advances the Saga by one lore counter, failing closed once completed.
    ///
    /// # Errors
    /// Returns [`DfcSagaBoundsError::SagaAlreadyCompleted`] or
    /// [`DfcSagaBoundsError::LoreExceedsFinalChapter`].
    pub fn advance_chapter(&mut self) -> Result<u8, DfcSagaBoundsError> {
        if self.final_chapter < MIN_SAGA_CHAPTER || self.final_chapter > MAX_SAGA_FINAL_CHAPTER {
            return Err(DfcSagaBoundsError::InvalidFinalChapter {
                final_chapter: self.final_chapter,
            });
        }
        if self.lore_counters > self.final_chapter {
            return Err(DfcSagaBoundsError::LoreExceedsFinalChapter {
                lore_counters: self.lore_counters,
                final_chapter: self.final_chapter,
            });
        }
        if self.sacrificed || self.lore_counters == self.final_chapter {
            return Err(DfcSagaBoundsError::SagaAlreadyCompleted {
                final_chapter: self.final_chapter,
            });
        }
        let (next, completed) = advance_saga_lore_pure(self.lore_counters, self.final_chapter);
        self.lore_counters = next;
        self.sacrificed = completed;
        Ok(self.lore_counters)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_dfc_transform_involution_and_parity() {
        let is_back: bool = kani::any();
        let face = if is_back {
            DfcFace::Back
        } else {
            DfcFace::Front
        };
        let flipped = transform_dfc_face_pure(face);
        assert!(flipped != face);
        assert!(transform_dfc_face_pure(flipped) == face);
        assert!(face.face_index() <= 1);
    }

    #[kani::proof]
    fn kani_saga_chapter_monotonic_and_bounded() {
        let current_lore: u8 = kani::any();
        let raw_final: u8 = kani::any();

        let safe_final = clamp_saga_final_chapter_pure(raw_final);
        assert!((MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER).contains(&safe_final));

        let (next_lore, completed) = advance_saga_lore_pure(current_lore, raw_final);
        assert!(next_lore <= safe_final);
        assert!(completed == (next_lore == safe_final));
        if current_lore <= safe_final {
            assert!(next_lore >= current_lore);
        }
    }
}
