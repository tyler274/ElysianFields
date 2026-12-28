//! 4-raider PvPvE betrayal window state machine, exact extraction-timer
//! conservation, remainder-exact loot split conservation, and starter-deck
//! immunity verification.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `ef_core::digest::fnv1a_64` and `crate::raid_extraction_and_safety`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::raid_extraction_and_safety::{
    RAID_SEAT_COUNT, RaidSeatOutcome, RaidSeatVaultState, settle_raid_seat_outcome,
};

/// Minimum permitted extraction countdown duration in seconds.
pub const MIN_EXTRACTION_TIMER_SECS: u32 = 15;

/// Default extraction countdown duration in seconds.
pub const DEFAULT_EXTRACTION_TIMER_SECS: u32 = 90;

/// Maximum permitted extraction countdown duration in seconds.
pub const MAX_EXTRACTION_TIMER_SECS: u32 = 300;

/// Phases of the 4-raider PvPvE betrayal and extraction window FSM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetrayalWindowPhase {
    /// Initial protected co-op phase (betrayal disallowed).
    LockedCoOp,
    /// Betrayal window open; seats may defect once.
    BetrayalOpen,
    /// Extraction beacon active; timer counts down to settlement.
    ExtractionActive,
    /// Terminal settled state.
    Resolved,
}

/// Fail-closed validation errors for betrayal window and loot split guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum BetrayalWindowError {
    #[error("operation disallowed in phase {phase:?}")]
    InvalidPhase { phase: BetrayalWindowPhase },
    #[error("seat {seat} out of bounds for {RAID_SEAT_COUNT}-raider pod")]
    SeatOutOfBounds { seat: u8 },
    #[error("seat {seat} already declared betrayal")]
    AlreadyBetrayed { seat: u8 },
    #[error("loot split weights sum to zero")]
    ZeroTotalWeights,
}

/// Clamps raw extraction countdown duration into `15..=300` seconds.
#[must_use]
pub const fn clamp_extraction_timer_secs(raw_secs: u32) -> u32 {
    if raw_secs < MIN_EXTRACTION_TIMER_SECS {
        MIN_EXTRACTION_TIMER_SECS
    } else if raw_secs > MAX_EXTRACTION_TIMER_SECS {
        MAX_EXTRACTION_TIMER_SECS
    } else {
        raw_secs
    }
}

/// Pure single-tick extraction timer advancement preserving exact conservation:
/// `next_remaining + next_elapsed == remaining + elapsed`.
#[must_use]
pub const fn tick_extraction_timer_pure(
    remaining_secs: u32,
    elapsed_secs: u32,
    dt_secs: u32,
) -> (u32, u32) {
    let step = if dt_secs < remaining_secs {
        dt_secs
    } else {
        remaining_secs
    };
    (remaining_secs - step, elapsed_secs.saturating_add(step))
}

/// Splits `total_loot` across `RAID_SEAT_COUNT` seats proportionally to `weights`
/// using exact `u128` integer division plus deterministic remainder distribution.
///
/// Guarantees: `shares[0] + shares[1] + shares[2] + shares[3] == total_loot`
/// with zero rounding loss, zero duplication, and zero overflow.
///
/// # Errors
///
/// Returns [`BetrayalWindowError::ZeroTotalWeights`] when all weights are `0`.
pub fn split_loot_exact_conserved(
    total_loot: u64,
    weights: [u32; RAID_SEAT_COUNT],
) -> Result<[u64; RAID_SEAT_COUNT], BetrayalWindowError> {
    let weight_sum: u128 = weights.iter().map(|&w| u128::from(w)).sum();
    if weight_sum == 0 {
        return Err(BetrayalWindowError::ZeroTotalWeights);
    }
    let total_u128 = u128::from(total_loot);
    let mut shares = [0_u64; RAID_SEAT_COUNT];
    let mut assigned_sum = 0_u64;
    for i in 0..RAID_SEAT_COUNT {
        let floor_share = ((total_u128 * u128::from(weights[i])) / weight_sum) as u64;
        shares[i] = floor_share;
        assigned_sum = assigned_sum.saturating_add(floor_share);
    }
    let mut remainder = total_loot.saturating_sub(assigned_sum);
    for i in 0..RAID_SEAT_COUNT {
        if remainder == 0 {
            break;
        }
        if weights[i] > 0 {
            shares[i] = shares[i].saturating_add(1);
            remainder -= 1;
        }
    }
    // Second safety loop in case remainder exceeded weighted seat count (unreachable
    // mathematically since floor error per seat < 1, kept defensive).
    let mut idx = 0;
    while remainder > 0 {
        if weights[idx] > 0 {
            shares[idx] = shares[idx].saturating_add(1);
            remainder -= 1;
        }
        idx = (idx + 1) % RAID_SEAT_COUNT;
    }
    Ok(shares)
}

/// 4-raider betrayal window and extraction timer state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalExtractionState {
    pub phase: BetrayalWindowPhase,
    pub betrayer_mask: u8,
    pub total_timer_secs: u32,
    pub remaining_secs: u32,
    pub elapsed_secs: u32,
}

impl Default for BetrayalExtractionState {
    fn default() -> Self {
        Self::new(DEFAULT_EXTRACTION_TIMER_SECS)
    }
}

impl BetrayalExtractionState {
    /// Creates a fresh locked co-op raid state with clamped extraction timer.
    #[must_use]
    pub const fn new(raw_timer_secs: u32) -> Self {
        let total = clamp_extraction_timer_secs(raw_timer_secs);
        Self {
            phase: BetrayalWindowPhase::LockedCoOp,
            betrayer_mask: 0,
            total_timer_secs: total,
            remaining_secs: total,
            elapsed_secs: 0,
        }
    }

