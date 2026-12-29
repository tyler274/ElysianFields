//! Pure-integer Arena London Mulligan bottom-N conservation (CR 103.5),
//! Best-of-Three `60`-card maindeck / `15`-card sideboard pool preservation,
//! and per-phase turn-stop overrides interacting with Arena-style auto-pass.
//!
//! Pure-Rust, zero-Bevy default features, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII.
//! Reuses `crate::priority_stops::{ControlMode, PriorityStopConfig}` and
//! `ef_mtg_rules::StepOrPhase`.

use std::collections::BTreeSet;

use ef_mtg_rules::StepOrPhase;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::priority_stops::{ControlMode, PriorityStopConfig};

/// Canonical opening hand size before London Mulligan bottoming.
pub const LONDON_STARTING_HAND_SIZE: u16 = 7;
/// Maximum legal London Mulligan iterations (`0..=7`).
pub const MAX_LONDON_MULLIGANS: u16 = 7;
/// Minimum legal Best-of-Three constructed maindeck size.
pub const BO3_MIN_MAINDECK_CARDS: u16 = 60;
/// Maximum legal Best-of-Three constructed sideboard size.
pub const BO3_MAX_SIDEBOARD_CARDS: u16 = 15;
/// Standard total card count across a `60`-card maindeck + `15`-card sideboard.
pub const BO3_TOTAL_POOL_CARDS: u16 = BO3_MIN_MAINDECK_CARDS + BO3_MAX_SIDEBOARD_CARDS;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MULLIGAN_TURN_STOP_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by London Mulligan partition or Bo3 sideboard validation.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MulliganSideboardError {
    #[error("mulligan count {mulligan_count} exceeds max {MAX_LONDON_MULLIGANS}")]
    MulliganCountOutOfRange { mulligan_count: u16 },
    #[error("bottomed card count {got} does not match required {required}")]
    WrongBottomCount { got: usize, required: usize },
    #[error("duplicate card id {card_id} detected in mulligan partition")]
    DuplicateCardId { card_id: u32 },
    #[error("bottomed card id {card_id} is not present in drawn hand")]
    BottomCardNotInHand { card_id: u32 },
    #[error("Bo3 swap violates maindeck/sideboard invariants (main={main}, side={side})")]
    InvalidBo3Swap { main: u16, side: u16 },
    #[error("card id {card_id} missing from expected zone during Bo3 swap")]
    MissingSwapCard { card_id: u32 },
}

/// Pure-integer outcome for London Mulligan hand/library conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LondonMulliganPlan {
    pub deck_total: u16,
    pub mulligan_count: u16,
    pub drawn_hand: u16,
    pub kept_hand: u16,
    pub bottomed_cards: u16,
    pub remaining_library: u16,
    pub valid: bool,
}

/// Computes and validates exact London Mulligan card conservation.
#[must_use]
pub const fn compute_london_mulligan_pure(
    deck_total: u16,
    mulligan_count: u16,
    bottom_selected: u16,
) -> LondonMulliganPlan {
    let drawn_hand = if deck_total < LONDON_STARTING_HAND_SIZE {
        deck_total
    } else {
        LONDON_STARTING_HAND_SIZE
    };
    let required_bottoms = if mulligan_count < drawn_hand {
        mulligan_count
    } else {
        drawn_hand
    };

    if mulligan_count > MAX_LONDON_MULLIGANS || bottom_selected != required_bottoms {
        return LondonMulliganPlan {
            deck_total,
            mulligan_count,
            drawn_hand,
            kept_hand: 0,
            bottomed_cards: 0,
            remaining_library: deck_total,
            valid: false,
        };
    }

    let kept_hand = drawn_hand - bottom_selected;
    let remaining_library = (deck_total - drawn_hand) + bottom_selected;
    LondonMulliganPlan {
        deck_total,
        mulligan_count,
        drawn_hand,
        kept_hand,
        bottomed_cards: bottom_selected,
        remaining_library,
        valid: true,
    }
}

/// Concrete result of partitioning a drawn hand into kept hand + bottomed cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LondonMulliganOutcome {
    pub mulligan_count: u16,
    pub kept_hand_ids: Vec<u32>,
    pub resulting_library_ids: Vec<u32>,
    pub bottomed_ids: Vec<u32>,
}

