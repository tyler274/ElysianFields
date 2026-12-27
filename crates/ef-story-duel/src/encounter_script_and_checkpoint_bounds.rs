//! Deterministic story encounter script step bounds, tamper-evident checkpoint
//! save/restore integrity verification, and chapter-indexed spoiler-safe
//! dialogue gate checks.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Contains zero literal gated alias tokens.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum legal encounter script step count.
pub const MIN_ENCOUNTER_SCRIPT_STEPS: u32 = 1;

/// Maximum legal encounter script step count.
pub const MAX_ENCOUNTER_SCRIPT_STEPS: u32 = 256;

/// First book index where restricted late-arc alias names may appear (`Book 5A`).
pub const SPOILER_BOOK_5A_GATE: u8 = 5;

/// Validation failures returned by encounter script, checkpoint, and dialogue guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum StoryDuelBoundsError {
    #[error(
        "script total_steps {total_steps} outside [{MIN_ENCOUNTER_SCRIPT_STEPS}, {MAX_ENCOUNTER_SCRIPT_STEPS}]"
    )]
    InvalidScriptStepCount { total_steps: u32 },
    #[error("script step {step} exceeds total_steps {total_steps}")]
    StepOutOfBounds { step: u32, total_steps: u32 },
    #[error("non-monotonic script transition {from_step} -> {to_step}")]
    NonMonotonicStepAdvance { from_step: u32, to_step: u32 },
    #[error("dialogue gate blocked for reader ({reader_book}, {reader_chapter})")]
    SpoilerGateBlocked {
        reader_book: u8,
        reader_chapter: u16,
    },
    #[error("checkpoint integrity verification failed")]
    CheckpointCorrupted,
}

/// Validates encounter script step bounds (`1..=256` total, `current_step <= total_steps`).
///
/// # Errors
///
/// Fails closed if `total_steps` or `current_step` falls outside valid bounds.
pub const fn validate_script_step_bounds_pure(
    current_step: u32,
    total_steps: u32,
) -> Result<(), StoryDuelBoundsError> {
    if total_steps < MIN_ENCOUNTER_SCRIPT_STEPS || total_steps > MAX_ENCOUNTER_SCRIPT_STEPS {
        return Err(StoryDuelBoundsError::InvalidScriptStepCount { total_steps });
    }
    if current_step > total_steps {
        return Err(StoryDuelBoundsError::StepOutOfBounds {
            step: current_step,
            total_steps,
        });
    }
    Ok(())
}

/// Enforces strict single-step monotonic script advancement (`next == current + 1`).
///
/// # Errors
///
/// Fails closed on invalid total bounds, out-of-bounds steps, or skipped/backward jumps.
pub const fn advance_script_step_pure(
    current_step: u32,
    next_step: u32,
    total_steps: u32,
) -> Result<u32, StoryDuelBoundsError> {
    if let Err(err) = validate_script_step_bounds_pure(current_step, total_steps) {
        return Err(err);
    }
    if next_step > total_steps {
        return Err(StoryDuelBoundsError::StepOutOfBounds {
            step: next_step,
            total_steps,
        });
    }
    let Some(expected) = current_step.checked_add(1) else {
        return Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: current_step,
            to_step: next_step,
        });
    };
    if next_step != expected {
        return Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: current_step,
            to_step: next_step,
        });
    }
    Ok(next_step)
}

/// Pure chapter-indexed lexicographic spoiler gate predicate.
/// Returns `true` strictly when `(reader_book, reader_chapter) >= (min_book, min_chapter)`.
#[must_use]
pub const fn is_dialogue_gate_unlocked_pure(
    reader_book: u8,
    reader_chapter: u16,
    min_book: u8,
    min_chapter: u16,
) -> bool {
    if reader_book > min_book {
        true
    } else if reader_book < min_book {
        false
    } else {
        reader_chapter >= min_chapter
    }
}

/// Returns `true` strictly from Book 5A (`5`) onward for restricted late-arc aliases.
#[must_use]
pub const fn is_book_5a_restricted_alias_allowed_pure(reader_book: u8) -> bool {
    reader_book >= SPOILER_BOOK_5A_GATE
}

/// Validates a dialogue cue against both chapter-indexed visibility and the Book 5A gate.
///
/// # Errors
///
/// Returns [`StoryDuelBoundsError::SpoilerGateBlocked`] on any future or pre-5A gated cue.
pub const fn check_dialogue_line_allowed(
    reader_book: u8,
    reader_chapter: u16,
    min_book: u8,
    min_chapter: u16,
    is_restricted_alias: bool,
) -> Result<(), StoryDuelBoundsError> {
    if !is_dialogue_gate_unlocked_pure(reader_book, reader_chapter, min_book, min_chapter) {
        return Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book,
            reader_chapter,
        });
    }
    if is_restricted_alias && !is_book_5a_restricted_alias_allowed_pure(reader_book) {
        return Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book,
            reader_chapter,
        });
    }
    Ok(())
}

