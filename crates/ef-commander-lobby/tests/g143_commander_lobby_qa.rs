//! G143.17 QA suite for `ef-commander-lobby`:
//! - Hidden-vs-open decklist privacy separation across all viewer roles & privacy modes
//! - Rule-0 bracket advisory bounds (`1..=5`) and unanimous 4-seat Ante consensus
//! - Smart auto-pass priority gating across all 4 `AutoPassPolicy` modes
//! - Deterministic 4-player lobby simulation & redaction invariants

#![forbid(unsafe_code)]

use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, LobbyAnteConsensusReport, LobbyAuditError,
    LobbySeatAnteEntry, MAX_COMMANDER_BRACKET, MIN_COMMANDER_BRACKET, PowerBracket,
    PriorityHoldReason, PriorityPassReason, PriorityPassResolver, PriorityRoundOutcome,
    SeatBracketEntry, SeatLegalActionSummary, ante_enabled_pure, bracket_rank_pure,
    decklist_projection_mask, evaluate_lobby_ante_consensus, evaluate_lobby_bracket_advisory,
    evaluate_lobby_privacy_mask_for_viewer, evaluate_priority_decision,
    is_valid_bracket_number_pure, simulate_commander_lobby_session,
};
use ef_mtg_rules::PlayerId;

#[test]
fn privacy_masks_enforce_zero_leak_for_opponents_and_spectators() {
    for owner in 0_u8..4 {
        // Owner and host validator always retain full visibility.
        for mode in [
            DecklistPrivacyMode::HostValidationOnly,
            DecklistPrivacyMode::RevealCommandersOnly,
            DecklistPrivacyMode::FullOpenDecklists,
        ] {
            let owner_mask =
                evaluate_lobby_privacy_mask_for_viewer(mode, owner, Some(owner), false);
            assert!(owner_mask.exposes_commanders());
            assert!(owner_mask.exposes_decklist_cards());
            assert!(owner_mask.exposes_validation_messages());
            assert!(!owner_mask.is_redacted());

            let host_mask = evaluate_lobby_privacy_mask_for_viewer(mode, owner, None, true);
            assert!(host_mask.exposes_commanders());
            assert!(host_mask.exposes_decklist_cards());
            assert!(host_mask.exposes_validation_messages());
            assert!(!host_mask.is_redacted());
        }

        // Opponents and spectators under HostValidationOnly see zero cards/commanders/messages.
        let opp_seat = (owner + 1) % 4;
        for viewer in [Some(opp_seat), None] {
            let strict = evaluate_lobby_privacy_mask_for_viewer(
                DecklistPrivacyMode::HostValidationOnly,
                owner,
                viewer,
                false,
            );
            assert!(!strict.exposes_commanders());
            assert!(!strict.exposes_decklist_cards());
            assert!(!strict.exposes_validation_messages());
            assert!(strict.is_redacted());

            let cmd_only = evaluate_lobby_privacy_mask_for_viewer(
                DecklistPrivacyMode::RevealCommandersOnly,
                owner,
                viewer,
                false,
            );
            assert!(cmd_only.exposes_commanders());
            assert!(!cmd_only.exposes_decklist_cards());
            assert!(!cmd_only.exposes_validation_messages());
            assert!(cmd_only.is_redacted());

            let open = evaluate_lobby_privacy_mask_for_viewer(
                DecklistPrivacyMode::FullOpenDecklists,
                owner,
                viewer,
                false,
            );
            assert!(open.exposes_commanders());
            assert!(open.exposes_decklist_cards());
            assert!(open.exposes_validation_messages());
            assert!(!open.is_redacted());
        }
    }

    let raw_non_owner = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, false);
    assert!(raw_non_owner.is_redacted());
    assert!(!raw_non_owner.exposes_decklist_cards());
}

