//! G142.12 regression QA for 4-player Commander board state, auto-pass priority
//! semantics, hidden-info privacy, commander damage snapshot parity, and
//! high-volume stress invariants in `ef-commander-live-session`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, LIVE_POD_SEAT_COUNT, LiveAutoPassMode,
    LiveHoldReason, LivePassReason, LivePriorityCoordinator, LivePriorityOutcome,
    LiveSafetyTransitionState, SeatConfig, SeatRole, SessionConfig, SessionPhase,
    can_inspect_live_decklist, project_live_decklist_view, settle_live_extraction_transition,
};
use ef_mtg_rules::{ObjectId, PlayerId};

fn four_human_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Alice".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bob".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Cara".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Drew".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn keep_all_hands(session: &mut CommanderLiveSession) {
    for seat in session.seat_ids() {
        session
            .submit_command(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("initial keep succeeds");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
}

#[test]
fn four_player_autopass_skips_zero_action_seats_and_holds_responder() {
    let mut coord_a = LivePriorityCoordinator::new();
    let mut coord_b = LivePriorityCoordinator::new();

    // Invalid out-of-range seat rejected without altering state.
    assert!(!coord_a.set_mode(LIVE_POD_SEAT_COUNT as u8, LiveAutoPassMode::HoldFullControl));

    // Seats 0 and 1 have zero legal actions; seat 2 has 2 legal actions and retains priority.
    let report_a = coord_a.resolve_apnap_priority_pass(0, [0, 0, 2, 0]);
    let report_b = coord_b.resolve_apnap_priority_pass(0, [0, 0, 2, 0]);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.waiting_seat, Some(2));
    assert_eq!(report_a.hold_reason, Some(LiveHoldReason::HasLegalActions));
    assert_eq!(report_a.decisions.len(), 3);
    assert_eq!(
        report_a.decisions[0],
        LivePriorityOutcome::AutoPass {
            seat_id: 0,
            reason: LivePassReason::NoLegalActions,
        }
    );
    assert_eq!(
        report_a.decisions[1],
        LivePriorityOutcome::AutoPass {
            seat_id: 1,
            reason: LivePassReason::NoLegalActions,
        }
    );
    assert_eq!(
        report_a.decisions[2],
        LivePriorityOutcome::HoldPriority {
            seat_id: 2,
            reason: LiveHoldReason::HasLegalActions,
        }
    );
    assert_eq!(report_a.digest_hex.len(), 16);
    assert!(
        report_a
            .digest_hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );

    // YieldUntilEndOfTurn is interrupted across all non-acting seats when a stack push lands,
    // and unvisited downstream seats retain their pending interrupt until priority reaches them.
    assert!(coord_a.set_mode(1, LiveAutoPassMode::YieldUntilEndOfTurn));
    assert!(coord_a.set_mode(2, LiveAutoPassMode::YieldUntilEndOfTurn));
    assert!(coord_a.set_mode(3, LiveAutoPassMode::YieldUntilEndOfTurn));
    assert_eq!(coord_a.notify_stack_push(0), 1);

    let first_hold = coord_a.resolve_apnap_priority_pass(0, [0, 0, 0, 0]);
    assert_eq!(first_hold.waiting_seat, Some(1));
    assert_eq!(first_hold.hold_reason, Some(LiveHoldReason::StackInterrupt));
    assert_eq!(
        coord_a.modes[1],
        LiveAutoPassMode::SmartAutoPassNoLegalMoves
    );
    assert!(coord_a.pending_interrupts[2]);
    assert!(coord_a.pending_interrupts[3]);

    let second_hold = coord_a.resolve_apnap_priority_pass(2, [0, 0, 0, 0]);
    assert_eq!(second_hold.waiting_seat, Some(2));
    assert_eq!(
        second_hold.hold_reason,
        Some(LiveHoldReason::StackInterrupt)
    );
    assert!(coord_a.pending_interrupts[3]);

    let third_hold = coord_a.resolve_apnap_priority_pass(3, [0, 0, 0, 0]);
    assert_eq!(third_hold.waiting_seat, Some(3));
    assert_eq!(third_hold.hold_reason, Some(LiveHoldReason::StackInterrupt));

    // Turn reset clears remaining YieldUntilEndOfTurn and pending interrupts cleanly.
    assert!(coord_a.set_mode(1, LiveAutoPassMode::YieldUntilEndOfTurn));
    assert_eq!(coord_a.notify_stack_push(0), 2);
    coord_a.begin_new_turn();
    assert_eq!(
        coord_a.modes[1],
        LiveAutoPassMode::SmartAutoPassNoLegalMoves
    );
    assert_eq!(coord_a.pending_interrupts, [false; LIVE_POD_SEAT_COUNT]);
    let all_pass = coord_a.resolve_apnap_priority_pass(0, [0, 0, 0, 0]);
    assert_eq!(all_pass.waiting_seat, None);
    assert_eq!(all_pass.decisions.len(), LIVE_POD_SEAT_COUNT);
}

#[test]
fn four_player_session_privacy_commander_damage_parity_and_concede() {
    let cfg = SessionConfig::new(2026_1227, four_human_seats());
    let mut session = CommanderLiveSession::new(cfg).expect("4p session initializes");
    keep_all_hands(&mut session);

    let seat_ids = session.seat_ids();
    assert_eq!(seat_ids.len(), 4);

    // Collect every viewer's private hand and confirm zero hand cards leak to any other viewer.
    let mut private_hands = Vec::new();
    for &viewer in &seat_ids {
        let snap = session.snapshot_for(viewer).expect("snapshot succeeds");
        let hand_ids: BTreeSet<ObjectId> = snap.viewer_hand.iter().map(|c| c.object_id).collect();
        assert_eq!(hand_ids.len(), if viewer == PlayerId(1) { 8 } else { 7 });
        assert_eq!(
            snap.commander_damage_matrix.len(),
            snap.commander_damage_entries.len()
        );
        for entry in &snap.commander_damage_entries {
            let key = format!("{}:{}", entry.defender.0, entry.commander_object_id.0);
            assert_eq!(snap.commander_damage_matrix.get(&key), Some(&entry.damage));
        }
        private_hands.push((viewer, hand_ids));
    }

    for &(viewer, ref own_hand) in &private_hands {
        let snap = session.snapshot_for(viewer).expect("snapshot succeeds");
        let mut public_ids = BTreeSet::new();
        for seat_view in &snap.seats {
            for card in seat_view
                .battlefield
                .iter()
                .chain(seat_view.command_zone.iter())
                .chain(seat_view.graveyard.iter())
            {
                public_ids.insert(card.object_id);
            }
        }
        for card in snap.exile_zone.iter() {
            public_ids.insert(card.object_id);
        }
        for &(other, ref other_hand) in &private_hands {
            if other == viewer {
                continue;
            }
            assert!(
                own_hand.is_disjoint(other_hand),
                "viewer hands must never overlap"
            );
            assert!(
                public_ids.is_disjoint(other_hand),
                "opponent hand card leaked into public snapshot"
            );
        }
    }

    // Conceding removes legal actions for the conceded seat while surviving seats keep playing.
    let _ = session
        .submit_command(PlayerId(4), ClientCommand::Concede)
        .expect("concede succeeds");
    let conceded_snap = session
        .snapshot_for(PlayerId(4))
        .expect("conceded snapshot");
    assert!(conceded_snap.legal_actions.is_empty());
    assert_eq!(conceded_snap.session_phase, SessionPhase::ActiveGame);

    let survivor_snap = session
        .snapshot_for(PlayerId(1))
        .expect("survivor snapshot");
    assert!(!survivor_snap.legal_actions.is_empty());
    assert_eq!(survivor_snap.winner, None);

    // Passing priority repeatedly across surviving seats stays deterministic and bounded.
    for _ in 0..40 {
        let Some(prio) = session.priority_player() else {
            break;
        };
        let _ = session
            .submit_command(prio, ClientCommand::PassPriority)
            .expect("priority pass succeeds");
    }
    let post = session.snapshot_for(PlayerId(1)).expect("post snapshot");
    assert_eq!(
        post.commander_damage_matrix.len(),
        post.commander_damage_entries.len()
    );
    assert!(post.turn_number >= 1);
}

#[test]
fn extreme_counts_swarm_projection_and_safety_transition_conservation() {
    // Saturating stack revision and u32::MAX legal action counts hold priority cleanly.
    let mut coord = LivePriorityCoordinator {
        stack_revision: u64::MAX,
        ..LivePriorityCoordinator::new()
    };
    assert_eq!(coord.notify_stack_push(0), u64::MAX);
    let report = coord.resolve_apnap_priority_pass(0, [u32::MAX, 0, u32::MAX, 0]);
    assert_eq!(report.waiting_seat, Some(0));
    assert_eq!(report.hold_reason, Some(LiveHoldReason::HasLegalActions));
    let other_report = coord.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(other_report.waiting_seat, Some(1));
    assert_eq!(
        other_report.hold_reason,
        Some(LiveHoldReason::StackInterrupt)
    );

    // Extraction/Ante safety transition protects starter decks and permanent designs under u32::MAX.
    let initial = LiveSafetyTransitionState {
        starter_decks_intact: 4,
        permanent_designs_count: 12,
        banked_shards: u32::MAX - 5,
        pending_raid_shards: 100,
    };
    let success = settle_live_extraction_transition(initial, false);
    assert_eq!(success.starter_decks_intact, 4);
    assert_eq!(success.permanent_designs_count, 12);
    assert_eq!(success.banked_shards, u32::MAX);
    assert_eq!(success.pending_raid_shards, 0);

    let failed = settle_live_extraction_transition(initial, true);
    assert_eq!(failed.starter_decks_intact, 4);
    assert_eq!(failed.permanent_designs_count, 12);
    assert_eq!(failed.banked_shards, u32::MAX - 5);
    assert_eq!(failed.pending_raid_shards, 0);

    // Large 10,000-entry decklist projection redacts card names cleanly for non-host peers.
    let large_deck: Vec<String> = (0..10_000).map(|i| format!("TokenCopy_{i}")).collect();
    for is_owner in [false, true] {
        for is_host in [false, true] {
            for visible in [false, true] {
                let allowed = can_inspect_live_decklist(is_owner, is_host, visible);
                assert_eq!(allowed, is_owner || is_host || visible);
                let proj = project_live_decklist_view(
                    0,
                    is_owner.then_some(0).or(Some(1)),
                    is_host,
                    visible,
                    true,
                    &large_deck,
                );
                assert_eq!(proj.total_card_count, 10_000);
                assert!(proj.is_validated_legal);
                assert_eq!(proj.decklist_redacted, !allowed);
                assert_eq!(proj.visible_card_names.is_some(), allowed);
            }
        }
    }
}
