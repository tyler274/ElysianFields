#![forbid(unsafe_code)]

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, MAX_STACK_DEPTH, PendingApnapTrigger, StackBoundsError,
    apnap_seat_distance_pure, apply_bounded_move_permutation, lifo_resolves_order,
    push_apnap_triggers_onto_stack, sort_triggers_apnap_push_order,
};

#[test]
fn lifo_stack_enforces_depth_cap_and_split_second_lock() {
    let mut stack = BoundedLifoStack::new();
    for id in 1..=MAX_STACK_DEPTH as u64 {
        stack
            .push(BoundedStackEntry {
                object_id: id,
                controller_seat: (id % 4) as u8,
                split_second: false,
                is_mana_ability: false,
                is_special_action: false,
            })
            .expect("push within cap");
    }
    let overflow = stack.push(BoundedStackEntry {
        object_id: 999,
        controller_seat: 0,
        split_second: false,
        is_mana_ability: false,
        is_special_action: false,
    });
    assert!(matches!(
        overflow,
        Err(StackBoundsError::StackDepthExceeded { .. })
    ));

    let mut ss_stack = BoundedLifoStack::new();
    ss_stack
        .push(BoundedStackEntry {
            object_id: 10,
            controller_seat: 1,
            split_second: true,
            is_mana_ability: false,
            is_special_action: false,
        })
        .expect("push split second");
    let blocked = ss_stack.push(BoundedStackEntry {
        object_id: 11,
        controller_seat: 2,
        split_second: false,
        is_mana_ability: false,
        is_special_action: false,
    });
    assert!(matches!(
        blocked,
        Err(StackBoundsError::SplitSecondLocked {
            blocking_object_id: 10
        })
    ));
    assert!(
        ss_stack
            .push(BoundedStackEntry {
                object_id: 12,
                controller_seat: 2,
                split_second: false,
                is_mana_ability: true,
                is_special_action: false,
            })
            .is_ok()
    );
    assert_eq!(lifo_resolves_order(0, 0), 0);
    assert_eq!(lifo_resolves_order(4, 3), 1);
}

#[test]
fn apnap_sorting_puts_active_seat_at_bottom_and_rejects_duplicates() {
    assert_eq!(apnap_seat_distance_pure(2, 2), 0);
    assert_eq!(apnap_seat_distance_pure(2, 1), 3);

    let triggers = [
        PendingApnapTrigger {
            trigger_id: 1,
            controller_seat: 1,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 2,
            controller_seat: 2,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 3,
            controller_seat: 0,
            local_order: 0,
        },
    ];
    let sorted = sort_triggers_apnap_push_order(2, &triggers).expect("sorted");
    assert_eq!(sorted[0].controller_seat, 2);
    assert_eq!(sorted[1].controller_seat, 0);
    assert_eq!(sorted[2].controller_seat, 1);

    let mut stack = BoundedLifoStack::new();
    let pushed = push_apnap_triggers_onto_stack(&mut stack, 2, &triggers).expect("push apnap");
    assert_eq!(pushed, vec![2, 3, 1]);
    assert_eq!(stack.resolution_order_ids(), vec![1, 3, 2]);

    let dups = [triggers[0], triggers[0]];
    assert!(matches!(
        sort_triggers_apnap_push_order(0, &dups),
        Err(StackBoundsError::DuplicateTriggerId { trigger_id: 1 })
    ));

    let perm = apply_bounded_move_permutation(4, 0, 3);
    assert_eq!(&perm[..4], &[1, 2, 3, 0]);
}
