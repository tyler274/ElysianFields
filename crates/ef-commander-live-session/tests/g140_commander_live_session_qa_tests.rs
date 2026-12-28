//! Integration QA tests for `ef-commander-live-session` covering 4-seat session
//! transitions, strict hand redaction, APNAP priority / auto-pass stack interrupts,
//! turn/phase bounds, and deterministic replay digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_live_session::{
    CommanderLiveSession, DeckId, LIVE_POD_SEAT_COUNT, LiveAutoPassMode, LiveHoldReason,
    LivePriorityCoordinator, LiveSafetyTransitionState, MAX_SEATS, MIN_SEATS, OPENING_HAND_SIZE,
    SeatConfig, SeatRole, SessionConfig, SessionPhase, can_inspect_live_decklist,
    project_live_decklist_view, run_commander_live_session_showcase,
    run_commander_live_session_showcase_json, settle_live_extraction_transition,
};
use ef_mtg_rules::{PlayerId, ZoneKind};

fn four_bot_config(seed: u64) -> SessionConfig {
    SessionConfig::new(
        seed,
        vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Astral Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "Belobog Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Xianzhou Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: "Penacony Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ],
    )
}

#[test]
fn four_seat_session_transitions_redaction_and_invalid_seat_bounds() {
    assert_eq!(MIN_SEATS, 2);
    assert_eq!(MAX_SEATS, 4);
    assert_eq!(LIVE_POD_SEAT_COUNT, 4);

    // Reject single-seat and five-seat configs fail-closed.
    let one_seat = SessionConfig::new(
        1,
        vec![SeatConfig {
            seat: PlayerId(1),
            display_name: "Solo".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        }],
    );
    assert!(CommanderLiveSession::new(one_seat).is_err());

    let mut five_seats = four_bot_config(1).seats;
    five_seats.push(SeatConfig {
        seat: PlayerId(5),
        display_name: "Extra".to_owned(),
        role: SeatRole::Bot,
        deck: DeckId::AstralExpress,
    });
    assert!(CommanderLiveSession::new(SessionConfig::new(1, five_seats)).is_err());

    // Valid 4-seat session starts in opening hand and isolates opponent hands strictly.
    let mut session = CommanderLiveSession::new(four_bot_config(0x51A7_0001)).expect("4p session");
    assert_eq!(session.seat_ids().len(), 4);
    assert!(session.snapshot_for(PlayerId(99)).is_err());

    for viewer in session.seat_ids() {
        let snap = session.snapshot_for(viewer).expect("viewer snapshot");
        assert_eq!(snap.viewer, viewer);
        assert_eq!(snap.viewer_hand.len(), OPENING_HAND_SIZE);
        let opp_hand_ids: BTreeSet<_> = session
            .engine()
            .state
            .game
            .zones
            .values()
            .filter(|z| z.kind() == ZoneKind::Hand && z.owner() != Some(viewer))
            .flat_map(|z| z.objects().iter().copied())
            .collect();
        assert!(
            snap.viewer_hand
                .iter()
                .all(|c| !opp_hand_ids.contains(&c.object_id))
        );
    }

    let steps = session.run_bots_until_human_or_end(200).expect("bot steps");
    assert!(steps > 0);
    assert!(session.turn_number() >= 1);
    assert!(session.seat_ids().contains(&session.active_player()));
}

#[test]
fn live_priority_autopass_stack_interrupt_and_privacy_bounds() {
    let mut coord = LivePriorityCoordinator::new();
    assert!(!coord.set_mode(
        u8::try_from(LIVE_POD_SEAT_COUNT).expect("fits in u8"),
        LiveAutoPassMode::HoldFullControl
    ));

    let quiet = coord.resolve_apnap_priority_pass(0, [0, 0, 0, 0]);
    assert_eq!(quiet.waiting_seat, None);
    assert_eq!(quiet.decisions.len(), LIVE_POD_SEAT_COUNT);
    assert_eq!(quiet.digest_hex.len(), 16);

    assert!(coord.set_mode(2, LiveAutoPassMode::YieldUntilEndOfTurn));
    let yielded = coord.resolve_apnap_priority_pass(2, [0, 0, 3, 0]);
    assert_eq!(yielded.waiting_seat, None);

    assert_eq!(coord.notify_stack_push(0), 1);
    let interrupted = coord.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(interrupted.waiting_seat, Some(1));
    assert_eq!(
        interrupted.hold_reason,
        Some(LiveHoldReason::StackInterrupt)
    );

    // Closed decklist privacy blocks non-owner non-host viewers; open/owner/host allow.
    assert!(!can_inspect_live_decklist(false, false, false));
    assert!(can_inspect_live_decklist(true, false, false));
    assert!(can_inspect_live_decklist(false, true, false));
    assert!(can_inspect_live_decklist(false, false, true));

    let deck = vec!["Command Tower".to_owned(), "Arcane Signet".to_owned()];
    let redacted = project_live_decklist_view(0, Some(1), false, false, true, &deck);
    assert!(redacted.decklist_redacted);
    assert!(redacted.visible_card_names.is_none());

    // Extraction transitions preserve starter decks and permanent designs.
    let base = LiveSafetyTransitionState {
        starter_decks_intact: 4,
        permanent_designs_count: 7,
        banked_shards: 100,
        pending_raid_shards: 25,
    };
    let failed = settle_live_extraction_transition(base, true);
    assert_eq!(failed.starter_decks_intact, 4);
    assert_eq!(failed.permanent_designs_count, 7);
    assert_eq!(failed.banked_shards, 100);
    assert_eq!(failed.pending_raid_shards, 0);
}

#[test]
fn turn_phase_bounds_and_replay_digest_determinism() {
    let mut a = CommanderLiveSession::new(four_bot_config(0xDEAD_BEEF)).expect("session a");
    let mut b = CommanderLiveSession::new(four_bot_config(0xDEAD_BEEF)).expect("session b");
    let mut c = CommanderLiveSession::new(four_bot_config(0xCAFE_F00D)).expect("session c");

    let steps_a = a.run_bots_until_human_or_end(150).expect("run a");
    let steps_b = b.run_bots_until_human_or_end(150).expect("run b");
    let _ = c.run_bots_until_human_or_end(150).expect("run c");

    assert_eq!(steps_a, steps_b);
    assert_eq!(a.turn_number(), b.turn_number());
    assert_eq!(a.phase(), b.phase());
    assert_eq!(a.replay_digest(), b.replay_digest());
    assert_ne!(a.replay_digest(), c.replay_digest());

    let showcase_a = run_commander_live_session_showcase();
    let showcase_b = run_commander_live_session_showcase();
    assert_eq!(showcase_a, showcase_b);
    assert_eq!(showcase_a.decks_validated, 4);
    assert!(showcase_a.redaction_verified);
    assert!(matches!(
        showcase_a.session_phase,
        SessionPhase::Mulligan | SessionPhase::ActiveGame | SessionPhase::GameOver { .. }
    ));
    assert!(run_commander_live_session_showcase_json().is_ascii());
}
