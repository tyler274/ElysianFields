//! Pure-integer step-gated tutorial progression, hint cooldown throttling, and
//! confirmed skip-all unlocking preserving starter vault ownership.
//!
//! Reuses [`HintTier`] and [`ef_playable_shell::fnv1a_64_digest`]. Zero Bevy,
//! zero floats, zero unordered maps, zero wall-clock calls, zero RNG, and
//! `wasm32-unknown-unknown`-clean.

use ef_playable_shell::fnv1a_64_digest;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::lessons::HintTier;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const TUTORIAL_STEP_GATE_KANI_HARNESS_COUNT: usize = 2;

/// Maximum step count supported by the `u32` completion bitmask (`1..=32`).
pub const MAX_TUTORIAL_STEPS: u8 = 32;

/// Minimum allowed hint cooldown throttle (ms).
pub const MIN_HINT_COOLDOWN_MS: u64 = 500;

/// Default hint cooldown throttle (ms).
pub const DEFAULT_HINT_COOLDOWN_MS: u64 = 4_000;

/// Maximum allowed hint cooldown throttle (ms).
pub const MAX_HINT_COOLDOWN_MS: u64 = 60_000;

/// Typed errors emitted by tutorial step-gate, hint, and skip-all guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StepGateError {
    /// Configured `total_steps` must lie in `1..=MAX_TUTORIAL_STEPS`.
    #[error("invalid tutorial total_steps {total}; expected 1..={MAX_TUTORIAL_STEPS}")]
    InvalidTotalSteps {
        /// Supplied total step count.
        total: u8,
    },

    /// Requested step index is outside `0..total_steps`.
    #[error("tutorial step {requested} is out of range for total {total}")]
    OutOfRangeStep {
        /// Requested step index.
        requested: u8,
        /// Total configured steps.
        total: u8,
    },

    /// Attempted to complete a step before its prerequisite completed.
    #[error("tutorial step {requested} requires prerequisite step {required} first")]
    PrerequisiteNotMet {
        /// Requested step index.
        requested: u8,
        /// Next required sequential step index.
        required: u8,
    },

    /// Requested step was already completed.
    #[error("tutorial step {step} is already completed")]
    AlreadyCompleted {
        /// Already-completed step index.
        step: u8,
    },

    /// Hint request arrived before cooldown elapsed.
    #[error("hint is on cooldown ({remaining_ms} ms remaining)")]
    HintOnCooldown {
        /// Remaining milliseconds before another hint may be issued.
        remaining_ms: u64,
    },

    /// Skip-all requires explicit user confirmation.
    #[error("skip-all tutorial unlock requires explicit confirmation")]
    SkipNotConfirmed,
}

/// Pure-integer state tracking tutorial step gating, hint cooldown, and
/// starter vault ownership preservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialStepGateState {
    /// Total tutorial steps (`1..=MAX_TUTORIAL_STEPS`).
    pub total_steps: u8,
    /// Bitmask of steps actually completed (`bit i` = step `i`).
    pub completed_mask: u32,
    /// Current sequential frontier step (`0..=total_steps`).
    pub current_step: u8,
    /// Whether the user explicitly confirmed skip-all.
    pub skipped_all: bool,
    /// Soulbound starter deck card count (never mutated by skip-all/steps).
    pub starter_vault_cards: u16,
    /// Integrity flag for starter vault ownership.
    pub starter_vault_intact: bool,
    /// Current adaptive hint escalation tier.
    pub hint_tier: HintTier,
    /// Timestamp (ms) of the previous issued hint, if any.
    pub last_hint_ms: Option<u64>,
    /// Cooldown duration (ms) enforced between consecutive hints.
    pub hint_cooldown_ms: u64,
}

impl TutorialStepGateState {
    /// Creates a new sequential tutorial gate state with a default cooldown.
    pub const fn new(
        total_steps: u8,
        starter_vault_cards: u16,
        hint_cooldown_ms: u64,
    ) -> Result<Self, StepGateError> {
        if total_steps == 0 || total_steps > MAX_TUTORIAL_STEPS {
            return Err(StepGateError::InvalidTotalSteps { total: total_steps });
        }
        Ok(Self {
            total_steps,
            completed_mask: 0,
            current_step: 0,
            skipped_all: false,
            starter_vault_cards,
            starter_vault_intact: true,
            hint_tier: HintTier::Nudge,
            last_hint_ms: None,
            hint_cooldown_ms: clamp_hint_cooldown_ms_pure(hint_cooldown_ms),
        })
    }

