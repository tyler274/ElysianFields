//! E2E tests for `ef-commander-lobby`: smart auto-pass priority skipping,
//! Rule-0 admin privacy enforcement, and deterministic 4-player lobby flow.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, LobbyAdminPrivacyConfig, PriorityPassResolver,
    PriorityRoundOutcome, SeatLegalActionSummary, decklist_projection_mask,
    evaluate_priority_decision, simulate_commander_lobby_session,
};
use ef_mtg_rules::PlayerId;

#[test]
fn smart_autopass_skips_zero_legal_move_seats_and_holds_opponents_with_responses() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut resolver = PriorityPassResolver::new(&[p1, p2, p3, p4]);
    assert!(resolver.set_policy(p2, AutoPassPolicy::YieldUntilEndOfTurn));
    assert!(resolver.set_policy(p4, AutoPassPolicy::HoldFullControl));

    // P1 and P2 have zero legal plays; P3 has an instant-speed response in hand.
    let mut actions = BTreeMap::new();
    let _ = actions.insert(p1, SeatLegalActionSummary::none());
    let _ = actions.insert(p2, SeatLegalActionSummary::none());
    let _ = actions.insert(p3, SeatLegalActionSummary::new(1, 0));
    let _ = actions.insert(p4, SeatLegalActionSummary::none());

    let round = resolver.resolve_apnap_cycle(p1, &actions);
    assert!(matches!(
        round.outcome,
        PriorityRoundOutcome::WaitingForSeat { seat, .. } if seat == p3
    ));
    assert_eq!(round.decisions.len(), 3);
    assert!(round.decisions[0].is_auto_pass());
    assert!(round.decisions[1].is_auto_pass());
    assert!(round.decisions[2].holds_priority());

    // Direct policy invariant: SmartAutoPassNoLegalMoves NEVER skips a seat with >= 1 legal move.
    let decision = evaluate_priority_decision(
        p3,
        AutoPassPolicy::SmartAutoPassNoLegalMoves,
        SeatLegalActionSummary::none().with_other_zones(1),
        false,
    );
    assert!(decision.holds_priority());

    // New stack item interrupts YieldUntilEndOfTurn for P2 when P2 has a legal play.
    let _ = resolver.notify_new_stack_item();
    assert!(resolver.has_pending_stack_interrupt(p2));
    let _ = actions.insert(p2, SeatLegalActionSummary::new(0, 1));
    let interrupted = resolver.resolve_apnap_cycle(p1, &actions);
    assert!(matches!(
        interrupted.outcome,
        PriorityRoundOutcome::WaitingForSeat { seat, .. } if seat == p2
    ));
}

#[test]
fn lobby_privacy_modes_and_admin_simulation_enforce_zero_secret_leaks() {
    // Non-host, non-owner projections under HostValidationOnly redact everything.
    let closed_non_owner = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, false);
    assert!(closed_non_owner.is_redacted());
    assert!(!closed_non_owner.exposes_decklist_cards());
    assert!(!closed_non_owner.exposes_commanders());

    // RevealCommandersOnly shows commanders only, never decklist cards.
    let cmd_only = decklist_projection_mask(DecklistPrivacyMode::RevealCommandersOnly, false);
    assert!(cmd_only.exposes_commanders());
    assert!(!cmd_only.exposes_decklist_cards());

    // FullOpenDecklists permits decklist inspection.
    let open = decklist_projection_mask(DecklistPrivacyMode::FullOpenDecklists, false);
    assert!(open.exposes_commanders());
    assert!(open.exposes_decklist_cards());

    // Owner always sees own decklist regardless of privacy mode.
    let owner = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, true);
    assert!(owner.exposes_decklist_cards());

    // Default admin privacy config is fail-closed HostValidationOnly.
    assert_eq!(
        LobbyAdminPrivacyConfig::default().privacy_mode,
        DecklistPrivacyMode::HostValidationOnly
    );

    // End-to-end 4-player lobby simulation covers Rule-0, redaction, timers, reconnect, spectator delay.
    let summary = simulate_commander_lobby_session();
    assert_eq!(summary.player_count, 4);
    assert!(summary.rule0_consensus);
    assert!(summary.redaction_verified);
    assert!(summary.spectator_delay.hidden_before_delay);
    assert!(summary.spectator_delay.visible_at_delay);
}
