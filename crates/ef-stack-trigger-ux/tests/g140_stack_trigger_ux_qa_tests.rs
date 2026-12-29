#![forbid(unsafe_code)]
//! Integration QA tests for `ef-stack-trigger-ux`.

use ef_stack_trigger_ux::{
    ApnapReorderError, AutoPassInterruptBanner, BoundedLifoStack, BoundedStackEntry,
    COMMANDER_SEAT_COUNT, InterruptBannerAction, InterruptBannerMode, LegalActionAvailability,
    LegalMovesSummary, MAX_STACK_DEPTH, PendingApnapTrigger, PendingTrigger, PhaseId,
    PriorityContext, PriorityHoldMode, PriorityPreferences, PriorityStopReason, STACK_BPS_MAX,
    SeatId, SeatPriorityCheck, StackBoundsError, StackChainNode, StackItemId, StackItemKind,
    StackItemSummary, StackLayoutParams, StackLinkArcKind, StackTriggerUxShowcase,
    TriggerHeuristicRole, TriggerOrderQueue, build_lifo_chain_layout, group_triggers_apnap,
    is_trigger_bijection, lifo_resolves_order, next_seat_needing_priority,
    push_apnap_triggers_onto_stack, reorder_seat_trigger, should_pause_for_player,
    showcase_stack_trigger_ux, showcase_stack_trigger_ux_json, sort_triggers_apnap_push_order,
    validate_same_seat_drag,
};

fn entry(object_id: u64, controller_seat: u8, split_second: bool) -> BoundedStackEntry {
    BoundedStackEntry {
        object_id,
        controller_seat,
        split_second,
        is_mana_ability: false,
        is_special_action: false,
    }
}

#[test]
fn lifo_stack_depth_cap_split_second_and_resolution_order() {
    let mut stack = BoundedLifoStack::new();
    assert_eq!(stack.depth(), 0);
    assert_eq!(stack.pop_resolve(), Err(StackBoundsError::StackEmpty));
    assert_eq!(lifo_resolves_order(0, 0), 0);
    assert_eq!(lifo_resolves_order(4, 4), 0);
    assert_eq!(lifo_resolves_order(4, 3), 1);
    assert_eq!(lifo_resolves_order(4, 0), 4);

    // Invalid seat rejected.
    assert_eq!(
        stack.push(entry(1, COMMANDER_SEAT_COUNT, false)),
        Err(StackBoundsError::SeatOutOfRange {
            seat: COMMANDER_SEAT_COUNT
        })
    );

    // Fill to MAX_STACK_DEPTH and reject overflow.
    for i in 0..MAX_STACK_DEPTH {
        let depth = stack
            .push(entry(100 + i as u64, (i % 4) as u8, false))
            .expect("within depth cap");
        assert_eq!(depth, i + 1);
    }
    assert_eq!(
        stack.push(entry(999, 0, false)),
        Err(StackBoundsError::StackDepthExceeded {
            depth: MAX_STACK_DEPTH,
            max: MAX_STACK_DEPTH,
        })
    );

    // Pop all in strict reverse LIFO order.
    let expected_res = stack.resolution_order_ids();
    let mut popped = Vec::with_capacity(MAX_STACK_DEPTH);
    while let Ok(item) = stack.pop_resolve() {
        popped.push(item.object_id);
    }
    assert_eq!(popped, expected_res);
    assert_eq!(popped[0], 100 + (MAX_STACK_DEPTH as u64) - 1);
    assert_eq!(*popped.last().expect("non-empty"), 100);

    // Split-second blocks spells/abilities, permits mana abilities and special actions.
    let _ = stack.push(entry(42, 1, true)).expect("split second spell");
    assert!(stack.has_split_second());
    assert_eq!(stack.split_second_blocker(), Some(42));
    assert_eq!(
        stack.push(entry(43, 2, false)),
        Err(StackBoundsError::SplitSecondLocked {
            blocking_object_id: 42
        })
    );
    let mana = BoundedStackEntry {
        is_mana_ability: true,
        ..entry(44, 2, false)
    };
    let special = BoundedStackEntry {
        is_special_action: true,
        ..entry(45, 2, false)
    };
    assert_eq!(stack.push(mana), Ok(1));
    assert_eq!(stack.push(special), Ok(1));
    assert_eq!(stack.depth(), 1);

    // Popping clears the lock.
    let _ = stack.pop_resolve().expect("pop split second");
    assert!(!stack.has_split_second());
    assert_eq!(stack.push(entry(46, 2, false)), Ok(1));

    // Digest determinism and sensitivity.
    let mut stack_same = BoundedLifoStack::new();
    let _ = stack_same.push(entry(46, 2, false));
    assert_eq!(stack.digest_hex(), stack_same.digest_hex());
    assert_eq!(stack.digest_hex().len(), 16);
    let mut stack_diff = BoundedLifoStack::new();
    let _ = stack_diff.push(entry(46, 3, false));
    assert_ne!(stack.digest_hex(), stack_diff.digest_hex());
}