    /// Returns `true` when `step_index` is marked completed in `completed_mask`.
    #[must_use]
    pub const fn is_step_completed(self, step_index: u8) -> bool {
        if step_index >= MAX_TUTORIAL_STEPS {
            return false;
        }
        (self.completed_mask & (1_u32 << (step_index as u32))) != 0
    }

    /// Returns the number of actually completed steps (excluding skipped ones).
    #[must_use]
    pub const fn completed_count(self) -> u32 {
        self.completed_mask.count_ones()
    }
}

/// Clamps a raw hint cooldown duration into `MIN_HINT_COOLDOWN_MS..=MAX_HINT_COOLDOWN_MS`.
#[must_use]
pub const fn clamp_hint_cooldown_ms_pure(raw_ms: u64) -> u64 {
    if raw_ms < MIN_HINT_COOLDOWN_MS {
        MIN_HINT_COOLDOWN_MS
    } else if raw_ms > MAX_HINT_COOLDOWN_MS {
        MAX_HINT_COOLDOWN_MS
    } else {
        raw_ms
    }
}

/// Returns `true` when a feature gated on `required_step` is unlocked.
#[must_use]
pub const fn is_feature_unlocked_pure(state: TutorialStepGateState, required_step: u8) -> bool {
    state.skipped_all || state.current_step >= required_step
}

/// Advances tutorial progression by completing `step_index` in strict
/// monotonic order (`step_index == state.current_step`).
///
/// Rejects out-of-range steps, already-completed steps, and attempts to skip
/// prerequisite steps without an explicit skip-all confirmation.
pub const fn try_complete_step_pure(
    state: TutorialStepGateState,
    step_index: u8,
) -> Result<TutorialStepGateState, StepGateError> {
    if state.total_steps == 0 || state.total_steps > MAX_TUTORIAL_STEPS {
        return Err(StepGateError::InvalidTotalSteps {
            total: state.total_steps,
        });
    }
    if step_index >= state.total_steps {
        return Err(StepGateError::OutOfRangeStep {
            requested: step_index,
            total: state.total_steps,
        });
    }
    let bit = 1_u32 << (step_index as u32);
    if (state.completed_mask & bit) != 0 {
        return Err(StepGateError::AlreadyCompleted { step: step_index });
    }
    if step_index != state.current_step {
        return Err(StepGateError::PrerequisiteNotMet {
            requested: step_index,
            required: state.current_step,
        });
    }
    Ok(TutorialStepGateState {
        completed_mask: state.completed_mask | bit,
        current_step: state.current_step.saturating_add(1),
        ..state
    })
}

/// Issues the next escalated [`HintTier`] if the cooldown window has elapsed.
///
/// Clock rollback (`now_ms < last_hint_ms`) saturates elapsed time to `0` and
/// fails closed with `HintOnCooldown`.
pub const fn try_request_hint_pure(
    state: TutorialStepGateState,
    now_ms: u64,
) -> Result<(TutorialStepGateState, HintTier), StepGateError> {
    let cooldown = clamp_hint_cooldown_ms_pure(state.hint_cooldown_ms);
    if let Some(last) = state.last_hint_ms {
        let elapsed = now_ms.saturating_sub(last);
        if elapsed < cooldown {
            return Err(StepGateError::HintOnCooldown {
                remaining_ms: cooldown - elapsed,
            });
        }
    }
    let issued = match state.last_hint_ms {
        None => state.hint_tier,
        Some(_) => state.hint_tier.escalate(),
    };
    let next = TutorialStepGateState {
        hint_tier: issued,
        last_hint_ms: Some(now_ms),
        hint_cooldown_ms: cooldown,
        ..state
    };
    Ok((next, issued))
}

/// Unlocks all tutorial-gated features after explicit confirmation without
/// corrupting `completed_mask` or starter vault ownership.
pub const fn try_skip_all_tutorial_pure(
    state: TutorialStepGateState,
    confirmed: bool,
) -> Result<TutorialStepGateState, StepGateError> {
    if state.total_steps == 0 || state.total_steps > MAX_TUTORIAL_STEPS {
        return Err(StepGateError::InvalidTotalSteps {
            total: state.total_steps,
        });
    }
    if !confirmed {
        return Err(StepGateError::SkipNotConfirmed);
    }
    Ok(TutorialStepGateState {
        current_step: state.total_steps,
        skipped_all: true,
        ..state
    })
}

