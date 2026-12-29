#![forbid(unsafe_code)]

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, MAX_STACK_DEPTH, PendingApnapTrigger, StackBoundsError,
    apnap_seat_distance_pure, can_push_under_split_second_pure, push_apnap_triggers_onto_stack,
    showcase_stack_trigger_ux, showcase_stack_trigger_ux_json, sort_triggers_apnap_push_order,
};

#[test]
fn g143_lifo_depth_cap_and_split_second_lock() {
    assert!(can_push_under_split_second_pure(false, false, false));
    assert!(!can_push_under_split_second_pure(true, false, false));
    assert!(can_push_under_split_second_pure(true, true, false));
    assert!(can_push_under_split_second_pure(true, false, true));

    let mut stack = BoundedLifoStack::new();
    assert_eq!(stack.pop_resolve(), Err(StackBoundsError::StackEmpty));
    assert_eq!(
        stack.push(BoundedStackEntry {
            object_id: 1,
            controller_seat: 4,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::SeatOutOfRange { seat: 4 })
    );

    stack
        .push(BoundedStackEntry {
            object_id: 100,
            controller_seat: 0,
            split_second: true,
            is_mana_ability: false,
            is_special_action: false,
        })
        .expect("push split-second");
    assert!(stack.has_split_second());
    assert_eq!(
        stack.push(BoundedStackEntry {
            object_id: 101,
            controller_seat: 1,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::SplitSecondLocked {
            blocking_object_id: 100,
        })
    );
    // Mana abilities and special actions bypass both split-second and the stack.
    assert_eq!(
        stack
            .push(BoundedStackEntry {
                object_id: 102,
                controller_seat: 1,
                split_second: false,
                is_mana_ability: true,
                is_special_action: false,
            })
            .expect("mana ability allowed"),
        1
    );
    assert_eq!(stack.pop_resolve().expect("resolve").object_id, 100);
    assert!(!stack.has_split_second());

    // Enforce MAX_STACK_DEPTH ceiling.
    for i in 0..MAX_STACK_DEPTH {
        let _ = stack
            .push(BoundedStackEntry {
                object_id: i as u64,
                controller_seat: (i % 4) as u8,
                split_second: false,
                is_mana_ability: false,
                is_special_action: false,
            })
            .expect("within depth cap");
    }
    assert_eq!(
        stack.push(BoundedStackEntry {
            object_id: 999,
            controller_seat: 0,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::StackDepthExceeded {
            depth: MAX_STACK_DEPTH,
            max: MAX_STACK_DEPTH,
        })
    );
}

#[test]
fn g143_apnap_ordering_duplicates_and_lifo_resolution() {
    assert_eq!(apnap_seat_distance_pure(2, 2), 0);
    assert_eq!(apnap_seat_distance_pure(2, 3), 1);
    assert_eq!(apnap_seat_distance_pure(2, 0), 2);
    assert_eq!(apnap_seat_distance_pure(2, 1), 3);

    let dup = [
        PendingApnapTrigger {
            trigger_id: 7,
            controller_seat: 0,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 7,
            controller_seat: 1,
            local_order: 0,
        },
    ];
    assert_eq!(
        sort_triggers_apnap_push_order(0, &dup),
        Err(StackBoundsError::DuplicateTriggerId { trigger_id: 7 })
    );
    assert_eq!(
        sort_triggers_apnap_push_order(4, &[]),
        Err(StackBoundsError::SeatOutOfRange { seat: 4 })
    );

    let batch = [
        PendingApnapTrigger {
            trigger_id: 10,
            controller_seat: 1,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 20,
            controller_seat: 2,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 30,
            controller_seat: 0,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 40,
            controller_seat: 3,
            local_order: 0,
        },
    ];
    let mut stack = BoundedLifoStack::new();
    // Active seat = 2 -> push order: [2 (20), 3 (40), 0 (30), 1 (10)]; resolve top-first.
    let pushed = push_apnap_triggers_onto_stack(&mut stack, 2, &batch).expect("push apnap");
    assert_eq!(pushed, vec![20, 40, 30, 10]);
    assert_eq!(stack.push_order_ids(), vec![20, 40, 30, 10]);
    assert_eq!(stack.resolution_order_ids(), vec![10, 30, 40, 20]);
    assert_eq!(stack.digest_hex().len(), 16);
}

#[test]
fn g143_stack_showcase_determinism_and_ascii() {
    let s1 = showcase_stack_trigger_ux();
    let s2 = showcase_stack_trigger_ux();
    assert_eq!(s1.state_digest, s2.state_digest);
    assert!(!s1.state_digest.is_empty());

    let json = showcase_stack_trigger_ux_json();
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}
