#![forbid(unsafe_code)]

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, MAX_STACK_DEPTH, PendingApnapTrigger, StackBoundsError,
    lifo_resolves_order, push_apnap_triggers_onto_stack,
};

#[test]
fn apnap_pushes_active_bottom_and_resolves_strict_lifo() {
    let mut stack = BoundedLifoStack::new();
    let batch = [
        PendingApnapTrigger {
            trigger_id: 10,
            controller_seat: 1,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 20,
            controller_seat: 3,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 30,
            controller_seat: 2,
            local_order: 0,
        },
    ];
    let pushed = push_apnap_triggers_onto_stack(&mut stack, 1, &batch).expect("apnap push");
    assert_eq!(pushed, vec![10, 30, 20]);
    assert_eq!(stack.resolution_order_ids(), vec![20, 30, 10]);
    assert_eq!(stack.pop_resolve().expect("top").object_id, 20);
    assert_eq!(stack.pop_resolve().expect("mid").object_id, 30);
    assert_eq!(stack.pop_resolve().expect("bot").object_id, 10);
    assert_eq!(stack.pop_resolve(), Err(StackBoundsError::StackEmpty));
}

#[test]
fn stack_depth_cap_split_second_and_seat_bounds_fail_closed() {
    let mut stack = BoundedLifoStack::new();
    assert!(matches!(
        stack.push(BoundedStackEntry {
            object_id: 1,
            controller_seat: 4,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::SeatOutOfRange { seat: 4 })
    ));

    for i in 0..MAX_STACK_DEPTH {
        stack
            .push(BoundedStackEntry {
                object_id: i as u64 + 1,
                controller_seat: (i % 4) as u8,
                split_second: false,
                is_mana_ability: false,
                is_special_action: false,
            })
            .expect("within depth cap");
    }
    assert!(matches!(
        stack.push(BoundedStackEntry {
            object_id: 999,
            controller_seat: 0,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::StackDepthExceeded { .. })
    ));

    assert_eq!(lifo_resolves_order(0, 0), 0);
    assert_eq!(lifo_resolves_order(4, 4), 0);
    assert_eq!(lifo_resolves_order(4, 3), 1);
    assert_eq!(lifo_resolves_order(4, 0), 4);
}
