#![forbid(unsafe_code)]
//! Integration tests for strict LIFO stack depth bounds, 4-seat APNAP
//! simultaneous trigger ordering, and split-second lock enforcement.

use ef_stack_trigger_ux::{
    BoundedLifoStack, BoundedStackEntry, MAX_STACK_DEPTH, PendingApnapTrigger,
    STACK_BOUNDS_KANI_HARNESS_COUNT, StackBoundsError, push_apnap_triggers_onto_stack,
    sort_triggers_apnap_push_order,
};

#[test]
fn apnap_orders_active_player_bottom_and_non_active_seats_resolve_first() {
    assert_eq!(STACK_BOUNDS_KANI_HARNESS_COUNT, 2);

    let triggers = vec![
        PendingApnapTrigger {
            trigger_id: 201,
            controller_seat: 2,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 101,
            controller_seat: 1,
            local_order: 1,
        },
        PendingApnapTrigger {
            trigger_id: 301,
            controller_seat: 3,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 102,
            controller_seat: 1,
            local_order: 0,
        },
        PendingApnapTrigger {
            trigger_id: 401,
            controller_seat: 0,
            local_order: 0,
        },
    ];

    // Active seat = 1 -> push order: seat 1 (local 0, 1), seat 2, seat 3, seat 0.
    let push_ids = sort_triggers_apnap_push_order(1, &triggers)
        .expect("APNAP sort succeeds")
        .into_iter()
        .map(|t| t.trigger_id)
        .collect::<Vec<_>>();
    assert_eq!(push_ids, vec![102, 101, 201, 301, 401]);

    let mut stack = BoundedLifoStack::new();
    let pushed =
        push_apnap_triggers_onto_stack(&mut stack, 1, &triggers).expect("APNAP push succeeds");
    assert_eq!(pushed, vec![102, 101, 201, 301, 401]);
    assert_eq!(stack.resolution_order_ids(), vec![401, 301, 201, 101, 102]);
    assert_eq!(stack.digest_hex().len(), 16);

    // Popping resolves seat 0 first, active seat 1 last.
    assert_eq!(stack.pop_resolve().expect("top").object_id, 401);
    assert_eq!(stack.pop_resolve().expect("next").object_id, 301);
    assert_eq!(stack.pop_resolve().expect("next").object_id, 201);
    assert_eq!(stack.pop_resolve().expect("next").object_id, 101);
    assert_eq!(stack.pop_resolve().expect("last").object_id, 102);
    assert_eq!(stack.pop_resolve(), Err(StackBoundsError::StackEmpty));

    let mut dup = triggers;
    dup.push(dup[0]);
    assert_eq!(
        sort_triggers_apnap_push_order(1, &dup),
        Err(StackBoundsError::DuplicateTriggerId { trigger_id: 201 })
    );
}

#[test]
fn split_second_lock_and_max_stack_depth_fail_closed() {
    let mut stack = BoundedLifoStack::new();
    stack
        .push(BoundedStackEntry {
            object_id: 77,
            controller_seat: 0,
            split_second: true,
            is_mana_ability: false,
            is_special_action: false,
        })
        .expect("split-second spell pushes");
    assert!(stack.has_split_second());

    // Normal spell is blocked while split-second is on stack.
    assert_eq!(
        stack.push(BoundedStackEntry {
            object_id: 88,
            controller_seat: 1,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        }),
        Err(StackBoundsError::SplitSecondLocked {
            blocking_object_id: 77
        })
    );
    // Mana ability and special action are allowed and do not occupy the stack.
    assert_eq!(
        stack.push(BoundedStackEntry {
            object_id: 89,
            controller_seat: 1,
            split_second: false,
            is_mana_ability: true,
            is_special_action: false,
        }),
        Ok(1)
    );
    assert_eq!(stack.depth(), 1);

    // Popping clears the split-second lock.
    let _ = stack.pop_resolve().expect("resolve split-second");
    assert!(!stack.has_split_second());

    // Depth cap enforces MAX_STACK_DEPTH strictly.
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
