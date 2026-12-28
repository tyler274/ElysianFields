//! Pure-integer act-count clamping (`1..=5` for Main Books, `1` for Novellas),
//! strictly monotonic `(act, scene, line)` cue ordering, and bounded dialogue
//! line-length validation for the HSR-MD stage compiler.
//!
//! Zero Bevy, zero floats, zero unordered maps, zero wall-clock calls, zero RNG,
//! zero local hash helpers, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const STAGE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum act count for any staged production.
pub const MIN_ACT_COUNT: u8 = 1;

/// Maximum act count for a Main Book play cycle (`5`-Act Cycle).
pub const MAX_MAIN_BOOK_ACTS: u8 = 5;

/// Exact act count for a Novella (`1`-Act Play).
pub const NOVELLA_EXACT_ACTS: u8 = 1;

/// Maximum scene index allowed within a single act.
pub const MAX_SCENES_PER_ACT: u16 = 64;

/// Hard upper bound on a single staged dialogue line in UTF-8 bytes.
pub const MAX_DIALOGUE_LINE_BYTES: usize = 512;

/// Production granularity lock (`5`-Act Main Book vs `1`-Act Novella).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageGranularity {
    /// Main Book 5-Act Play Cycle (`1..=5` acts).
    MainBook,
    /// Novella 1-Act Play (`1` act).
    Novella,
}

/// Strictly ordered cue position tuple `(act, scene, line)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageCueCursor {
    /// One-based act number (`1..=max_acts`).
    pub act: u8,
    /// Zero-based scene number (`0..=MAX_SCENES_PER_ACT`).
    pub scene: u16,
    /// Zero-based source or cue line index.
    pub line: u32,
}

/// Errors emitted by act-count, cue-order, and dialogue-line guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StageCueBoundsError {
    /// Act count violated the locked Main Book (`1..=5`) or Novella (`1`) rule.
    #[error("invalid act count {count} for {granularity:?}")]
    InvalidActCount {
        /// Supplied act count.
        count: u8,
        /// Production granularity.
        granularity: StageGranularity,
    },

    /// Scene index exceeded [`MAX_SCENES_PER_ACT`].
    #[error("invalid scene index {scene}; expected 0..={MAX_SCENES_PER_ACT}")]
    InvalidSceneIndex {
        /// Out-of-range scene index.
        scene: u16,
    },

    /// Cue cursor did not strictly advance over the previous cursor.
    #[error(
        "non-monotonic cue order: ({next_act}, {next_scene}, {next_line}) <= ({prev_act}, {prev_scene}, {prev_line})"
    )]
    NonMonotonicCueOrder {
        prev_act: u8,
        prev_scene: u16,
        prev_line: u32,
        next_act: u8,
        next_scene: u16,
        next_line: u32,
    },

    /// Dialogue line was empty or whitespace-only.
    #[error("dialogue line must not be empty")]
    EmptyDialogueLine,

    /// Dialogue line exceeded the bounded byte cap.
    #[error("dialogue line length {len} bytes exceeds max {max}")]
    DialogueLineTooLong {
        /// Observed byte length.
        len: usize,
        /// Effective maximum byte length.
        max: usize,
    },
}

/// Clamps an act count to `1..=5` for Main Books or strictly `1` for Novellas.
#[must_use]
pub const fn clamp_act_count_pure(raw_acts: u8, granularity: StageGranularity) -> u8 {
    match granularity {
        StageGranularity::Novella => NOVELLA_EXACT_ACTS,
        StageGranularity::MainBook => {
            if raw_acts < MIN_ACT_COUNT {
                MIN_ACT_COUNT
            } else if raw_acts > MAX_MAIN_BOOK_ACTS {
                MAX_MAIN_BOOK_ACTS
            } else {
                raw_acts
            }
        }
    }
}

/// Strictly validates an act count against `granularity` without clamping.
pub const fn validate_act_count_pure(
    act_count: u8,
    granularity: StageGranularity,
) -> Result<u8, StageCueBoundsError> {
    let ok = match granularity {
        StageGranularity::Novella => act_count == NOVELLA_EXACT_ACTS,
        StageGranularity::MainBook => act_count >= MIN_ACT_COUNT && act_count <= MAX_MAIN_BOOK_ACTS,
    };
    if ok {
        Ok(act_count)
    } else {
        Err(StageCueBoundsError::InvalidActCount {
            count: act_count,
            granularity,
        })
    }
}