/// Validates and applies a London Mulligan keep/bottom split with exact conservation.
pub fn apply_london_mulligan_partition(
    remaining_library_ids: &[u32],
    drawn_hand_ids: &[u32],
    bottom_ids: &[u32],
    mulligan_count: u16,
) -> Result<LondonMulliganOutcome, MulliganSideboardError> {
    if mulligan_count > MAX_LONDON_MULLIGANS {
        return Err(MulliganSideboardError::MulliganCountOutOfRange { mulligan_count });
    }
    let required = usize::from(mulligan_count).min(drawn_hand_ids.len());
    if bottom_ids.len() != required {
        return Err(MulliganSideboardError::WrongBottomCount {
            got: bottom_ids.len(),
            required,
        });
    }

    let mut seen_all = BTreeSet::new();
    for &id in remaining_library_ids {
        if !seen_all.insert(id) {
            return Err(MulliganSideboardError::DuplicateCardId { card_id: id });
        }
    }
    let mut hand_set = BTreeSet::new();
    for &id in drawn_hand_ids {
        if !seen_all.insert(id) {
            return Err(MulliganSideboardError::DuplicateCardId { card_id: id });
        }
        let _ = hand_set.insert(id);
    }

    let mut bottom_set = BTreeSet::new();
    for &id in bottom_ids {
        if !hand_set.contains(&id) {
            return Err(MulliganSideboardError::BottomCardNotInHand { card_id: id });
        }
        if !bottom_set.insert(id) {
            return Err(MulliganSideboardError::DuplicateCardId { card_id: id });
        }
    }

    let kept_hand_ids: Vec<u32> = drawn_hand_ids
        .iter()
        .copied()
        .filter(|id| !bottom_set.contains(id))
        .collect();
    let mut resulting_library_ids = remaining_library_ids.to_vec();
    resulting_library_ids.extend_from_slice(bottom_ids);

    Ok(LondonMulliganOutcome {
        mulligan_count,
        kept_hand_ids,
        resulting_library_ids,
        bottomed_ids: bottom_ids.to_vec(),
    })
}

/// Pure-integer Best-of-Three maindeck/sideboard counts after a swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bo3PoolCounts {
    pub maindeck: u16,
    pub sideboard: u16,
    pub total: u16,
    pub valid: bool,
}

/// Evaluates a Bo3 swap preserving exact total card count, `main >= 60`,
/// and `side <= 15` with zero underflow or overflow.
#[must_use]
pub const fn apply_bo3_swap_pure(
    main_before: u16,
    side_before: u16,
    to_sideboard: u16,
    to_maindeck: u16,
) -> Bo3PoolCounts {
    let Some(total_before) = main_before.checked_add(side_before) else {
        return Bo3PoolCounts {
            maindeck: main_before,
            sideboard: side_before,
            total: 0,
            valid: false,
        };
    };

    if main_before < BO3_MIN_MAINDECK_CARDS
        || side_before > BO3_MAX_SIDEBOARD_CARDS
        || to_sideboard > main_before
        || to_maindeck > side_before
    {
        return Bo3PoolCounts {
            maindeck: main_before,
            sideboard: side_before,
            total: total_before,
            valid: false,
        };
    }

    let main_after_sub = main_before - to_sideboard;
    let Some(main_after) = main_after_sub.checked_add(to_maindeck) else {
        return Bo3PoolCounts {
            maindeck: main_before,
            sideboard: side_before,
            total: total_before,
            valid: false,
        };
    };
    let side_after_sub = side_before - to_maindeck;
    let Some(side_after) = side_after_sub.checked_add(to_sideboard) else {
        return Bo3PoolCounts {
            maindeck: main_before,
            sideboard: side_before,
            total: total_before,
            valid: false,
        };
    };

    if main_after < BO3_MIN_MAINDECK_CARDS || side_after > BO3_MAX_SIDEBOARD_CARDS {
        return Bo3PoolCounts {
            maindeck: main_before,
            sideboard: side_before,
            total: total_before,
            valid: false,
        };
    }

    Bo3PoolCounts {
        maindeck: main_after,
        sideboard: side_after,
        total: total_before,
        valid: true,
    }
}

/// Stateful Best-of-Three maindeck + sideboard pool enforcing exact swaps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bo3DecklistPool {
    pub maindeck_cards: Vec<u32>,
    pub sideboard_cards: Vec<u32>,
}

impl Bo3DecklistPool {
    /// Swaps `out_from_main` into the sideboard and `in_from_side` into the maindeck.
    pub fn swap_cards(
        &mut self,
        out_from_main: &[u32],
        in_from_side: &[u32],
    ) -> Result<Bo3PoolCounts, MulliganSideboardError> {
        let Ok(main_before) = u16::try_from(self.maindeck_cards.len()) else {
            return Err(MulliganSideboardError::InvalidBo3Swap {
                main: u16::MAX,
                side: u16::try_from(self.sideboard_cards.len()).unwrap_or(u16::MAX),
            });
        };
        let Ok(side_before) = u16::try_from(self.sideboard_cards.len()) else {
            return Err(MulliganSideboardError::InvalidBo3Swap {
                main: main_before,
                side: u16::MAX,
            });
        };
        let (Ok(to_side), Ok(to_main)) = (
            u16::try_from(out_from_main.len()),
            u16::try_from(in_from_side.len()),
        ) else {
            return Err(MulliganSideboardError::InvalidBo3Swap {
                main: main_before,
                side: side_before,
            });
        };
        let check = apply_bo3_swap_pure(main_before, side_before, to_side, to_main);
        if !check.valid {
            return Err(MulliganSideboardError::InvalidBo3Swap {
                main: main_before,
                side: side_before,
            });
        }

        let mut next_main = self.maindeck_cards.clone();
        let mut next_side = self.sideboard_cards.clone();
        let mut moved_to_side = Vec::with_capacity(out_from_main.len());
        for &id in out_from_main {
            let Some(pos) = next_main.iter().position(|&c| c == id) else {
                return Err(MulliganSideboardError::MissingSwapCard { card_id: id });
            };
            moved_to_side.push(next_main.swap_remove(pos));
        }
        let mut moved_to_main = Vec::with_capacity(in_from_side.len());
        for &id in in_from_side {
            let Some(pos) = next_side.iter().position(|&c| c == id) else {
                return Err(MulliganSideboardError::MissingSwapCard { card_id: id });
            };
            moved_to_main.push(next_side.swap_remove(pos));
        }

        next_main.extend(moved_to_main);
        next_side.extend(moved_to_side);
        self.maindeck_cards = next_main;
        self.sideboard_cards = next_side;
        Ok(check)
    }
}

