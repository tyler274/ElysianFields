//! Wave AA clean-room MTG/Commander mechanics kernel
//! (`g182_remaining_ledger_mechanics_aa`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing Wave X types:
//! 1. **Whirlwind Cost-Reduction, Variable Cost Reduction & Custom Spell Factory (CR 601.2f)**.
//! 2. **Token-Batch Prep/Assert & Delayed Dies-Return Complete Contracts (CR 111.10, 603.7, 702.128)**
//!    reusing [`TokenBatchKind`], [`TokenBatchOutcome`], [`activate_token_batch`],
//!    [`DelayedDiesReturn`], and [`DelayedDiesReturnQueue`].
//! 3. **Energy `{E}` & Rad Player Counters (CR 122.1, 725)**.
//! 4. **Possible-Set Combinatorics, Pair Verification & Runner Result Diagnostics (CR 115, 601.2c)**.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g179_aliases_targets_decks_triggers::{
    DelayedDiesReturn, DelayedDiesReturnQueue, TokenBatchKind, TokenBatchOutcome,
    activate_token_batch,
};
use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Whirlwind Cost-Reduction & Custom Spell Factory (CR 601.2f)
// ============================================================================

/// Outcome of computing a Whirlwind-style cost-reduced generic total (CR 601.2f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhirlwindReductionOutcome {
    /// Base generic cost before adjustments.
    pub base_generic: u32,
    /// Cost reduction applied.
    pub reduction: u32,
    /// Additional generic cost/tax added.
    pub additional_cost: u32,
    /// Final generic cost floored at zero.
    pub final_generic: u32,
}

/// Computes `(base_generic + additional_cost) - reduction` floored at zero (`baseWhirlwindTest`).
#[must_use]
pub const fn compute_whirlwind_cost(
    base_generic: u32,
    reduction: u32,
    additional_cost: u32,
) -> WhirlwindReductionOutcome {
    let final_generic = base_generic
        .saturating_add(additional_cost)
        .saturating_sub(reduction);
    WhirlwindReductionOutcome {
        base_generic,
        reduction,
        additional_cost,
        final_generic,
    }
}

/// Outcome of evaluating a self-bounce discounted two-target bounce spell (`testThisTownAintBigEnoughBase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpreeBounceOutcome {
    /// Number of targets bounced (`0..=2`).
    pub bounced_count: usize,
    /// Final generic cost after optional self-bounce discount.
    pub final_generic: u32,
    /// True when target count is strictly valid (`1..=2`).
    pub targets_valid: bool,
}

/// Resolves a variable-cost bounce spell targeting up to 2 nonland permanents (CR 601.2f).
#[must_use]
pub const fn resolve_this_town_bounce(
    base_generic: u32,
    self_bounce_discount: u32,
    targets_own_permanent: bool,
    target_count: usize,
) -> SpreeBounceOutcome {
    let targets_valid = target_count >= 1 && target_count <= 2;
    let discount = if targets_own_permanent {
        self_bounce_discount
    } else {
        0
    };
    SpreeBounceOutcome {
        bounced_count: if targets_valid { target_count } else { 0 },
        final_generic: base_generic.saturating_sub(discount),
        targets_valid,
    }
}

/// Specification for a constructed custom spell staged in hand (`addCustomCardWithSpell`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomSpellSpec {
    /// Display name of the custom spell.
    pub name: String,
    /// Mana value.
    pub mana_value: u32,
    /// True for instants, false for sorceries.
    pub is_instant: bool,
    /// Always `ZoneKind::Hand`.
    pub zone: ZoneKind,
}

/// Constructs a custom spell staged in hand.
#[must_use]
pub fn create_custom_spell_in_hand(
    name: &str,
    mana_value: u32,
    is_instant: bool,
) -> CustomSpellSpec {
    CustomSpellSpec {
        name: name.to_owned(),
        mana_value,
        is_instant,
        zone: ZoneKind::Hand,
    }
}

// ============================================================================
// 2. Token-Batch Prep/Assert & Delayed Dies-Return Contracts (CR 111.10, 603.7)
// ============================================================================

/// Prepared activation context for token-batch contract checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenContractPrep {
    /// Named token batch kind.
    pub kind: TokenBatchKind,
    /// Zone where the source permanent/card must reside.
    pub source_zone: ZoneKind,
    /// Generic/total mana available to pay the activation.
    pub available_mana: u32,
}

