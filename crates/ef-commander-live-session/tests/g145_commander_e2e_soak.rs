//! G145 4-player Commander end-to-end soak, hidden-zone fog-of-war, auto-pass
//! priority rotation, and 1,000+ token battlefield stress tests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, LiveAutoPassMode, LiveHoldReason, LivePassReason,
    LivePriorityCoordinator, LivePriorityOutcome, SeatConfig, SeatRole, SessionConfig,
    SessionPhase,
};
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, ManaCost, ObjectId, ObjectMetadata,
    PlayerId, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};

fn four_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "SeatOne".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "SeatTwo".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "SeatThree".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "SeatFour".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn keep_opening_hands(session: &mut CommanderLiveSession) {
    for seat in session.seat_ids() {
        session
            .submit_command(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("opening keep succeeds");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
}

fn assert_zero_cross_seat_hand_leaks(session: &CommanderLiveSession) {
    let seats = session.seat_ids();
    let mut hands: Vec<(PlayerId, BTreeSet<ObjectId>)> = Vec::with_capacity(seats.len());
    for &seat in &seats {
        let snap = session.snapshot_for(seat).expect("seat snapshot");
        let hand_ids: BTreeSet<ObjectId> = snap.viewer_hand.iter().map(|c| c.object_id).collect();
        hands.push((seat, hand_ids));
    }

    for &(viewer, ref _viewer_hand) in &hands {
        let snap = session.snapshot_for(viewer).expect("viewer snapshot");
        let mut exposed_public: BTreeSet<ObjectId> = BTreeSet::new();
        for p in &snap.seats {
            for c in &p.battlefield {
                let _ = exposed_public.insert(c.object_id);
            }
            for c in &p.graveyard {
                let _ = exposed_public.insert(c.object_id);
            }
            for c in &p.command_zone {
                let _ = exposed_public.insert(c.object_id);
            }
        }
        for c in &snap.exile_zone {
            let _ = exposed_public.insert(c.object_id);
        }

        for &(other, ref other_hand) in &hands {
            if other == viewer {
                continue;
            }
            for oid in other_hand {
                assert!(
                    !snap.viewer_hand.iter().any(|c| c.object_id == *oid),
                    "seat {viewer:?} leaked hand card {oid:?} from {other:?}"
                );
                assert!(
                    !exposed_public.contains(oid),
                    "public zone leaked hand card {oid:?} from {other:?}"
                );
                assert!(
                    !snap.legal_actions.iter().any(|a| a.object_id == Some(*oid)),
                    "legal_actions for {viewer:?} leaked {oid:?} from {other:?}"
                );
            }
        }
    }
}

fn spawn_token_army(session: &mut CommanderLiveSession, count: usize) -> Vec<ObjectId> {
    let seats = session.seat_ids();
    let mut created = Vec::with_capacity(count);
    let base_id = 9_000_000_u64;
    let engine = session.engine_mut();
    for i in 0..count {
        let owner = seats[i % seats.len()];
        let oid = ObjectId(base_id + i as u64);
        let meta = ObjectMetadata {
            object_id: oid,
            card_def_id: CardDefId("token_soldier_1_1".to_owned()),
            name: "Soldier Token".to_owned(),
            owner,
            controller: owner,
            kind: CardKind::Creature,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: Vec::new(),
            power_toughness: Some((1, 1)),
            keywords: BTreeSet::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            abilities: Vec::new(),
            summoning_sickness: SummoningSickness::Sick,
            types: vec![
                "Token".to_owned(),
                "Creature".to_owned(),
                "Soldier".to_owned(),
            ],
            color_identity: ColorIdentity::EMPTY,
        };
        engine.register_card_in_zone(meta, ZoneKind::Battlefield, None);
        created.push(oid);
    }
    created
}

fn run_multiturn_pass_soak(seed: u64, steps: usize) -> (u64, u32) {
    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, four_seats()))
        .expect("4p session initializes");
    keep_opening_hands(&mut session);

    for step in 0..steps {
        let Some(prio) = session.priority_player() else {
            break;
        };
        if step % 12 == 0 {
            assert_zero_cross_seat_hand_leaks(&session);
        }
        let _ = session
            .submit_command(prio, ClientCommand::PassPriority)
            .expect("priority pass succeeds");
    }
    assert_zero_cross_seat_hand_leaks(&session);
    (session.replay_digest(), session.turn_number())
}