/// Deterministic 64-bit FNV-1a digest over a [`TutorialStepGateState`].
#[must_use]
pub fn tutorial_gate_digest(state: &TutorialStepGateState) -> u64 {
    let mut buf = [0_u8; 29];
    buf[0] = state.total_steps;
    buf[1..5].copy_from_slice(&state.completed_mask.to_le_bytes());
    buf[5] = state.current_step;
    buf[6] = u8::from(state.skipped_all);
    buf[7..9].copy_from_slice(&state.starter_vault_cards.to_le_bytes());
    buf[9] = u8::from(state.starter_vault_intact);
    buf[10] = state.hint_tier.ordinal();
    let (has_last, last_ms) = match state.last_hint_ms {
        Some(ts) => (1_u8, ts),
        None => (0_u8, 0_u64),
    };
    buf[11] = has_last;
    buf[12..20].copy_from_slice(&last_ms.to_le_bytes());
    buf[20..28].copy_from_slice(&state.hint_cooldown_ms.to_le_bytes());
    buf[28] = 0;
    fnv1a_64_digest(&buf)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_step_gate_strict_monotonic_and_no_prereq_skip() {
        let total = (kani::any::<u8>() % MAX_TUTORIAL_STEPS) + 1;
        let current = kani::any::<u8>() % (total + 1);
        let requested = kani::any::<u8>();
        let vault_cards = kani::any::<u16>();
        let vault_intact = kani::any::<bool>();
        let state = TutorialStepGateState {
            total_steps: total,
            completed_mask: 0,
            current_step: current,
            skipped_all: false,
            starter_vault_cards: vault_cards,
            starter_vault_intact: vault_intact,
            hint_tier: HintTier::Nudge,
            last_hint_ms: None,
            hint_cooldown_ms: DEFAULT_HINT_COOLDOWN_MS,
        };

        let result = try_complete_step_pure(state, requested);
        if requested >= total {
            assert_eq!(
                result,
                Err(StepGateError::OutOfRangeStep { requested, total })
            );
        } else if requested != current {
            assert_eq!(
                result,
                Err(StepGateError::PrerequisiteNotMet {
                    requested,
                    required: current,
                })
            );
        } else if let Ok(next) = result {
            assert_eq!(next.current_step, current + 1);
            assert!(next.is_step_completed(requested));
            assert_eq!(next.starter_vault_cards, vault_cards);
            assert_eq!(next.starter_vault_intact, vault_intact);
        }
    }

    #[kani::proof]
    fn prove_hint_cooldown_and_skip_all_preserves_vault() {
        let last_ms = kani::any::<u64>();
        let now_ms = kani::any::<u64>();
        let raw_cd = kani::any::<u64>();
        let vault_cards = kani::any::<u16>();
        let vault_intact = kani::any::<bool>();
        let confirmed = kani::any::<bool>();
        let total = (kani::any::<u8>() % MAX_TUTORIAL_STEPS) + 1;
        let completed_mask = kani::any::<u32>();

        let state = TutorialStepGateState {
            total_steps: total,
            completed_mask,
            current_step: 0,
            skipped_all: false,
            starter_vault_cards: vault_cards,
            starter_vault_intact: vault_intact,
            hint_tier: HintTier::Nudge,
            last_hint_ms: Some(last_ms),
            hint_cooldown_ms: raw_cd,
        };

        let clamped_cd = clamp_hint_cooldown_ms_pure(raw_cd);
        assert!(clamped_cd >= MIN_HINT_COOLDOWN_MS);
        assert!(clamped_cd <= MAX_HINT_COOLDOWN_MS);

        let hint_res = try_request_hint_pure(state, now_ms);
        let elapsed = now_ms.saturating_sub(last_ms);
        if elapsed < clamped_cd {
            assert_eq!(
                hint_res,
                Err(StepGateError::HintOnCooldown {
                    remaining_ms: clamped_cd - elapsed,
                })
            );
        } else {
            assert!(hint_res.is_ok());
        }

        let skip_res = try_skip_all_tutorial_pure(state, confirmed);
        if !confirmed {
            assert_eq!(skip_res, Err(StepGateError::SkipNotConfirmed));
        } else if let Ok(skipped) = skip_res {
            assert!(skipped.skipped_all);
            assert_eq!(skipped.current_step, total);
            assert_eq!(skipped.completed_mask, completed_mask);
            assert_eq!(skipped.starter_vault_cards, vault_cards);
            assert_eq!(skipped.starter_vault_intact, vault_intact);
        }
    }
}