/// Verdict returned when asserting a token-batch contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenContractVerdict {
    /// Source zone, payment, token count, and tag all matched expectations.
    Passed(TokenBatchOutcome),
    /// Source was not in the required activation zone.
    WrongZone {
        /// Expected zone.
        expected: ZoneKind,
        /// Actual zone.
        actual: ZoneKind,
    },
    /// Insufficient mana to activate.
    InsufficientMana,
    /// Created tokens did not match expected count or tag.
    OutputMismatch,
}

/// Builds a canonical `TokenContractPrep` for Memorial to Glory, The Hive, or Sacred Cat.
#[must_use]
pub const fn prepare_token_contract(
    kind: TokenBatchKind,
    available_mana: u32,
) -> TokenContractPrep {
    let source_zone = match kind {
        TokenBatchKind::SacredCatEmbalm => ZoneKind::Graveyard,
        TokenBatchKind::MemorialToGlory | TokenBatchKind::TheHive => ZoneKind::Battlefield,
    };
    TokenContractPrep {
        kind,
        source_zone,
        available_mana,
    }
}

/// Verifies source zone, activation payment, and expected token batch outputs.
#[must_use]
pub fn assert_token_contract(
    prep: &TokenContractPrep,
    expected_count: u32,
    expected_tag: &str,
) -> TokenContractVerdict {
    let required_zone = match prep.kind {
        TokenBatchKind::SacredCatEmbalm => ZoneKind::Graveyard,
        TokenBatchKind::MemorialToGlory | TokenBatchKind::TheHive => ZoneKind::Battlefield,
    };
    if prep.source_zone != required_zone {
        return TokenContractVerdict::WrongZone {
            expected: required_zone,
            actual: prep.source_zone,
        };
    }
    let Ok(outcome) = activate_token_batch(prep.kind, prep.available_mana) else {
        return TokenContractVerdict::InsufficientMana;
    };
    if outcome.count != expected_count || outcome.token_tag != expected_tag {
        return TokenContractVerdict::OutputMismatch;
    }
    TokenContractVerdict::Passed(outcome)
}

/// Complete contract outcome for a Brood of Cockroaches cast-and-delayed-return cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BroodCastOutcome {
    /// Number of cards returned to hand at the scheduled step.
    pub returned_count: usize,
    /// Owner life total after the 1-life loss trigger resolves.
    pub owner_life_after: i32,
    /// True when the delayed queue drained cleanly.
    pub queue_empty_after: bool,
}

/// Executes the Brood of Cockroaches cast -> die -> delayed return-to-hand + 1 life loss contract.
#[must_use]
pub fn run_brood_of_cockroaches_contract(
    owner: PlayerId,
    object_id: ObjectId,
    starting_life: i32,
) -> BroodCastOutcome {
    let mut queue = DelayedDiesReturnQueue::new();
    queue.schedule(DelayedDiesReturn {
        object_id,
        owner,
        trigger_step: "end_step".to_owned(),
        life_loss: 1,
    });
    let resolved = queue.resolve_for_step("end_step");
    let total_loss = resolved.iter().fold(0_i32, |acc, &(_, _, loss)| {
        acc.saturating_add(i32::try_from(loss).unwrap_or(i32::MAX))
    });
    BroodCastOutcome {
        returned_count: resolved.len(),
        owner_life_after: starting_life.saturating_sub(total_loss),
        queue_empty_after: queue.pending_len() == 0,
    }
}

// ============================================================================
// 3. Energy {E} & Rad Player Counters (CR 122.1, 725)
// ============================================================================

/// Player counter kinds modeled in Wave AA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveAAPlayerCounterKind {
    /// Energy counter (`{E}`, CR 122.1).
    Energy,
    /// Rad counter (CR 725).
    Rad,
}

/// Errors emitted when spending Energy counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EnergyError {
    /// Player lacked enough Energy counters to pay the cost.
    #[error("insufficient energy: required {required}, available {available}")]
    InsufficientEnergy {
        /// Energy required.
        required: u32,
        /// Energy available.
        available: u32,
    },
}

/// Result of resolving a player's Rad counter trigger at precombat main (CR 725).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadTriggerResult {
    /// Total cards milled from top of library.
    pub milled_cards: u32,
    /// Number of nonland cards among the milled cards.
    pub nonland_milled: u32,
    /// Life lost (1 per nonland milled).
    pub life_lost: u32,
    /// Rad counters removed (1 per nonland milled).
    pub rad_removed: u32,
    /// Remaining Rad counters after resolution.
    pub remaining_rad: u32,
}