#[test]
fn four_player_multiturn_soak_enforces_fow_and_deterministic_replay_digest() {
    let (digest_a, turn_a) = run_multiturn_pass_soak(145_000_001, 96);
    let (digest_b, turn_b) = run_multiturn_pass_soak(145_000_001, 96);
    assert_eq!(digest_a, digest_b);
    assert_eq!(turn_a, turn_b);
    assert!(turn_a >= 2, "expected soak to advance past turn 1");
    assert_ne!(digest_a, 0);
}

#[test]
fn four_player_autopass_skips_idle_seats_while_holding_responders() {
    let mut coord = LivePriorityCoordinator::new();
    assert!(coord.set_mode(0, LiveAutoPassMode::SmartAutoPassNoLegalMoves));
    assert!(coord.set_mode(1, LiveAutoPassMode::YieldUntilEndOfTurn));
    assert!(coord.set_mode(2, LiveAutoPassMode::SmartAutoPassNoLegalMoves));
    assert!(coord.set_mode(3, LiveAutoPassMode::HoldFullControl));

    // Seats 0, 1, 2 have no valid moves; seat 3 holds priority via HoldFullControl.
    let report = coord.resolve_apnap_priority_pass(0, [0, 0, 0, 0]);
    assert_eq!(report.waiting_seat, Some(3));
    assert_eq!(report.hold_reason, Some(LiveHoldReason::HoldFullControl));
    assert_eq!(
        report.decisions[0],
        LivePriorityOutcome::AutoPass {
            seat_id: 0,
            reason: LivePassReason::NoLegalActions,
        }
    );
    assert_eq!(
        report.decisions[1],
        LivePriorityOutcome::AutoPass {
            seat_id: 1,
            reason: LivePassReason::YieldedUntilEndOfTurn,
        }
    );

    // Opponent casting a spell onto the stack interrupts yielding seat 1 cleanly.
    let _rev = coord.notify_stack_push(0);
    let interrupt = coord.resolve_apnap_priority_pass(0, [0, 0, 1, 0]);
    assert_eq!(interrupt.waiting_seat, Some(1));
    assert_eq!(interrupt.hold_reason, Some(LiveHoldReason::StackInterrupt));
}

#[test]
fn high_token_count_board_1024_tokens_remains_bounded_isolated_and_deterministic() {
    const TOKEN_COUNT: usize = 1_024;

    let run_once = || {
        let mut session = CommanderLiveSession::new(SessionConfig::new(145_001_024, four_seats()))
            .expect("4p token session");
        keep_opening_hands(&mut session);
        let tokens = spawn_token_army(&mut session, TOKEN_COUNT);
        assert_eq!(tokens.len(), TOKEN_COUNT);

        // Verify exact battlefield token distribution across all 4 seats.
        let snap = session.snapshot_for(PlayerId(1)).expect("seat 1 snapshot");
        let total_battlefield: usize = snap.seats.iter().map(|s| s.battlefield.len()).sum();
        assert_eq!(total_battlefield, TOKEN_COUNT);
        for seat_view in &snap.seats {
            assert_eq!(seat_view.battlefield.len(), TOKEN_COUNT / 4);
        }

        // Strict hidden-info separation holds even with 1,024 tokens on the battlefield.
        assert_zero_cross_seat_hand_leaks(&session);

        // Advance through multiple priority passes without panics or overflows.
        for _ in 0..24 {
            let Some(prio) = session.priority_player() else {
                break;
            };
            let _ = session
                .submit_command(prio, ClientCommand::PassPriority)
                .expect("pass with 1024 tokens");
        }
        (session.replay_digest(), session.turn_number())
    };

    let (d1, t1) = run_once();
    let (d2, t2) = run_once();
    assert_eq!(d1, d2);
    assert_eq!(t1, t2);
    assert_ne!(d1, 0);
}
