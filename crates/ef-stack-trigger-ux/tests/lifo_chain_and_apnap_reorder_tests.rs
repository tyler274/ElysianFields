//! Integration tests for visual LIFO stack chains, interaction highlights,
//! APNAP seat-grouped trigger reordering, and stack-interrupt auto-pass banners.

use ef_stack_trigger_ux::{
    ApnapReorderError, AutoPassInterruptBanner, InterruptBannerAction, InterruptBannerMode,
    PendingTrigger, STACK_BPS_MAX, SeatId, StackChainNode, StackHighlightState,
    StackInteractionKind, StackItemId, StackItemKind, StackLayoutParams, StackLinkArcKind,
    apply_bounded_move_permutation, build_lifo_chain_layout, group_triggers_apnap,
    is_trigger_bijection, lifo_resolves_order, preview_stack_interaction_highlights,
    reorder_seat_trigger, validate_same_seat_drag,
};

fn sample_stack() -> Vec<StackChainNode> {
    vec![
        StackChainNode {
            item_id: StackItemId(1),
            source_name: "Lightning Bolt".to_owned(),
            controller_seat: SeatId(0),
            kind: StackItemKind::Spell,
            target_ids: vec!["player-1".to_owned()],
            uncounterable: false,
            can_redirect_targets: true,
        },
        StackChainNode {
            item_id: StackItemId(2),
            source_name: "Counterspell".to_owned(),
            controller_seat: SeatId(1),
            kind: StackItemKind::Spell,
            target_ids: vec!["1".to_owned()],
            uncounterable: true,
            can_redirect_targets: false,
        },
        StackChainNode {
            item_id: StackItemId(3),
            source_name: "Draw Trigger".to_owned(),
            controller_seat: SeatId(0),
            kind: StackItemKind::TriggeredAbility,
            target_ids: vec![],
            uncounterable: false,
            can_redirect_targets: false,
        },
    ]
}

#[test]
fn lifo_chain_layout_orders_top_first_and_links_stack_targets() {
    let items = sample_stack();
    let layout = build_lifo_chain_layout(&items, StackLayoutParams::default());
    assert_eq!(layout.cards.len(), 3);
    assert_eq!(layout.cards[0].item_id, StackItemId(3));
    assert_eq!(layout.cards[0].resolves_order, 1);
    assert!(layout.cards[0].is_top);
    assert_eq!(layout.cards[2].item_id, StackItemId(1));
    assert_eq!(layout.cards[2].resolves_order, 3);
    assert_eq!(lifo_resolves_order(3, 2), 1);
    assert_eq!(lifo_resolves_order(0, 0), 0);

    for card in &layout.cards {
        assert!(card.x_bps <= STACK_BPS_MAX);
        assert!(card.y_bps <= STACK_BPS_MAX);
    }
    assert!(
        layout
            .link_arcs
            .iter()
            .any(|a| a.kind == StackLinkArcKind::TargetsStackItem && a.target_id == "1")
    );
    assert!(
        layout
            .link_arcs
            .iter()
            .any(|a| a.kind == StackLinkArcKind::TargetsExternal && a.target_id == "player-1")
    );
    assert_ne!(layout.digest_fnv1a, 0);
}

#[test]
fn interaction_highlights_cover_counter_redirect_and_copy_rules() {
    let items = sample_stack();

    let counters = preview_stack_interaction_highlights(
        &items,
        StackInteractionKind::Counterspell,
        Some(StackItemId(1)),
    );
    assert_eq!(
        counters[0].highlight,
        StackHighlightState::CounterableTarget
    );
    assert_eq!(counters[1].highlight, StackHighlightState::IllegalTarget); // uncounterable
    assert_eq!(counters[2].highlight, StackHighlightState::IllegalTarget); // ability

    let redirects =
        preview_stack_interaction_highlights(&items, StackInteractionKind::RedirectTarget, None);
    assert_eq!(redirects[0].highlight, StackHighlightState::RedirectTarget);
    assert_eq!(redirects[1].highlight, StackHighlightState::IllegalTarget);

    let copies =
        preview_stack_interaction_highlights(&items, StackInteractionKind::CopySpell, None);
    assert_eq!(copies[0].highlight, StackHighlightState::CopySource);
    assert_eq!(copies[1].highlight, StackHighlightState::CopySource);
    assert_eq!(copies[2].highlight, StackHighlightState::IllegalTarget);
}

#[test]
fn apnap_grouping_and_drag_reorder_preserve_bijection_and_reject_cross_seat() {
    let triggers = vec![
        PendingTrigger::new("t-p0-a", "Source A", "etb", SeatId(0), "Draw 1"),
        PendingTrigger::new("t-p2-a", "Source B", "etb", SeatId(2), "Gain 2"),
        PendingTrigger::new("t-p0-b", "Source C", "etb", SeatId(0), "Scry 1"),
        PendingTrigger::new("t-p0-c", "Source D", "etb", SeatId(0), "Create token"),
    ];

    let groups = group_triggers_apnap(&triggers, SeatId(0), 4);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].seat, SeatId(0));
    assert_eq!(groups[0].apnap_order, 0);
    assert_eq!(groups[1].seat, SeatId(2));

    let before = groups[0].trigger_ids.clone();
    let reordered = reorder_seat_trigger(&groups, SeatId(0), 0, 2).expect("valid reorder");
    assert!(is_trigger_bijection(
        &before,
        &reordered.groups[0].trigger_ids
    ));
    assert_eq!(reordered.groups[0].trigger_ids[2], "t-p0-a");
    assert_ne!(reordered.digest_fnv1a, 0);

    assert_eq!(
        validate_same_seat_drag(SeatId(0), SeatId(2)),
        Err(ApnapReorderError::CrossSeatReorderForbidden)
    );
    assert!(matches!(
        reorder_seat_trigger(&groups, SeatId(0), 0, 9),
        Err(ApnapReorderError::IndexOutOfBounds { .. })
    ));

    let perm = apply_bounded_move_permutation(4, 0, 2);
    assert_eq!(&perm[..4], &[1, 2, 0, 3]);
}

#[test]
fn interrupt_banner_pauses_holds_and_resumes_auto_pass() {
    let mut banner = AutoPassInterruptBanner::default();
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);

    banner.on_new_stack_item(StackItemId(7), "Swords to Plowshares", true, true);
    assert_eq!(banner.mode, InterruptBannerMode::InterruptedAutoPass);
    assert!(banner.auto_pass_suspended);
    assert!(banner.can_resume_auto_pass);
    assert!(banner.headline.contains("Swords to Plowshares"));

    banner.apply_action(InterruptBannerAction::HoldPriority);
    assert_eq!(banner.mode, InterruptBannerMode::HoldingPriority);
    assert!(banner.auto_pass_suspended);

    banner.apply_action(InterruptBannerAction::ResumeAutoPass);
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);
    assert!(!banner.auto_pass_suspended);

    // No interrupt if player has no legal response.
    banner.on_new_stack_item(StackItemId(8), "Opt", true, false);
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);

    banner.on_new_stack_item(StackItemId(9), "Cyclonic Rift", true, true);
    banner.on_stack_empty();
    assert_eq!(banner.mode, InterruptBannerMode::Hidden);
}