/// Pure-integer precedence decision for per-phase turn-stop overrides vs auto-pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStopOverrideDecision {
    PauseFullControl,
    PauseExplicitStop,
    PauseLegalActionAvailable,
    AutoPass,
}

/// Evaluates whether a phase pauses or auto-passes.
///
/// Explicit stops and `full_control` unconditionally override auto-pass, and
/// `AutoPass` is emitted ONLY when `!full_control && !has_phase_stop && legal_action_count == 0`.
#[must_use]
pub const fn evaluate_turn_stop_override_pure(
    full_control: bool,
    has_phase_stop: bool,
    legal_action_count: u32,
) -> TurnStopOverrideDecision {
    if full_control {
        TurnStopOverrideDecision::PauseFullControl
    } else if has_phase_stop {
        TurnStopOverrideDecision::PauseExplicitStop
    } else if legal_action_count > 0 {
        TurnStopOverrideDecision::PauseLegalActionAvailable
    } else {
        TurnStopOverrideDecision::AutoPass
    }
}

/// Evaluates per-phase turn-stop override directly from the crate's [`PriorityStopConfig`].
#[must_use]
pub fn evaluate_phase_stop_with_config(
    phase: StepOrPhase,
    is_own_turn: bool,
    legal_action_count: u32,
    config: &PriorityStopConfig,
) -> TurnStopOverrideDecision {
    let full_control = config.control_mode == ControlMode::FullControl;
    let has_phase_stop = if is_own_turn {
        config.own_turn_stops.contains(&phase)
    } else {
        config.opponent_turn_stops.contains(&phase)
    };
    evaluate_turn_stop_override_pure(full_control, has_phase_stop, legal_action_count)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves London Mulligan exact card conservation and Bo3 `60+ / <=15`
    /// sideboard swap conservation across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_london_mulligan_and_bo3_conservation() {
        let deck_total: u16 = kani::any();
        let mulligan_count: u16 = kani::any();
        let bottom_selected: u16 = kani::any();
        let plan = compute_london_mulligan_pure(deck_total, mulligan_count, bottom_selected);
        if plan.valid {
            assert!(plan.mulligan_count <= MAX_LONDON_MULLIGANS);
            assert!(plan.kept_hand + plan.bottomed_cards == plan.drawn_hand);
            assert!(plan.kept_hand + plan.remaining_library == plan.deck_total);
        }

        let main_before: u16 = kani::any();
        let side_before: u16 = kani::any();
        let to_side: u16 = kani::any();
        let to_main: u16 = kani::any();
        let bo3 = apply_bo3_swap_pure(main_before, side_before, to_side, to_main);
        if bo3.valid {
            assert!(bo3.maindeck >= BO3_MIN_MAINDECK_CARDS);
            assert!(bo3.sideboard <= BO3_MAX_SIDEBOARD_CARDS);
            assert!(bo3.maindeck + bo3.sideboard == bo3.total);
            assert!(bo3.total == main_before + side_before);
        }
    }

    /// Proves explicit per-phase stop and full-control override auto-pass, and
    /// auto-pass occurs strictly when zero stops and zero legal actions exist,
    /// with zero assumption escapes.
    #[kani::proof]
    fn verify_turn_stop_override_precedence() {
        let full_control: bool = kani::any();
        let has_phase_stop: bool = kani::any();
        let legal_action_count: u32 = kani::any();
        let decision =
            evaluate_turn_stop_override_pure(full_control, has_phase_stop, legal_action_count);

        if full_control {
            assert!(decision == TurnStopOverrideDecision::PauseFullControl);
        } else if has_phase_stop {
            assert!(decision == TurnStopOverrideDecision::PauseExplicitStop);
        } else if legal_action_count > 0 {
            assert!(decision == TurnStopOverrideDecision::PauseLegalActionAvailable);
        } else {
            assert!(decision == TurnStopOverrideDecision::AutoPass);
        }
    }
}