    /// Returns `true` when `remaining_secs + elapsed_secs == total_timer_secs`.
    #[must_use]
    pub const fn is_timer_conserved(&self) -> bool {
        self.remaining_secs.saturating_add(self.elapsed_secs) == self.total_timer_secs
    }

    /// Opens the betrayal window from `LockedCoOp`.
    ///
    /// # Errors
    ///
    /// Fails closed if not in `LockedCoOp`.
    pub fn open_betrayal_window(&mut self) -> Result<(), BetrayalWindowError> {
        if self.phase != BetrayalWindowPhase::LockedCoOp {
            return Err(BetrayalWindowError::InvalidPhase { phase: self.phase });
        }
        self.phase = BetrayalWindowPhase::BetrayalOpen;
        Ok(())
    }

    /// Records a raider defection while the betrayal window is open.
    ///
    /// # Errors
    ///
    /// Fails closed if phase is not `BetrayalOpen`, seat is invalid, or seat already betrayed.
    pub fn declare_betrayal(&mut self, seat: u8) -> Result<(), BetrayalWindowError> {
        if self.phase != BetrayalWindowPhase::BetrayalOpen {
            return Err(BetrayalWindowError::InvalidPhase { phase: self.phase });
        }
        if usize::from(seat) >= RAID_SEAT_COUNT {
            return Err(BetrayalWindowError::SeatOutOfBounds { seat });
        }
        let bit = 1_u8 << seat;
        if (self.betrayer_mask & bit) != 0 {
            return Err(BetrayalWindowError::AlreadyBetrayed { seat });
        }
        self.betrayer_mask |= bit;
        Ok(())
    }

    /// Starts the extraction countdown from `BetrayalOpen`.
    ///
    /// # Errors
    ///
    /// Fails closed if not in `BetrayalOpen`.
    pub fn start_extraction(&mut self) -> Result<(), BetrayalWindowError> {
        if self.phase != BetrayalWindowPhase::BetrayalOpen {
            return Err(BetrayalWindowError::InvalidPhase { phase: self.phase });
        }
        self.phase = BetrayalWindowPhase::ExtractionActive;
        Ok(())
    }

    /// Advances the extraction timer, auto-transitioning to `Resolved` at `0`.
    ///
    /// # Errors
    ///
    /// Fails closed if not in `ExtractionActive`.
    pub fn tick_extraction(&mut self, dt_secs: u32) -> Result<(), BetrayalWindowError> {
        if self.phase != BetrayalWindowPhase::ExtractionActive {
            return Err(BetrayalWindowError::InvalidPhase { phase: self.phase });
        }
        let (next_rem, next_el) =
            tick_extraction_timer_pure(self.remaining_secs, self.elapsed_secs, dt_secs);
        self.remaining_secs = next_rem;
        self.elapsed_secs = next_el;
        if self.remaining_secs == 0 {
            self.phase = BetrayalWindowPhase::Resolved;
        }
        Ok(())
    }

    /// Computes a deterministic digest reusing `ef_core::digest::fnv1a_64`.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut bytes = [0_u8; 14];
        bytes[0] = self.phase as u8;
        bytes[1] = self.betrayer_mask;
        bytes[2..6].copy_from_slice(&self.total_timer_secs.to_le_bytes());
        bytes[6..10].copy_from_slice(&self.remaining_secs.to_le_bytes());
        bytes[10..14].copy_from_slice(&self.elapsed_secs.to_le_bytes());
        fnv1a_64(&bytes)
    }
}

/// Settles a raider vault via [`settle_raid_seat_outcome`] and verifies starter-deck,
/// learned-design, and banked-material immunity under every outcome.
#[must_use]
pub fn settle_raider_with_starter_immunity(
    seat: RaidSeatVaultState,
    outcome: RaidSeatOutcome,
) -> (RaidSeatVaultState, bool) {
    let settled = settle_raid_seat_outcome(seat, outcome);
    let immune = settled.starter_decks_count == seat.starter_decks_count
        && settled.learned_design_mask == seat.learned_design_mask
        && settled.banked_materials >= seat.banked_materials;
    (settled, immune)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_extraction_timer_conserved_monotonic() {
        let total = clamp_extraction_timer_secs(kani::any());
        let elapsed: u32 = kani::any::<u32>() % (total + 1);
        let remaining = total - elapsed;
        let dt: u32 = kani::any();

        let (next_rem, next_el) = tick_extraction_timer_pure(remaining, elapsed, dt);
        assert!(next_rem <= remaining);
        assert!(next_el >= elapsed);
        assert_eq!(next_rem + next_el, total);
    }

    #[kani::proof]
    fn kani_loot_split_exact_sum_and_starter_immunity() {
        let total_loot: u64 = kani::any();
        let weights = [
            kani::any::<u32>() % 100,
            kani::any::<u32>() % 100,
            kani::any::<u32>() % 100,
            kani::any::<u32>() % 100,
        ];
        if let Ok(shares) = split_loot_exact_conserved(total_loot, weights) {
            let sum = shares[0] + shares[1] + shares[2] + shares[3];
            assert_eq!(sum, total_loot);
        }

        let seat = RaidSeatVaultState {
            seat_index: kani::any::<u8>() % 4,
            starter_decks_count: kani::any(),
            learned_design_mask: kani::any(),
            banked_materials: kani::any(),
            pending_raid_materials: kani::any(),
            forfeited_raid_materials: kani::any(),
        };
        let tag: u8 = kani::any::<u8>() % 3;
        let outcome = match tag {
            0 => RaidSeatOutcome::Extracted,
            1 => RaidSeatOutcome::Eliminated,
            _ => RaidSeatOutcome::Betrayed,
        };
        let (_, immune) = settle_raider_with_starter_immunity(seat, outcome);
        assert!(immune);
    }
}