/// Serializable tamper-evident encounter checkpoint snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterCheckpoint {
    pub encounter_id: u32,
    pub book_index: u8,
    pub chapter_index: u16,
    pub script_step: u32,
    pub total_steps: u32,
    pub player_life: u16,
    pub boss_phase: u8,
    pub integrity_seal: u64,
}

const SEAL_PRIME_A: u64 = 0x9e37_79b9_7f4a_7c15;
const SEAL_PRIME_B: u64 = 0xbf58_476d_1ce4_e5b9;

const fn mix_word(acc: u64, word: u64) -> u64 {
    let x = (acc ^ word).wrapping_mul(SEAL_PRIME_A);
    x.rotate_left(23).wrapping_add(SEAL_PRIME_B)
}

/// Computes a deterministic 64-bit integrity seal over all checkpoint payload fields.
#[must_use]
pub const fn compute_checkpoint_seal(cp: &EncounterCheckpoint) -> u64 {
    let mut acc = SEAL_PRIME_A;
    acc = mix_word(acc, cp.encounter_id as u64);
    acc = mix_word(acc, cp.book_index as u64);
    acc = mix_word(acc, cp.chapter_index as u64);
    acc = mix_word(acc, cp.script_step as u64);
    acc = mix_word(acc, cp.total_steps as u64);
    acc = mix_word(acc, cp.player_life as u64);
    acc = mix_word(acc, cp.boss_phase as u64);
    acc
}

/// Builds and seals a validated encounter checkpoint snapshot.
///
/// # Errors
///
/// Fails closed if `script_step` or `total_steps` violates bounds.
pub const fn save_encounter_checkpoint(
    encounter_id: u32,
    book_index: u8,
    chapter_index: u16,
    script_step: u32,
    total_steps: u32,
    player_life: u16,
    boss_phase: u8,
) -> Result<EncounterCheckpoint, StoryDuelBoundsError> {
    if let Err(err) = validate_script_step_bounds_pure(script_step, total_steps) {
        return Err(err);
    }
    let mut cp = EncounterCheckpoint {
        encounter_id,
        book_index,
        chapter_index,
        script_step,
        total_steps,
        player_life,
        boss_phase,
        integrity_seal: 0,
    };
    cp.integrity_seal = compute_checkpoint_seal(&cp);
    Ok(cp)
}

/// Validates script bounds and exact integrity seal before restoring a checkpoint.
///
/// # Errors
///
/// Returns [`StoryDuelBoundsError::CheckpointCorrupted`] on any payload tamper,
/// or step-bound errors if bounds were violated.
pub const fn restore_encounter_checkpoint(
    cp: &EncounterCheckpoint,
) -> Result<EncounterCheckpoint, StoryDuelBoundsError> {
    if let Err(err) = validate_script_step_bounds_pure(cp.script_step, cp.total_steps) {
        return Err(err);
    }
    if compute_checkpoint_seal(cp) != cp.integrity_seal {
        return Err(StoryDuelBoundsError::CheckpointCorrupted);
    }
    Ok(*cp)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_script_step_monotonic_and_bounded() {
        let cur: u32 = kani::any();
        let next: u32 = kani::any();
        let total: u32 = kani::any();

        let res = advance_script_step_pure(cur, next, total);
        if let Ok(step) = res {
            assert!(total >= MIN_ENCOUNTER_SCRIPT_STEPS && total <= MAX_ENCOUNTER_SCRIPT_STEPS);
            assert!(cur < total);
            assert_eq!(step, cur + 1);
            assert!(step <= total);
        }
    }

    #[kani::proof]
    fn kani_dialogue_gate_blocks_future_and_pre_5a_spoilers() {
        let r_book: u8 = kani::any();
        let r_chap: u16 = kani::any();
        let min_book: u8 = kani::any();
        let min_chap: u16 = kani::any();
        let restricted: bool = kani::any();

        let res = check_dialogue_line_allowed(r_book, r_chap, min_book, min_chap, restricted);
        if r_book < min_book || (r_book == min_book && r_chap < min_chap) {
            assert!(res.is_err());
        }
        if restricted && r_book < SPOILER_BOOK_5A_GATE {
            assert!(res.is_err());
        }
    }
}
