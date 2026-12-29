//! Extended QA tests for `ef-stack-trigger-ux` covering LIFO trigger resolution,
//! APNAP push order, split-second guards, cost-reduction overflow safety, and
//! deterministic showcase snapshots.

#![forbid(unsafe_code)]

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, CostComponentKind, CostConfig, CostLineItem,
    MAX_STACK_DEPTH, PendingApnapTrigger, SeatId, StackBoundsError, StackItemId,
    TargetRequirements, TargetSelectionSession, can_push_under_split_second_pure,
    push_apnap_triggers_onto_stack, showcase_stack_trigger_ux, sort_triggers_apnap_push_order,
};

#[test]
fn bounded_lifo_stack_and_apnap_triggers_enforce_exact_order_and_caps() {
    assert!(!can_push_under_split_second_pure(true, false, false));
    assert!(can_push_under_split_second_pure(true, true, false));
    assert!(can_push_under_split_second_pure(true, false, true));
    assert!(can_push_under_split_second_pure(false, false, false));

    let triggers = vec![
        PendingApnapTrigger {
            trigger_id: 1,
            controller_seat: 0,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 2,
            controller_seat: 2,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 3,
            controller_seat: 1,
            local_order: 0,
        },
    ];
    let sorted = sort_triggers_apnap_push_order(0, &triggers).expect("apnap sort succeeds");
    // Active player (seat 0) pushes first so non-active seats resolve first under LIFO.
    assert_eq!(sorted[0].controller_seat, 0);
    assert_eq!(sorted[1].controller_seat, 1);
    assert_eq!(sorted[2].controller_seat, 2);

    let mut stack = BoundedLifoStack::new();
    push_apnap_triggers_onto_stack(&mut stack, 0, &triggers).expect("apnap push succeeds");
    assert_eq!(stack.pop_resolve().expect("top").object_id, 2);
    assert_eq!(stack.pop_resolve().expect("mid").object_id, 3);
    assert_eq!(stack.pop_resolve().expect("bot").object_id, 1);
    assert_eq!(stack.pop_resolve(), Err(StackBoundsError::StackEmpty));

    let mut full = BoundedLifoStack::new();
    for i in 0..MAX_STACK_DEPTH {
        full.push(BoundedStackEntry {
            object_id: i as u64,
            controller_seat: 0,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        })
        .expect("stack slot available");
    }
    assert!(matches!(
        full.push(BoundedStackEntry {
            object_id: 999,
            controller_seat: 0,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::StackDepthExceeded { .. })
    ));
}

#[test]
fn cost_reduction_and_commander_tax_stay_overflow_safe() {
    let mut session = TargetSelectionSession::new(
        StackItemId(1),
        "Extreme Cost Spell",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    );
    session.cost_config = CostConfig {
        base_generic: 3,
        base_colored: "{U}".to_owned(),
        commander_casts_so_far: 2,
        max_affordable_x: Some(10),
        x_multiplier: 1,
        alternative_costs: vec![],
        additional_costs: vec![],
        cost_reductions: vec![CostLineItem {
            kind: CostComponentKind::CostReduction,
            label: "Huge reduction".to_owned(),
            generic_delta: i32::MIN,
            colored_symbols: String::new(),
        }],
    };
    let breakdown = session.cost_breakdown();
    assert_eq!(breakdown.commander_tax_generic, 4);
    assert_eq!(breakdown.total_generic, 0);
}

#[test]
fn stack_showcase_is_deterministic_and_pure_ascii() {
    let a = showcase_stack_trigger_ux();
    let b = showcase_stack_trigger_ux();
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).expect("serialize showcase");
    assert!(json.is_ascii());
}
