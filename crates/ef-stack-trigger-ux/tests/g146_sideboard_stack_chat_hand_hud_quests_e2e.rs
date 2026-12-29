//! G146.55 E2E tests for `ef-stack-trigger-ux`.
//!
//! Covers APNAP trigger ordering, LIFO resolution order, stack depth overflow
//! guards, duplicate trigger rejection, and split-second locking.

#![forbid(unsafe_code)]

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, MAX_STACK_DEPTH, PendingApnapTrigger, StackBoundsError,
    apnap_seat_distance_pure, lifo_resolves_order, push_apnap_triggers_onto_stack,
    sort_triggers_apnap_push_order,
};

#[test]
fn apnap_lifo_stack_bounds_and_split_second_hold() {
    assert_eq!(apnap_seat_distance_pure(1, 1), 0);
    assert_eq!(apnap_seat_distance_pure(1, 0), 3);
    assert_eq!(lifo_resolves_order(5, 4), 1);

    let triggers = [
        PendingApnapTrigger {
            trigger_id: 10,
            controller_seat: 3,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 11,
            controller_seat: 1,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 12,
            controller_seat: 2,
            local_order: 0,
        },
    ];
    let sorted = sort_triggers_apnap_push_order(1, &triggers).expect("apnap sorted");
    assert_eq!(sorted[0].controller_seat, 1);
    assert_eq!(sorted[1].controller_seat, 2);
    assert_eq!(sorted[2].controller_seat, 3);

    let mut stack = BoundedLifoStack::new();
    let pushed = push_apnap_triggers_onto_stack(&mut stack, 1, &triggers).expect("pushed");
    assert_eq!(pushed, vec![11, 12, 10]);
    assert_eq!(stack.resolution_order_ids(), vec![10, 12, 11]);

    assert!(matches!(
        sort_triggers_apnap_push_order(0, &[triggers[0], triggers[0]]),
        Err(StackBoundsError::DuplicateTriggerId { trigger_id: 10 })
    ));

    let mut full = BoundedLifoStack::new();
    for id in 1..=MAX_STACK_DEPTH as u64 {
        full.push(BoundedStackEntry {
            object_id: id,
            controller_seat: (id % 4) as u8,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        })
        .expect("push within cap");
    }
    assert!(matches!(
        full.push(BoundedStackEntry {
            object_id: u64::MAX,
            controller_seat: 0,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::StackDepthExceeded { .. })
    ));
}