/// Lexicographic strict ordering check: `(next.act, next.scene, next.line) > (prev.act, prev.scene, prev.line)`.
#[must_use]
pub const fn is_cue_strictly_after_pure(prev: StageCueCursor, next: StageCueCursor) -> bool {
    if next.act != prev.act {
        return next.act > prev.act;
    }
    if next.scene != prev.scene {
        return next.scene > prev.scene;
    }
    next.line > prev.line
}

/// Validates a monotonic transition from `prev` to `next` inside `1..=max_acts`.
pub const fn validate_cue_order_step_pure(
    prev: StageCueCursor,
    next: StageCueCursor,
    granularity: StageGranularity,
) -> Result<StageCueCursor, StageCueBoundsError> {
    if let Err(err) = validate_act_count_pure(next.act, granularity) {
        return Err(err);
    }
    if next.scene > MAX_SCENES_PER_ACT {
        return Err(StageCueBoundsError::InvalidSceneIndex { scene: next.scene });
    }
    if !is_cue_strictly_after_pure(prev, next) {
        return Err(StageCueBoundsError::NonMonotonicCueOrder {
            prev_act: prev.act,
            prev_scene: prev.scene,
            prev_line: prev.line,
            next_act: next.act,
            next_scene: next.scene,
            next_line: next.line,
        });
    }
    Ok(next)
}

/// Returns effective dialogue line byte limit clamped to `1..=MAX_DIALOGUE_LINE_BYTES`.
#[must_use]
pub const fn effective_dialogue_max_bytes_pure(max_bytes: usize) -> usize {
    if max_bytes == 0 || max_bytes > MAX_DIALOGUE_LINE_BYTES {
        MAX_DIALOGUE_LINE_BYTES
    } else {
        max_bytes
    }
}

/// Validates dialogue line byte length against `effective_dialogue_max_bytes_pure(max_bytes)`.
pub const fn validate_dialogue_line_bytes_pure(
    line_byte_len: usize,
    max_bytes: usize,
) -> Result<usize, StageCueBoundsError> {
    let eff_max = effective_dialogue_max_bytes_pure(max_bytes);
    if line_byte_len == 0 {
        return Err(StageCueBoundsError::EmptyDialogueLine);
    }
    if line_byte_len > eff_max {
        return Err(StageCueBoundsError::DialogueLineTooLong {
            len: line_byte_len,
            max: eff_max,
        });
    }
    Ok(line_byte_len)
}

/// Validates a trimmed dialogue line string length against `max_bytes`.
pub fn validate_dialogue_line(line: &str, max_bytes: usize) -> Result<usize, StageCueBoundsError> {
    validate_dialogue_line_bytes_pure(line.trim().len(), max_bytes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_act_count_clamping_main_and_novella() {
        let raw_acts = kani::any::<u8>();
        let is_novella = kani::any::<bool>();
        let granularity = if is_novella {
            StageGranularity::Novella
        } else {
            StageGranularity::MainBook
        };
        let clamped = clamp_act_count_pure(raw_acts, granularity);
        let validated = validate_act_count_pure(raw_acts, granularity);
        if is_novella {
            assert_eq!(clamped, NOVELLA_EXACT_ACTS);
            assert_eq!(validated.is_ok(), raw_acts == NOVELLA_EXACT_ACTS);
        } else {
            assert!(clamped >= MIN_ACT_COUNT && clamped <= MAX_MAIN_BOOK_ACTS);
            assert_eq!(
                validated.is_ok(),
                raw_acts >= MIN_ACT_COUNT && raw_acts <= MAX_MAIN_BOOK_ACTS
            );
        }
    }

    #[kani::proof]
    fn prove_cue_order_strict_monotonic_and_line_bounds() {
        let prev = StageCueCursor {
            act: kani::any::<u8>(),
            scene: kani::any::<u16>(),
            line: kani::any::<u32>(),
        };
        let next = StageCueCursor {
            act: kani::any::<u8>(),
            scene: kani::any::<u16>(),
            line: kani::any::<u32>(),
        };
        let granularity = if kani::any::<bool>() {
            StageGranularity::Novella
        } else {
            StageGranularity::MainBook
        };
        if let Ok(accepted) = validate_cue_order_step_pure(prev, next, granularity) {
            assert!(is_cue_strictly_after_pure(prev, accepted));
            assert!(accepted.scene <= MAX_SCENES_PER_ACT);
            assert!(validate_act_count_pure(accepted.act, granularity).is_ok());
        }

        let line_len = kani::any::<usize>();
        let max_bytes = kani::any::<usize>();
        let eff_max = effective_dialogue_max_bytes_pure(max_bytes);
        let line_res = validate_dialogue_line_bytes_pure(line_len, max_bytes);
        assert_eq!(line_res.is_ok(), line_len >= 1 && line_len <= eff_max);
    }
}
