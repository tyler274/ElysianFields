//! CR 601.2f total cost calculation, CR 605 mana abilities, and CR 729 rollback casting.
//!
//! Enforces exact CR 601.2f ordering regardless of modifier slice order:
//! 1. Base cost or alternate cost (`Override` / `Free`).
//! 2. All [`CostModifier::Additional`] increases.
//! 3. All [`CostModifier::Reduction`] decreases (saturating at `0`).
//! 4. All [`CostModifier::MinimumFloor`] floors (*Trinisphere*) applied **last**.

use ef_mtg_rules::{Color, GameState, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Optional alternate cost replacing the spell's printed mana cost (CR 118.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlternateCost {
    /// Use the spell's normal printed mana cost.
    None,
    /// Replace the printed mana cost with an explicit alternate cost.
    Override(ManaCost),
    /// Cast without paying the printed mana cost (`0` before additions/floors).
    Free,
}

/// Cost adjustment applied during CR 601.2f total cost determination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostModifier {
    /// Cost increase (commander tax, *Thalia*, kicker-style additional generic cost).
    Additional {
        /// Generic mana added to the total cost.
        generic: u32,
    },
    /// Cost reduction (*Goblin Electromancer*, affinity-style generic discount).
    Reduction {
        /// Generic mana subtracted (clamped at `0`).
        generic: u32,
    },
    /// Minimum total cost floor (*Trinisphere*) applied strictly after reductions.
    MinimumFloor {
        /// Minimum total mana value required to cast the spell.
        floor_generic: u32,
    },
}

/// Payment contribution used while completing a cast (CR 601.2h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentOption {
    /// Draw remaining required generic mana from the player's mana pool.
    ManaPool,
    /// Tap creatures via Convoke (each tapped creature pays `1`).
    Convoke {
        /// Number of creatures tapped to help pay.
        tapped_creatures: u32,
    },
    /// Exile cards from graveyard via Delve (each exiled card pays `1`).
    Delve {
        /// Number of graveyard cards exiled to help pay.
        exiled_cards: u32,
    },
    /// Pay life for Phyrexian mana (CR 107.4f: every `2` life covers `1` mana).
    PhyrexianLife {
        /// Total life points offered toward Phyrexian symbols.
        life_cost: u32,
    },
}

/// Specification for a CR 605 mana ability that resolves immediately without the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaAbilitySpec {
    /// Deterministic ability identifier.
    pub id: u64,
    /// Colored mana units produced on activation.
    pub produces: Vec<Color>,
    /// Whether this ability also produces one colorless mana unit.
    pub produces_colorless: bool,
}

/// Summary returned after a spell cast payment commits successfully.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastOutcome {
    /// Final CR 601.2f total cost required.
    pub total_cost: u32,
    /// Generic mana drained from the player's mana pool.
    pub mana_spent: u32,
    /// Life paid via Phyrexian life options.
    pub life_spent: u32,
    /// Cost covered via Convoke.
    pub convoked: u32,
    /// Cost covered via Delve.
    pub delved: u32,
    /// Mana pool immediately after payment.
    pub remaining_pool: ManaPool,
    /// Player life total immediately after payment.
    pub remaining_life: i32,
}

/// Errors emitted when an illegal cast is rolled back to its exact pre-cast snapshot (CR 729).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CastRollbackError {
    /// Payment options did not cover the required total cost.
    #[error("insufficient payment: required {required}, covered {covered} (rolled back)")]
    InsufficientPayment {
        /// Total cost required by CR 601.2f.
        required: u32,
        /// Amount covered by supplied non-pool options.
        covered: u32,
    },
    /// Player lacked enough life to pay the requested Phyrexian life cost.
    #[error(
        "insufficient life for Phyrexian payment: required {life_cost}, available {available} (rolled back)"
    )]
    InsufficientLife {
        /// Life offered toward Phyrexian symbols.
        life_cost: u32,
        /// Player's available life total.
        available: i32,
    },
    /// Odd Phyrexian life amount cannot pay a whole number of symbols (CR 107.4f requires multiples of 2).
    #[error("invalid Phyrexian life cost {life_cost}: must be an even multiple of 2 (rolled back)")]
    InvalidPhyrexianLifeAmount {
        /// Invalid odd life cost.
        life_cost: u32,
    },
    /// Mana pool payment failed atomically.
    #[error("mana pool payment failed: {0} (rolled back)")]
    Mana(#[from] ManaError),
    /// Failed to serialize or restore the exact CR 729 rollback snapshot.
    #[error("snapshot rollback failure: {0}")]
    Snapshot(String),
}