#[test]
fn apnap_trigger_ordering_drag_reorder_and_cross_seat_guards() {
    let batch = vec![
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
    // Active seat = 2 -> push order (bottom to top): 2, 3, 0, 1; resolves: 1, 0, 3, 2.
    let push_order = sort_triggers_apnap_push_order(2, &batch).expect("apnap sort");
    let push_seats: Vec<u8> = push_order.iter().map(|t| t.controller_seat).collect();
    assert_eq!(push_seats, vec![2, 3, 0, 1]);

    let mut stack = BoundedLifoStack::new();
    let pushed_ids =
        push_apnap_triggers_onto_stack(&mut stack, 2, &batch).expect("push apnap triggers");
    assert_eq!(pushed_ids, vec![20, 40, 30, 10]);
    assert_eq!(stack.resolution_order_ids(), vec![10, 30, 40, 20]);

    // Duplicate trigger ID and out-of-range active seat fail closed.
    let mut dup = batch.clone();
    dup.push(PendingApnapTrigger {
        trigger_id: 10,
        controller_seat: 0,
        local_order: 1,
    });
    assert_eq!(
        sort_triggers_apnap_push_order(0, &dup),
        Err(StackBoundsError::DuplicateTriggerId { trigger_id: 10 })
    );
    assert_eq!(
        sort_triggers_apnap_push_order(4, &batch),
        Err(StackBoundsError::SeatOutOfRange { seat: 4 })
    );

    // Atomic depth-overflow rejection leaves stack untouched.
    let mut almost_full = BoundedLifoStack::new();
    for i in 0..(MAX_STACK_DEPTH - 2) {
        let _ = almost_full.push(entry(i as u64, 0, false)).expect("fill");
    }
    assert_eq!(
        push_apnap_triggers_onto_stack(&mut almost_full, 2, &batch),
        Err(StackBoundsError::StackDepthExceeded {
            depth: MAX_STACK_DEPTH + 2,
            max: MAX_STACK_DEPTH,
        })
    );
    assert_eq!(almost_full.depth(), MAX_STACK_DEPTH - 2);

    // CR 603.3b seat-grouped drag-reorder and cross-seat guard.
    let triggers = vec![
        PendingTrigger::new("a1", "Src A1", "k.a1", SeatId(0), "tax")
            .with_role(TriggerHeuristicRole::SacrificeOrTax),
        PendingTrigger::new("a2", "Src A2", "k.a2", SeatId(0), "mana")
            .with_role(TriggerHeuristicRole::SetupOrMana),
        PendingTrigger::new("b1", "Src B1", "k.b1", SeatId(1), "draw")
            .with_role(TriggerHeuristicRole::DrawOrFilter),
    ];
    let groups = group_triggers_apnap(&triggers, SeatId(0), 4);
    assert_eq!(groups.len(), 2);
    let before_flat: Vec<String> = groups
        .iter()
        .flat_map(|g| g.trigger_ids.iter().cloned())
        .collect();
    let reordered = reorder_seat_trigger(&groups, SeatId(0), 0, 1).expect("reorder seat 0");
    assert!(is_trigger_bijection(
        &before_flat,
        &reordered.flat_bottom_to_top
    ));
    let noop = reorder_seat_trigger(&groups, SeatId(0), 0, 0).expect("noop reorder");
    assert_ne!(reordered.digest_fnv1a, noop.digest_fnv1a);

    assert_eq!(
        validate_same_seat_drag(SeatId(0), SeatId(1)),
        Err(ApnapReorderError::CrossSeatReorderForbidden)
    );
    assert!(validate_same_seat_drag(SeatId(1), SeatId(1)).is_ok());
    assert!(matches!(
        reorder_seat_trigger(&groups, SeatId(3), 0, 0),
        Err(ApnapReorderError::SeatNotFound { seat: SeatId(3) })
    ));
    assert!(matches!(
        reorder_seat_trigger(&groups, SeatId(0), 0, 5),
        Err(ApnapReorderError::IndexOutOfBounds { .. })
    ));

    // TriggerOrderQueue auto_order_optimal puts SetupOrMana on top (resolves first).
    let mut queue =
        TriggerOrderQueue::new(SeatId(0), vec![triggers[0].clone(), triggers[1].clone()])
            .expect("queue");
    queue.auto_order_optimal();
    assert_eq!(queue.resolution_preview()[0].trigger_id, "a2");
    assert_eq!(queue.entries()[0].trigger_id, "a1");
}

#[test]
fn autopass_stack_interrupt_banner_and_deterministic_showcase_digest() {
    let mut banner = AutoPassInterruptBanner::default();
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);

    // No legal response or auto-pass inactive -> banner remains hidden.
    banner.on_new_stack_item(StackItemId(1), "Spell A", true, false);
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);
    banner.on_new_stack_item(StackItemId(1), "Spell A", false, true);
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);

    // Active auto-pass + legal response -> pauses auto-pass and tracks actions.
    banner.on_new_stack_item(StackItemId(7), "Lightning Bolt", true, true);
    assert_eq!(banner.mode, InterruptBannerMode::InterruptedAutoPass);
    assert!(banner.auto_pass_suspended);
    assert!(banner.headline.is_ascii());

    banner.apply_action(InterruptBannerAction::ResolveTop);
    assert!(banner.detail.contains("resolved"));
    banner.apply_action(InterruptBannerAction::HoldPriority);
    assert_eq!(banner.mode, InterruptBannerMode::HoldingPriority);
    banner.on_stack_empty();
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);
    assert!(!banner.auto_pass_suspended);

    // Priority preferences: resolve-all-except-triggers, yields, phase/turn resets, cyclic next.
    let mut prefs = PriorityPreferences::new();
    prefs.set_resolve_all_except_triggers(true);
    let trig_ctx = PriorityContext {
        viewer_seat: SeatId(0),
        active_seat: SeatId(1),
        phase: PhaseId::FirstMain,
        stack_top: Some(StackItemSummary {
            item_id: StackItemId(9),
            ability_key: Some("k.trig".to_owned()),
            controller_seat: SeatId(1),
            kind: StackItemKind::TriggeredAbility,
        }),
        legal_actions: LegalActionAvailability::HasInstantSpeedAction,
        just_cast_own_item: false,
        mandatory_decision: false,
    };
    assert_eq!(
        should_pause_for_player(&prefs, &trig_ctx).reason,
        PriorityStopReason::TriggerPausedUnderResolveAllExcept
    );
    let _ = prefs.yield_to_ability("k.trig").expect("yield");
    assert_eq!(
        should_pause_for_player(&prefs, &trig_ctx).reason,
        PriorityStopReason::AllMatchingAbilitiesYielded
    );

    prefs.set_mode(PriorityHoldMode::FullControlThisPhase);
    prefs.on_phase_advance();
    assert_eq!(prefs.mode(), PriorityHoldMode::Normal);
    prefs.set_mode(PriorityHoldMode::PassTurn);
    prefs.on_turn_advance();
    assert_eq!(prefs.mode(), PriorityHoldMode::Normal);

    let pass_prefs = PriorityPreferences::new();
    let mut hold_prefs = PriorityPreferences::new();
    hold_prefs.set_mode(PriorityHoldMode::HoldFullControl);
    assert_eq!(next_seat_needing_priority(&[], SeatId(0)), None);
    let checks = [
        SeatPriorityCheck {
            seat: SeatId(0),
            prefs: &pass_prefs,
            current_step_pinned: false,
            moves: LegalMovesSummary::default(),
        },
        SeatPriorityCheck {
            seat: SeatId(1),
            prefs: &hold_prefs,
            current_step_pinned: false,
            moves: LegalMovesSummary::default(),
        },
    ];
    assert_eq!(
        next_seat_needing_priority(&checks, SeatId(0)),
        Some(SeatId(1))
    );

    // Stack chain layout stays within 0..=STACK_BPS_MAX and emits internal/external arcs.
    let nodes = vec![
        StackChainNode {
            item_id: StackItemId(1),
            source_name: "Bolt".to_owned(),
            controller_seat: SeatId(0),
            kind: StackItemKind::Spell,
            target_ids: vec!["perm-1".to_owned()],
            uncounterable: false,
            can_redirect_targets: true,
        },
        StackChainNode {
            item_id: StackItemId(2),
            source_name: "Counterspell".to_owned(),
            controller_seat: SeatId(1),
            kind: StackItemKind::Spell,
            target_ids: vec!["1".to_owned()],
            uncounterable: false,
            can_redirect_targets: true,
        },
    ];
    let layout_a = build_lifo_chain_layout(&nodes, StackLayoutParams::default());
    let layout_b = build_lifo_chain_layout(&nodes, StackLayoutParams::default());
    assert_eq!(layout_a.digest_fnv1a, layout_b.digest_fnv1a);
    assert!(
        layout_a
            .cards
            .iter()
            .all(|c| c.x_bps <= STACK_BPS_MAX && c.y_bps <= STACK_BPS_MAX)
    );
    assert!(
        layout_a
            .link_arcs
            .iter()
            .any(|a| a.kind == StackLinkArcKind::TargetsStackItem)
    );
    assert!(
        layout_a
            .link_arcs
            .iter()
            .any(|a| a.kind == StackLinkArcKind::TargetsExternal)
    );

    // Showcase determinism and pure-ASCII JSON round-trip.
    let sc_a = showcase_stack_trigger_ux();
    let sc_b = showcase_stack_trigger_ux();
    assert_eq!(sc_a, sc_b);
    assert_eq!(sc_a.state_digest, sc_b.state_digest);
    let json_a = showcase_stack_trigger_ux_json();
    let json_b = showcase_stack_trigger_ux_json();
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    let decoded: StackTriggerUxShowcase = serde_json::from_str(&json_a).expect("roundtrip");
    assert_eq!(decoded, sc_a);
}
