#![forbid(unsafe_code)]

//! Regression tests for G140.519 `ef-stack-trigger-ux` audit hardening:
//! overflow/sign-flip prevention in `cost_breakdown`, bounded `resolved_history`
//! FIFO eviction, and `StackPriorityController::from_json` byte-size capping.

use ef_stack_trigger_ux::{
    AlternativeCostOption, CostConfig, MAX_RESOLVED_HISTORY, MAX_STACK_CONTROLLER_JSON_BYTES,
    PhaseId, SeatId, StackItemId, StackItemInput, StackItemKind, StackPriorityController,
    StackUxError, TargetRequirements, TargetSelectionSession,
};

#[test]
fn cost_breakdown_prevents_u32_to_i32_sign_flip_on_large_costs() {
    let mut session = TargetSelectionSession::new(
        StackItemId(1),
        "Colossal Spell",
        SeatId(0),
        TargetRequirements::none(),
        Vec::new(),
    )
    .with_cost_config(CostConfig {
        base_generic: u32::MAX,
        base_colored: "{U}".to_owned(),
        commander_casts_so_far: u32::MAX,
        max_affordable_x: Some(u32::MAX),
        x_multiplier: 2,
        alternative_costs: vec![AlternativeCostOption {
            name: "Huge Alt".to_owned(),
            generic: u32::MAX,
            colored_symbols: "{R}".to_owned(),
        }],
        additional_costs: Vec::new(),
        cost_reductions: Vec::new(),
    });
    assert!(session.set_x_value(u32::MAX).is_ok());
    let breakdown = session.cost_breakdown();
    assert_eq!(breakdown.total_generic, u32::MAX);
    assert_eq!(breakdown.total_mana_value, u32::MAX);
    assert!(
        breakdown
            .line_items
            .iter()
            .all(|item| item.generic_delta >= 0)
    );

    assert!(session.select_alternative_cost(0).is_ok());
    let alt_breakdown = session.cost_breakdown();
    assert_eq!(alt_breakdown.total_generic, u32::MAX);
    assert!(
        alt_breakdown
            .line_items
            .iter()
            .all(|item| item.generic_delta >= 0)
    );
}

#[test]
fn controller_resolved_history_evicts_oldest_at_cap() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    let overflow = 15usize;
    let total = MAX_RESOLVED_HISTORY + overflow;
    for i in 0..total {
        let _ = ctrl.push_item(StackItemInput::new(
            format!("spell-{i}"),
            SeatId(0),
            StackItemKind::Spell,
        ));
        assert!(ctrl.pop_resolve().is_ok());
    }
    let history = ctrl.resolved_history();
    assert_eq!(history.len(), MAX_RESOLVED_HISTORY);
    assert_eq!(history[0].source_name, format!("spell-{overflow}"));
    assert_eq!(
        history[MAX_RESOLVED_HISTORY - 1].source_name,
        format!("spell-{}", total - 1)
    );
}

#[test]
fn controller_from_json_rejects_oversized_payload_before_parsing() {
    let oversized = " ".repeat(MAX_STACK_CONTROLLER_JSON_BYTES + 1);
    let err = match StackPriorityController::from_json(&oversized) {
        Ok(_) => panic!("oversized JSON must fail closed"),
        Err(err) => err,
    };
    assert!(matches!(err, StackUxError::InvalidJson(_)));
}
