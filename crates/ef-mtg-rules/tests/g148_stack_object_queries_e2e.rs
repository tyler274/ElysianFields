//! E2E tests for CR 405 stack-object query and assertion helpers.

#![forbid(unsafe_code)]

use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::stack::{Stack, StackItem, StackItemKind};

#[test]
fn stack_object_queries_respect_lifo_order_controller_counts_and_diagnostics() {
    let mut stack = Stack::new();
    let (p1, p2) = (PlayerId(1), PlayerId(2));

    stack.push(StackItem {
        id: ObjectId(10),
        kind: StackItemKind::Spell {
            object_id: ObjectId(10),
            controller: p1,
            card_def_id: CardDefId::new("lightning_bolt"),
        },
    });
    stack.push(StackItem {
        id: ObjectId(11),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(5),
            controller: p2,
            ability_id: AbilityId(42),
        },
    });
    // Topmost duplicate name should win LIFO search.
    stack.push(StackItem {
        id: ObjectId(12),
        kind: StackItemKind::Spell {
            object_id: ObjectId(12),
            controller: p2,
            card_def_id: CardDefId::new("lightning_bolt"),
        },
    });

    assert_eq!(stack.count_stack_objects_for_controller(p1), 1);
    assert_eq!(stack.count_stack_objects_for_controller(p2), 2);
    assert_eq!(stack.count_stack_objects_for_controller(PlayerId(3)), 0);

    let found_top = stack
        .find_stack_object_by_name("  LIGHTNING_BOLT ")
        .expect("should find top bolt");
    assert_eq!(found_top.id, ObjectId(12));
    assert!(stack.find_stack_object_by_name("").is_none());

    let ok_assert = stack.assert_stack_object_exists("42", Some(p2));
    assert!(ok_assert.found);
    assert_eq!(ok_assert.matched_item_id, Some(ObjectId(11)));
    assert_eq!(ok_assert.stack_len, 3);

    let wrong_ctrl = stack.assert_stack_object_exists("42", Some(p1));
    assert!(!wrong_ctrl.found);
    assert_eq!(wrong_ctrl.matched_item_id, None);
    assert!(wrong_ctrl.detail.contains("not found"));
    assert!(wrong_ctrl.detail.contains("lightning_bolt"));
}