/// Per-player Energy `{E}` and Rad counter state (CR 122.1, CR 725).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerEnergyRadState {
    /// Current Energy counters.
    pub energy: u32,
    /// Current Rad counters.
    pub rad: u32,
}

impl PlayerEnergyRadState {
    /// Creates a zeroed Energy/Rad state.
    #[must_use]
    pub const fn new() -> Self {
        Self { energy: 0, rad: 0 }
    }

    /// Adds `amount` counters of `kind`.
    pub fn add_counters(&mut self, kind: WaveAAPlayerCounterKind, amount: u32) {
        match kind {
            WaveAAPlayerCounterKind::Energy => {
                self.energy = self.energy.saturating_add(amount);
            }
            WaveAAPlayerCounterKind::Rad => {
                self.rad = self.rad.saturating_add(amount);
            }
        }
    }

    /// Atomically spends `amount` Energy counters, failing closed if insufficient.
    pub fn spend_energy(&mut self, amount: u32) -> Result<u32, EnergyError> {
        if self.energy < amount {
            return Err(EnergyError::InsufficientEnergy {
                required: amount,
                available: self.energy,
            });
        }
        self.energy -= amount;
        Ok(self.energy)
    }

    /// Resolves precombat-main Rad counter trigger against `library_is_land` (top-first).
    pub fn resolve_rad_precombat_main(
        &mut self,
        library_is_land: &[bool],
        life_total: i32,
    ) -> (RadTriggerResult, i32) {
        let to_mill = usize::try_from(self.rad)
            .unwrap_or(library_is_land.len())
            .min(library_is_land.len());
        let nonland = library_is_land[..to_mill]
            .iter()
            .filter(|&&is_land| !is_land)
            .count();
        let nonland_u32 = u32::try_from(nonland).unwrap_or(u32::MAX);
        let milled_u32 = u32::try_from(to_mill).unwrap_or(u32::MAX);
        let rad_removed = self.rad.min(nonland_u32);
        self.rad -= rad_removed;
        let loss_i32 = i32::try_from(nonland_u32).unwrap_or(i32::MAX);
        let result = RadTriggerResult {
            milled_cards: milled_u32,
            nonland_milled: nonland_u32,
            life_lost: nonland_u32,
            rad_removed,
            remaining_rad: self.rad,
        };
        (result, life_total.saturating_sub(loss_i32))
    }
}

// ============================================================================
// 4. Possible-Set Combinatorics, Pair Check & Runner Diagnostics (CR 115)
// ============================================================================

/// Compares two collections of string sets order-insensitively and case-insensitively (`assertPossibleSets`).
#[must_use]
pub fn assert_possible_sets_equal(expected: &[&[&str]], actual: &[&[&str]]) -> bool {
    let normalize = |sets: &[&[&str]]| -> BTreeSet<BTreeSet<String>> {
        sets.iter()
            .map(|group| group.iter().map(|s| s.to_ascii_lowercase()).collect())
            .collect()
    };
    normalize(expected) == normalize(actual)
}

/// Checks trimmed case-insensitive pair equality (`CheckPair`).
#[must_use]
pub fn check_pair_equal(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

/// Aggregated runner execution summary (`assertAndPrintRunnerResults`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerDiagnosticSummary {
    /// Total test cases executed.
    pub total_cases: usize,
    /// Passed case count.
    pub passed: usize,
    /// Failed case count.
    pub failed: usize,
    /// True when zero cases failed.
    pub all_passed: bool,
}

/// Summarizes boolean test execution outcomes.
#[must_use]
pub fn summarize_runner_results(outcomes: &[bool]) -> RunnerDiagnosticSummary {
    let passed = outcomes.iter().filter(|&&ok| ok).count();
    let failed = outcomes.len() - passed;
    RunnerDiagnosticSummary {
        total_cases: outcomes.len(),
        passed,
        failed,
        all_passed: failed == 0,
    }
}

/// Verdict verifying an expected-error rejection (`fail`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedFailVerdict {
    /// Operation returned an error as required.
    RejectedAsExpected,
    /// Operation unexpectedly succeeded instead of failing.
    UnexpectedSuccess,
}

/// Verifies that an operation expected to fail actually produced an error.
#[must_use]
pub const fn verify_expected_failure(did_error: bool) -> ExpectedFailVerdict {
    if did_error {
        ExpectedFailVerdict::RejectedAsExpected
    } else {
        ExpectedFailVerdict::UnexpectedSuccess
    }
}
