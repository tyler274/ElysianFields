//! Pure-integer Commander complex-cost payment preview extending
//! [`crate::commander_autotap_solver::solve_commander_autotap`] with:
//! - CR 903.8 Commander tax (`+2` generic per prior cast, bounded overflow-safe)
//! - CR 702.66 Delve (exiled cards reduce generic mana only, never colored/`{C}`)
//! - CR 702.51 Convoke (colored creature taps match colored pips first, surplus
//!   and colorless taps reduce generic mana)
//! - Deterministic [`UndoSnapshot`] rollback capture for zero-mutation previews

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::autotapper_cost_conservation_bounds::commander_tax_pure;
use crate::commander_autotap_solver::{
    CommanderAutotapPlan, CommanderAutotapRequest, CommanderManaAtom, CommanderManaCost,
    solve_commander_autotap,
};
use crate::types::{ManaColor, ManaSymbol, UndoSnapshot};

/// Cost modifiers layered onto a Commander mana cost before auto-tapping.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexCostModifiers {
    /// Number of prior times the Commander was cast from the command zone (CR 903.8).
    pub prior_commander_casts: u8,
    /// Number of graveyard cards exiled to pay generic mana via Delve (CR 702.66).
    pub delve_cards_exiled: u16,
    /// Untapped creatures tapped via Convoke to pay generic mana (CR 702.51).
    pub convoke_colorless_taps: u16,
    /// Untapped colored creatures tapped via Convoke (CR 702.51).
    pub convoke_colored_taps: BTreeMap<ManaColor, u16>,
}

/// Complete deterministic payment preview with modifier breakdown and undo snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexCostBreakdown {
    /// Additional generic mana added by CR 903.8 Commander tax.
    pub commander_tax_added: u16,
    /// Colored pips satisfied directly by matching Convoke taps.
    pub convoke_colored_applied: u16,
    /// Generic mana satisfied by colorless Convoke taps or surplus colored Convoke taps.
    pub convoke_generic_applied: u16,
    /// Generic mana satisfied by CR 702.66 Delve exiles.
    pub delve_applied: u16,
    /// Remaining mana cost passed to [`solve_commander_autotap`].
    pub remaining_cost: CommanderManaCost,
    /// Pre-payment snapshot capturing floating mana, life, and untapped eligible sources.
    pub undo_snapshot: UndoSnapshot,
    /// Ranked deterministic auto-tap payment plan for `remaining_cost`.
    pub payment_plan: CommanderAutotapPlan,
}

/// Computes an exact, deterministic payment preview for complex Commander costs
/// (dual/hybrid/Phyrexian/Commander-tax/Convoke/Delve) plus an [`UndoSnapshot`].
///
/// Delve never reduces colored or explicit colorless (`{C}`) pips.
/// Colored Convoke taps pay matching colored pips first, and any surplus spills into
/// generic mana alongside colorless Convoke taps.
#[must_use]
pub fn plan_complex_commander_cost(
    request: &CommanderAutotapRequest,
    modifiers: &ComplexCostModifiers,
) -> ComplexCostBreakdown {
    let commander_tax_added = commander_tax_pure(modifiers.prior_commander_casts);
    let mut convoke_remaining = modifiers.convoke_colored_taps.clone();
    let mut convoke_colored_applied: u16 = 0;

    let mut remaining_atoms = Vec::with_capacity(request.primary_cost.atoms.len() + 1);
    let mut generic_total: u32 = u32::from(commander_tax_added);

    for atom in &request.primary_cost.atoms {
        match *atom {
            CommanderManaAtom::Standard(ManaSymbol::Generic(n)) => {
                generic_total = generic_total.saturating_add(n);
            }
            CommanderManaAtom::Standard(ManaSymbol::Colored(color)) if color != ManaColor::C => {
                if let Some(avail) = convoke_remaining.get_mut(&color)
                    && *avail > 0
                {
                    *avail -= 1;
                    convoke_colored_applied = convoke_colored_applied.saturating_add(1);
                    continue;
                }
                remaining_atoms.push(*atom);
            }
            _ => remaining_atoms.push(*atom),
        }
    }

    // Surplus colored Convoke taps and colorless Convoke taps reduce generic mana.
    let mut convoke_generic_pool: u32 = u32::from(modifiers.convoke_colorless_taps);
    for &surplus in convoke_remaining.values() {
        convoke_generic_pool = convoke_generic_pool.saturating_add(u32::from(surplus));
    }

    let convoke_generic_used = convoke_generic_pool.min(generic_total);
    generic_total = generic_total.saturating_sub(convoke_generic_used);
    let convoke_generic_applied = u16::try_from(convoke_generic_used).unwrap_or(u16::MAX);

    // CR 702.66 Delve pays generic mana ONLY (never colored or explicit {C}).
    let delve_used = u32::from(modifiers.delve_cards_exiled).min(generic_total);
    generic_total = generic_total.saturating_sub(delve_used);
    let delve_applied = u16::try_from(delve_used).unwrap_or(u16::MAX);

    if generic_total > 0 {
        remaining_atoms.push(CommanderManaAtom::Standard(ManaSymbol::Generic(
            generic_total,
        )));
    }

    let remaining_cost = CommanderManaCost::new(remaining_atoms);
    let mut adjusted_request = request.clone();
    adjusted_request.primary_cost = remaining_cost.clone();

    let previously_untapped_source_ids: Vec<String> = request
        .sources
        .iter()
        .filter(|src| src.is_eligible())
        .map(|src| src.id.clone())
        .collect();

    let payment_plan = solve_commander_autotap(&adjusted_request);
    let tapped_source_ids: Vec<String> = payment_plan
        .primary
        .assigned_taps
        .iter()
        .map(|tap| tap.source_id.clone())
        .collect();

    let undo_snapshot = UndoSnapshot {
        previous_floating: request.floating,
        previous_life: request.available_life,
        previously_untapped_source_ids,
        tapped_source_ids,
    };

    ComplexCostBreakdown {
        commander_tax_added,
        convoke_colored_applied,
        convoke_generic_applied,
        delve_applied,
        remaining_cost,
        undo_snapshot,
        payment_plan,
    }
}