#[test]
fn bracket_advisory_and_ante_consensus_enforce_bounds_and_unanimity() {
    assert_eq!(bracket_rank_pure(PowerBracket::Exhibition1), 1);
    assert_eq!(bracket_rank_pure(PowerBracket::Competitive5), 5);
    assert!(!is_valid_bracket_number_pure(0));
    assert!(!is_valid_bracket_number_pure(6));
    assert!(is_valid_bracket_number_pure(MIN_COMMANDER_BRACKET));
    assert!(is_valid_bracket_number_pure(MAX_COMMANDER_BRACKET));

    let valid_seats = [
        SeatBracketEntry {
            seat_index: 0,
            bracket: Some(2),
        },
        SeatBracketEntry {
            seat_index: 1,
            bracket: Some(3),
        },
        SeatBracketEntry {
            seat_index: 2,
            bracket: None,
        },
        SeatBracketEntry {
            seat_index: 3,
            bracket: Some(5),
        },
    ];
    let advisory = evaluate_lobby_bracket_advisory(3, &valid_seats).expect("valid advisory");
    assert_eq!(advisory.min_ranked, Some(2));
    assert_eq!(advisory.max_ranked, Some(5));
    assert_eq!(advisory.max_spread, 3);
    assert_eq!(advisory.unranked_seats, vec![2]);
    assert_eq!(advisory.mismatched_seats, vec![3]);

    // Invalid target bracket, invalid seat bracket, duplicate seat, and OOB seat fail closed.
    assert!(matches!(
        evaluate_lobby_bracket_advisory(0, &valid_seats),
        Err(LobbyAuditError::InvalidBracket { bracket: 0, .. })
    ));
    let mut dup = valid_seats;
    dup[3].seat_index = 0;
    assert!(matches!(
        evaluate_lobby_bracket_advisory(3, &dup),
        Err(LobbyAuditError::DuplicateSeat { seat_index: 0 })
    ));
    let mut oob = valid_seats;
    oob[2].seat_index = 4;
    assert!(matches!(
        evaluate_lobby_bracket_advisory(3, &oob),
        Err(LobbyAuditError::SeatOutOfRange { seat_index: 4 })
    ));

    // Ante requires explicit request AND unanimous 4-seat opt-in.
    assert!(!ante_enabled_pure(true, [true, true, true, false]));
    assert!(!ante_enabled_pure(false, [true, true, true, true]));
    assert!(ante_enabled_pure(true, [true, true, true, true]));

    let unanimous = [0, 1, 2, 3].map(|seat_index| LobbySeatAnteEntry {
        seat_index,
        ante_opt_in: true,
    });
    let report: LobbyAnteConsensusReport =
        evaluate_lobby_ante_consensus(true, &unanimous).expect("valid ante consensus");
    assert!(report.ante_enabled);
    assert_eq!(report.opted_in_count, 4);
    assert!(report.starters_unloseable);
    assert!(report.designs_unloseable);

    let mut partial = unanimous;
    partial[2].ante_opt_in = false;
    let blocked = evaluate_lobby_ante_consensus(true, &partial).expect("partial vote report");
    assert!(!blocked.ante_enabled);
    assert_eq!(blocked.opted_in_count, 3);
    assert!(blocked.starters_unloseable);
    assert!(blocked.designs_unloseable);
}

#[test]
fn smart_auto_pass_holds_legal_actions_and_interrupts_yield_on_new_stack_item() {
    let seats = [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    assert!(
        evaluate_priority_decision(
            PlayerId(0),
            AutoPassPolicy::SmartAutoPassNoLegalMoves,
            SeatLegalActionSummary::none(),
            false,
        )
        .is_auto_pass()
    );
    let hold = evaluate_priority_decision(
        PlayerId(1),
        AutoPassPolicy::SmartAutoPassNoLegalMoves,
        SeatLegalActionSummary::new(0, 0).with_other_zones(1),
        false,
    );
    assert!(hold.holds_priority());

    let mut resolver = PriorityPassResolver::new(&seats);
    assert!(resolver.set_policy(PlayerId(1), AutoPassPolicy::YieldUntilEndOfTurn));
    assert!(resolver.set_policy(PlayerId(2), AutoPassPolicy::Disabled));
    assert!(resolver.set_policy(PlayerId(3), AutoPassPolicy::HoldFullControl));

    // All empty except disabled/full-control seats.
    let legal = std::collections::BTreeMap::from([
        (PlayerId(0), SeatLegalActionSummary::none()),
        (PlayerId(1), SeatLegalActionSummary::none()),
        (PlayerId(2), SeatLegalActionSummary::none()),
        (PlayerId(3), SeatLegalActionSummary::none()),
    ]);
    let trace = resolver.resolve_apnap_cycle(PlayerId(0), &legal);
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(2),
            reason: PriorityHoldReason::AutoPassDisabled,
        }
    );
    assert!(trace.decisions[0].is_auto_pass());
    assert_eq!(
        trace.decisions[1],
        ef_commander_lobby::PriorityDecision::AutoPass {
            seat: PlayerId(1),
            reason: PriorityPassReason::YieldedUntilEndOfTurn,
        }
    );

    // Pushing a new stack item interrupts YieldUntilEndOfTurn on PlayerId(1).
    resolver.notify_new_stack_item();
    let interrupted = resolver.resolve_apnap_cycle(PlayerId(0), &legal);
    assert_eq!(
        interrupted.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(1),
            reason: PriorityHoldReason::StackInterrupt,
        }
    );
}

#[test]
fn lobby_simulation_summary_is_deterministic_and_redacts_hidden_zones() {
    let a = simulate_commander_lobby_session();
    let b = simulate_commander_lobby_session();
    assert_eq!(a, b);
    assert!(a.rule0_consensus);
    assert!(a.redaction_verified);
    assert!(a.spectator_delay.hidden_before_delay);
    assert!(a.spectator_delay.visible_at_delay);
    assert_eq!(a.player_count, 4);
    assert_eq!(a.emote_deliveries, 2);
}
