//! Self-contained showcase helper summarizing stack tower, trigger ordering,
//! priority modes, and interactive target/modal/X/cost selection UX.

use serde::{Deserialize, Serialize};

use crate::controller::StackPriorityController;
use crate::priority::{LegalActionAvailability, PhaseId, PriorityDecision, PriorityHoldMode};
use crate::selection::{
    CostBreakdown, CostConfig, ModalOption, ModalRequirements, TargetCandidate, TargetRequirements,
    TargetSelectionSession,
};
use crate::trigger_queue::{PendingTrigger, TriggerHeuristicRole, TriggerOrderQueue};
use crate::types::{
    SeatId, StackItemInput, StackItemKind, StackTowerSnapshot, TargetArrow, TargetZone,
};

/// Showcase payload demonstrating every core capability of `ef-stack-trigger-ux`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTriggerUxShowcase {
    pub stack_snapshot: StackTowerSnapshot,
    pub ordered_triggers_bottom_to_top: Vec<String>,
    pub priority_decision_opponent_spell: PriorityDecision,
    pub priority_decision_full_control: PriorityDecision,
    pub selection_cost_breakdown: CostBreakdown,
    pub state_digest: String,
}

/// Builds a deterministic showcase summary exercising stack LIFO, CR 603.3b ordering,
/// Arena priority modes, and modal/X/commander-tax cost breakdown.
#[must_use]
pub fn showcase_stack_trigger_ux() -> StackTriggerUxShowcase {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);

    let bolt_id = ctrl.push_item(StackItemInput {
        source_name: "Arc Lightning".to_string(),
        ability_key: None,
        controller_seat: SeatId(1),
        kind: StackItemKind::Spell,
        targets: vec![TargetArrow {
            target_id: "creature-1".to_string(),
            label: "Silver Knight".to_string(),
            zone: TargetZone::Battlefield,
            controller_seat: Some(SeatId(0)),
            is_legal: true,
        }],
        modal_summary: None,
        x_value: None,
        mana_value_paid: Some(3),
        rules_tag: Some("CR 601.2".to_string()),
        copied_from: None,
    });
    let priority_decision_opponent_spell =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    ctrl.push_copy(bolt_id, SeatId(0))
        .expect("showcase copy pushes cleanly");

    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            PendingTrigger::new(
                "trig-payoff",
                "Sunfire Herald",
                "sunfire.deal_two",
                SeatId(0),
                "Deal 2 damage to each opponent",
            )
            .with_role(TriggerHeuristicRole::DamageOrPayoff),
            PendingTrigger::new(
                "trig-buff",
                "Banner Marshal",
                "banner.plus_one",
                SeatId(0),
                "Put a +1/+1 counter on each creature you control",
            )
            .with_role(TriggerHeuristicRole::BuffOrCounter),
            PendingTrigger::new(
                "trig-mana",
                "Sol Conduit",
                "sol.add_mana",
                SeatId(0),
                "Add {C}{C}",
            )
            .with_role(TriggerHeuristicRole::SetupOrMana),
        ],
    )
    .expect("showcase trigger queue is valid");
    queue.auto_order_optimal();
    let ordered_triggers_bottom_to_top = queue
        .confirm_order()
        .expect("showcase trigger queue confirms")
        .into_iter()
        .map(|trig| trig.trigger_id)
        .collect();

    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::FullControlThisPhase);
    let priority_decision_full_control =
        ctrl.should_pause_for_player(LegalActionAvailability::NoActions, true, false);
    ctrl.advance_phase(PhaseId::BeginCombat);

    let mut session = TargetSelectionSession::new(
        ctrl.allocate_item_id(),
        "Astral Command",
        SeatId(0),
        TargetRequirements::range(1, 2, false),
        vec![
            TargetCandidate::legal("p1", "Opponent Seat 1", TargetZone::Player, Some(SeatId(1))),
            TargetCandidate::legal(
                "perm-7",
                "Aether Relay",
                TargetZone::Battlefield,
                Some(SeatId(1)),
            ),
        ],
    )
    .with_modal(ModalRequirements {
        min_choices: 1,
        max_choices: 2,
        allow_repeat_modes: false,
        entwine_cost_generic: Some(2),
        options: vec![
            ModalOption {
                index: 0,
                label: "Draw X cards".to_string(),
                summary: "Target player draws X cards".to_string(),
                requires_target: true,
            },
            ModalOption {
                index: 1,
                label: "Destroy artifact".to_string(),
                summary: "Destroy target artifact".to_string(),
                requires_target: true,
            },
        ],
    })
    .with_cost_config(CostConfig {
        base_generic: 1,
        base_colored: "{U}{U}".to_string(),
        commander_casts_so_far: 1,
        max_affordable_x: Some(5),
        x_multiplier: 1,
        alternative_costs: Vec::new(),
        additional_costs: Vec::new(),
        cost_reductions: Vec::new(),
    });
    session
        .set_x_value(2)
        .expect("showcase X value is in range");
    session
        .set_entwine(true)
        .expect("showcase entwine is available");
    let selection_cost_breakdown = session.cost_breakdown();

    let stack_snapshot = ctrl.stack_snapshot(LegalActionAvailability::HasInstantSpeedAction);
    let state_digest = ctrl.state_digest();

    StackTriggerUxShowcase {
        stack_snapshot,
        ordered_triggers_bottom_to_top,
        priority_decision_opponent_spell,
        priority_decision_full_control,
        selection_cost_breakdown,
        state_digest,
    }
}

/// Returns [`showcase_stack_trigger_ux`] encoded as pretty JSON.
#[must_use]
pub fn showcase_stack_trigger_ux_json() -> String {
    serde_json::to_string_pretty(&showcase_stack_trigger_ux()).unwrap_or_default()
}
