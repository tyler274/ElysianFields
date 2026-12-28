//! Live-session facade for CR 602.2/601.3 playable-ability checks, CR 700.2 modal spell
//! validation (Choose one/two, Entwine, Escalate), and bounded CR 601.2f mana-option
//! enumeration sourced from `ef_mtg_rules`.

use ef_mtg_rules::PlayerId;
use ef_mtg_rules::actions::{
    ActivatedAbilityRequirements, ModalChoiceError, ModalChoiceSelection, ModalSpellSpec,
    PlayableAbilityContext, PlayableAbilityReport, ValidatedModalExecution,
    evaluate_playable_ability, validate_and_execute_modal_choice,
};
use ef_mtg_rules::mana::{
    ManaCost, ManaOptionsReport, ManaPool, ManaSourceSpec, ManaSpendFilter, enumerate_mana_options,
    enumerate_maximal_mana_options,
};
use serde::{Deserialize, Serialize};

/// Deterministic summary produced when a live-session seat commits a modal spell choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveModalCastSummary {
    /// Seat that submitted the modal selection.
    pub player: PlayerId,
    /// Selected mode indices ordered in printed sequence (CR 608.2c).
    pub ordered_mode_indices: Vec<usize>,
    /// Extra mana value paid for Entwine or Escalate.
    pub extra_mana_value: u32,
    /// Remaining mana total after atomic extra-mode payment.
    pub remaining_mana_total: u32,
}

/// Evaluates whether an activated ability is playable in a live Commander session.
#[must_use]
pub fn evaluate_live_ability_playable(
    ctx: &PlayableAbilityContext,
    req: &ActivatedAbilityRequirements,
) -> PlayableAbilityReport {
    evaluate_playable_ability(ctx, req)
}

/// Validates a modal spell selection for a live-session player and summarizes the committed modes.
pub fn execute_live_modal_choice(
    player: PlayerId,
    spec: &ModalSpellSpec,
    selection: &ModalChoiceSelection,
) -> Result<LiveModalCastSummary, ModalChoiceError> {
    let exec = validate_and_execute_modal_choice(spec, selection)?;
    Ok(LiveModalCastSummary {
        player,
        ordered_mode_indices: exec.selected_modes.iter().map(|m| m.index).collect(),
        extra_mana_value: exec.extra_mana_cost.mana_value(),
        remaining_mana_total: exec.remaining_mana.total(),
    })
}

/// Enumerates sorted, bounded mana pools for a live-session player's untapped sources.
#[must_use]
pub fn enumerate_live_mana_options(
    base_pool: ManaPool,
    sources: &[ManaSourceSpec],
) -> ManaOptionsReport {
    enumerate_mana_options(base_pool, sources)
}

/// Enumerates Pareto-maximal mana pools for a live-session player's untapped sources.
#[must_use]
pub fn enumerate_live_maximal_mana_options(
    base_pool: ManaPool,
    sources: &[ManaSourceSpec],
) -> ManaOptionsReport {
    enumerate_maximal_mana_options(base_pool, sources)
}

/// Attempts to fund and validate a CR 700.2 modal spell selection using the first
/// enumerated mana pool from `sources` that satisfies the extra Entwine/Escalate cost.
pub fn validate_modal_choice_with_sources(
    base_pool: ManaPool,
    sources: &[ManaSourceSpec],
    spec: &ModalSpellSpec,
    chosen_indices: Vec<usize>,
    entwine_paid: bool,
    escalate_count: u32,
    spend_filter: ManaSpendFilter,
) -> Result<ValidatedModalExecution, ModalChoiceError> {
    let extra_cost = expected_extra_cost(spec, entwine_paid, escalate_count);
    let report = enumerate_mana_options(base_pool, sources);
    let chosen_pool = report
        .options
        .iter()
        .copied()
        .find(|pool| pool.can_pay_with_filter(&extra_cost, spend_filter))
        .unwrap_or(base_pool);
    validate_and_execute_modal_choice(
        spec,
        &ModalChoiceSelection {
            chosen_indices,
            entwine_paid,
            escalate_count,
            available_mana: chosen_pool,
            spend_filter,
        },
    )
}

fn expected_extra_cost(spec: &ModalSpellSpec, entwine_paid: bool, escalate_count: u32) -> ManaCost {
    let mut syms = Vec::new();
    if entwine_paid && let Some(ref cost) = spec.entwine_extra_cost {
        syms.extend_from_slice(&cost.symbols);
    }
    if escalate_count > 0
        && let Some(ref cost) = spec.escalate_per_extra_mode
    {
        for _ in 0..escalate_count {
            syms.extend_from_slice(&cost.symbols);
        }
    }
    ManaCost::new(syms)
}
