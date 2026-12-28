//! Integration tests for live 4-seat priority, smart auto-pass stack interrupts,
//! Rule-0 decklist privacy gating, and starter-deck safety across extraction transitions.

use ef_commander_live_session::{
    LiveAutoPassMode, LiveHoldReason, LivePriorityCoordinator, LiveSafetyTransitionState,
    project_live_decklist_view, settle_live_extraction_transition,
};

#[test]
fn live_priority_coordinator_handles_smart_autopass_and_stack_interrupts() {
    let mut coord = LivePriorityCoordinator::new();

    // All zero legal plays: every seat auto-passes in APNAP order.
    let all_pass = coord.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(all_pass.waiting_seat, None);
    assert_eq!(all_pass.decisions.len(), 4);
    assert_eq!(all_pass.digest_hex.len(), 16);

    // Seat 2 has 1 legal play: seats 0 and 1 auto-pass, seat 2 holds.
    let held = coord.resolve_apnap_priority_pass(0, [0, 0, 1, 0]);
    assert_eq!(held.waiting_seat, Some(2));
    assert_eq!(held.hold_reason, Some(LiveHoldReason::HasLegalActions));

    // Seat 3 yields until end of turn, then seat 0 pushes onto stack -> interrupts seat 3.
    assert!(coord.set_mode(3, LiveAutoPassMode::YieldUntilEndOfTurn));
    let quiet_yield = coord.resolve_apnap_priority_pass(3, [0, 0, 0, 2]);
    assert_eq!(quiet_yield.waiting_seat, None);

    let rev = coord.notify_stack_push(0);
    assert_eq!(rev, 1);
    let interrupted = coord.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(interrupted.waiting_seat, Some(1));
    assert_eq!(
        interrupted.hold_reason,
        Some(LiveHoldReason::StackInterrupt)
    );

    // Determinism across repeated runs on clean state.
    let mut coord_b = LivePriorityCoordinator::new();
    let repeat = coord_b.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(all_pass.digest_hex, repeat.digest_hex);
}

#[test]
fn rule0_decklist_privacy_blocks_non_host_and_preserves_starter_safety() {
    let cards = vec!["Sol Ring".to_owned(), "SecretComboCard".to_owned()];

    // Non-owner, non-host under closed visibility: redacted completely.
    let opp = project_live_decklist_view(0, Some(1), false, false, true, &cards);
    assert!(opp.decklist_redacted);
    assert!(opp.visible_card_names.is_none());
    assert_eq!(opp.total_card_count, 2);
    assert!(opp.is_validated_legal);

    // Owner and host validator always see full list.
    let owner = project_live_decklist_view(0, Some(0), false, false, true, &cards);
    let host = project_live_decklist_view(0, Some(1), true, false, true, &cards);
    assert!(!owner.decklist_redacted);
    assert!(!host.decklist_redacted);
    assert_eq!(owner.visible_card_names.as_deref(), Some(cards.as_slice()));
    assert_eq!(host.visible_card_names.as_deref(), Some(cards.as_slice()));

    // Open visibility lets peers inspect validated decklists.
    let open = project_live_decklist_view(0, Some(2), false, true, true, &cards);
    assert!(!open.decklist_redacted);
    assert_eq!(open.visible_card_names.as_deref(), Some(cards.as_slice()));

    // Starter decks and permanent designs survive both failed and succeeded extractions.
    let start = LiveSafetyTransitionState {
        starter_decks_intact: 2,
        permanent_designs_count: 5,
        banked_shards: 100,
        pending_raid_shards: 40,
    };
    let failed = settle_live_extraction_transition(start, true);
    assert_eq!(failed.starter_decks_intact, 2);
    assert_eq!(failed.permanent_designs_count, 5);
    assert_eq!(failed.banked_shards, 100);
    assert_eq!(failed.pending_raid_shards, 0);

    let ok = settle_live_extraction_transition(start, false);
    assert_eq!(ok.starter_decks_intact, 2);
    assert_eq!(ok.permanent_designs_count, 5);
    assert_eq!(ok.banked_shards, 140);
    assert_eq!(ok.pending_raid_shards, 0);
}
