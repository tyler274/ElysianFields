#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityDecision, PriorityHoldReason, PriorityPassReason,
    PriorityPassResolver, PriorityRoundOutcome, SeatLegalActionSummary, decklist_projection_mask,
    evaluate_priority_decision,
};
use ef_mtg_rules::PlayerId;

#[test]
fn smart_autopass_yields_only_on_zero_legal_moves_and_leaves_others_unaffected() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let mut resolver = PriorityPassResolver::new(&[p0, p1, p2, p3]);
    assert_eq!(
        resolver.policy(p0),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );

    // Every seat with zero legal moves in all zones auto-passes cleanly.
    let empty_actions = BTreeMap::from([
        (p0, SeatLegalActionSummary::none()),
        (p1, SeatLegalActionSummary::none()),
        (p2, SeatLegalActionSummary::none()),
        (p3, SeatLegalActionSummary::none()),
    ]);
    let all_pass = resolver.resolve_apnap_cycle(p0, &empty_actions);
    assert_eq!(all_pass.outcome, PriorityRoundOutcome::AllPassed);
    assert_eq!(all_pass.decisions.len(), 4);
    assert!(all_pass.decisions.iter().all(|d| d.is_auto_pass()));

    // Hand, board, and other-zone actions each hold priority individually.
    for summary in [
        SeatLegalActionSummary::new(1, 0),
        SeatLegalActionSummary::new(0, 1),
        SeatLegalActionSummary::none().with_other_zones(1),
        SeatLegalActionSummary::new(u32::MAX, u32::MAX).with_other_zones(u32::MAX),
    ] {
        let decision = evaluate_priority_decision(
            p2,
            AutoPassPolicy::SmartAutoPassNoLegalMoves,
            summary,
            false,
        );
        assert!(decision.holds_priority());
    }

    // Seat 1 has zero moves and auto-passes while Seat 2 keeps its full window.
    let mixed = BTreeMap::from([
        (p0, SeatLegalActionSummary::none()),
        (p1, SeatLegalActionSummary::none()),
        (p2, SeatLegalActionSummary::new(0, 1)),
        (p3, SeatLegalActionSummary::new(2, 0)),
    ]);
    let trace = resolver.resolve_apnap_cycle(p1, &mixed);
    assert_eq!(
        trace.decisions[0],
        PriorityDecision::AutoPass {
            seat: p1,
            reason: PriorityPassReason::NoLegalActions,
        }
    );
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p2,
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );
    assert_eq!(trace.decisions.len(), 2);

    // Determinism check: repeating the exact same cycle yields identical trace.
    let trace_repeat = resolver.resolve_apnap_cycle(p1, &mixed);
    assert_eq!(trace, trace_repeat);
}

#[test]
fn stack_mutation_wakes_yielded_seat_without_dropping_interrupt_for_earlier_pause() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let mut resolver = PriorityPassResolver::new(&[p0, p1, p2, p3]);
    assert!(resolver.set_policy(p1, AutoPassPolicy::YieldUntilEndOfTurn));
    assert!(!resolver.has_pending_stack_interrupt(p1));

    // Before stack mutation, yielded seat auto-passes even if it has legal actions.
    let with_p1_action = BTreeMap::from([
        (p0, SeatLegalActionSummary::none()),
        (p1, SeatLegalActionSummary::new(2, 1)),
        (p2, SeatLegalActionSummary::none()),
        (p3, SeatLegalActionSummary::none()),
    ]);
    let yielded = resolver.resolve_apnap_cycle(p1, &with_p1_action);
    assert_eq!(yielded.outcome, PriorityRoundOutcome::AllPassed);
    assert_eq!(
        yielded.decisions[0],
        PriorityDecision::AutoPass {
            seat: p1,
            reason: PriorityPassReason::YieldedUntilEndOfTurn,
        }
    );

    // Opponent casts a spell onto the stack while Seat 0 also has a response.
    let rev = resolver.notify_new_stack_item();
    assert_eq!(rev, 1);
    assert!(resolver.has_pending_stack_interrupt(p1));

    let p0_and_p1 = BTreeMap::from([
        (p0, SeatLegalActionSummary::new(1, 0)),
        (p1, SeatLegalActionSummary::none()),
        (p2, SeatLegalActionSummary::none()),
        (p3, SeatLegalActionSummary::none()),
    ]);
    let paused_on_p0 = resolver.resolve_apnap_cycle(p0, &p0_and_p1);
    assert_eq!(
        paused_on_p0.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p0,
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );
    // Interrupt for p1 must NOT be prematurely cleared when loop paused on p0.
    assert!(resolver.has_pending_stack_interrupt(p1));

    // Once p0 passes, p1 wakes immediately with StackInterrupt and reverts to smart auto-pass.
    let p0_passed = BTreeMap::from([
        (p0, SeatLegalActionSummary::none()),
        (p1, SeatLegalActionSummary::none()),
        (p2, SeatLegalActionSummary::none()),
        (p3, SeatLegalActionSummary::none()),
    ]);
    let woke_p1 = resolver.resolve_apnap_cycle(p0, &p0_passed);
    assert_eq!(
        woke_p1.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p1,
            reason: PriorityHoldReason::StackInterrupt,
        }
    );
    assert!(!resolver.has_pending_stack_interrupt(p1));
    assert_eq!(
        resolver.policy(p1),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );

    // Next cycle with 0 legal plays auto-passes p1 again cleanly.
    let resumed = resolver.resolve_apnap_cycle(p0, &p0_passed);
    assert_eq!(resumed.outcome, PriorityRoundOutcome::AllPassed);
}

#[test]
fn full_control_and_disabled_persist_across_turns_and_privacy_mask_redacts_hidden_lists() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let mut resolver = PriorityPassResolver::new(&[p0, p1, p2, p3]);
    assert!(resolver.set_policy(p0, AutoPassPolicy::HoldFullControl));
    assert!(resolver.set_policy(p1, AutoPassPolicy::Disabled));
    assert!(resolver.set_policy(p2, AutoPassPolicy::YieldUntilEndOfTurn));
    assert!(!resolver.set_policy(PlayerId(99), AutoPassPolicy::HoldFullControl));

    resolver.begin_new_turn();
    assert_eq!(resolver.policy(p0), Some(AutoPassPolicy::HoldFullControl));
    assert_eq!(resolver.policy(p1), Some(AutoPassPolicy::Disabled));
    assert_eq!(
        resolver.policy(p2),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );
    assert_eq!(
        resolver.policy(p3),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );

    let empty = BTreeMap::new();
    let hold_p0 = resolver.resolve_apnap_cycle(p0, &empty);
    assert_eq!(
        hold_p0.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p0,
            reason: PriorityHoldReason::FullControlEnabled,
        }
    );
    let hold_p1 = resolver.resolve_apnap_cycle(p1, &empty);
    assert_eq!(
        hold_p1.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p1,
            reason: PriorityHoldReason::AutoPassDisabled,
        }
    );

    // Non-host projection under HostValidationOnly exposes zero hidden decklist cards.
    let mask = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, false);
    assert!(mask.is_redacted());
    assert!(!mask.exposes_commanders());
    assert!(!mask.exposes_decklist_cards());
    assert!(!mask.exposes_validation_messages());

    let host_mask = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, true);
    assert!(!host_mask.is_redacted());
    assert!(host_mask.exposes_decklist_cards());
}