/// Computes total mana cost in strict CR 601.2f order:
/// base/alternate -> additions -> reductions (saturating at `0`) -> minimum floors last.
#[must_use]
pub fn compute_total_cost(base: &ManaCost, alt: &AlternateCost, modifiers: &[CostModifier]) -> u32 {
    let mut total = match alt {
        AlternateCost::None => base.mana_value(),
        AlternateCost::Override(override_cost) => override_cost.mana_value(),
        AlternateCost::Free => 0,
    };

    for modifier in modifiers {
        if let CostModifier::Additional { generic } = *modifier {
            total = total.saturating_add(generic);
        }
    }

    for modifier in modifiers {
        if let CostModifier::Reduction { generic } = *modifier {
            total = total.saturating_sub(generic);
        }
    }

    for modifier in modifiers {
        if let CostModifier::MinimumFloor { floor_generic } = *modifier {
            total = total.max(floor_generic);
        }
    }

    total
}

/// Resolves a CR 605 mana ability directly into `pool` without using the stack.
///
/// Returns the total number of mana units added.
pub fn resolve_mana_ability(spec: &ManaAbilitySpec, pool: &mut ManaPool) -> u32 {
    let mut added = 0u32;
    for &color in &spec.produces {
        pool.add(ManaUnit::Colored(color), 1);
        added = added.saturating_add(1);
    }
    if spec.produces_colorless {
        pool.add(ManaUnit::Colorless, 1);
        added = added.saturating_add(1);
    }
    added
}

/// Attempts to pay `total_cost` using `payment`, restoring `state`, `pool`, and `life`
/// to their exact pre-cast snapshot on any failure (CR 729).
pub fn attempt_cast_with_rollback(
    state: &mut GameState,
    total_cost: u32,
    pool: &mut ManaPool,
    payment: &[PaymentOption],
    life: &mut i32,
) -> Result<CastOutcome, CastRollbackError> {
    let state_snapshot = state
        .to_snapshot_json()
        .map_err(|err| CastRollbackError::Snapshot(err.to_string()))?;
    let pool_snapshot = *pool;
    let life_snapshot = *life;

    let result = apply_payment_plan(total_cost, pool, payment, life);
    match result {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
            *state = GameState::from_snapshot_json(&state_snapshot)
                .map_err(|snap_err| CastRollbackError::Snapshot(snap_err.to_string()))?;
            *pool = pool_snapshot;
            *life = life_snapshot;
            Err(err)
        }
    }
}

fn apply_payment_plan(
    total_cost: u32,
    pool: &mut ManaPool,
    payment: &[PaymentOption],
    life: &mut i32,
) -> Result<CastOutcome, CastRollbackError> {
    let mut remaining = total_cost;
    let mut convoked = 0u32;
    let mut delved = 0u32;
    let mut life_spent = 0u32;
    let mut mana_spent = 0u32;
    let mut use_mana_pool = false;

    let mut working_pool = *pool;
    let mut working_life = *life;

    for &option in payment {
        match option {
            PaymentOption::ManaPool => {
                use_mana_pool = true;
            }
            PaymentOption::Convoke { tapped_creatures } => {
                let applied = tapped_creatures.min(remaining);
                remaining -= applied;
                convoked = convoked.saturating_add(applied);
            }
            PaymentOption::Delve { exiled_cards } => {
                let applied = exiled_cards.min(remaining);
                remaining -= applied;
                delved = delved.saturating_add(applied);
            }
            PaymentOption::PhyrexianLife { life_cost } => {
                if !life_cost.is_multiple_of(2) {
                    return Err(CastRollbackError::InvalidPhyrexianLifeAmount { life_cost });
                }
                let Ok(life_cost_i32) = i32::try_from(life_cost) else {
                    return Err(CastRollbackError::InsufficientLife {
                        life_cost,
                        available: working_life,
                    });
                };
                if working_life < life_cost_i32 {
                    return Err(CastRollbackError::InsufficientLife {
                        life_cost,
                        available: working_life,
                    });
                }
                let symbols_paid = life_cost / 2;
                let applied = symbols_paid.min(remaining);
                let applied_life = applied.saturating_mul(2);
                let Ok(applied_life_i32) = i32::try_from(applied_life) else {
                    return Err(CastRollbackError::InsufficientLife {
                        life_cost,
                        available: working_life,
                    });
                };
                remaining -= applied;
                working_life -= applied_life_i32;
                life_spent = life_spent.saturating_add(applied_life);
            }
        }
    }

    if remaining > 0 {
        if !use_mana_pool {
            return Err(CastRollbackError::InsufficientPayment {
                required: total_cost,
                covered: total_cost.saturating_sub(remaining),
            });
        }
        let generic_cost = ManaCost::new(vec![ManaSymbol::Generic(remaining)]);
        working_pool.spend_cost(&generic_cost)?;
        mana_spent = remaining;
    }

    *pool = working_pool;
    *life = working_life;

    Ok(CastOutcome {
        total_cost,
        mana_spent,
        life_spent,
        convoked,
        delved,
        remaining_pool: working_pool,
        remaining_life: working_life,
    })
}
