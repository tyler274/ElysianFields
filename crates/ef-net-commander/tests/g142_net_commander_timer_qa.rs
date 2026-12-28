//! G142.33 QA regression tests for `ef-net-commander` covering:
//! - 4-player Commander priority holding, APNAP pass rotation, public table state
//!   transitions, and pure co-op PvPvE rejection.
//! - Per-seat monotonic `WireSequenceTracker` replay/rollback/max-u64 bounds and
//!   constant-time 32-byte reconnect token checks.
//! - Reconnect/resync snapshot determinism and tampered cross-seat/library/viewer
//!   leak rejection.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_politics::{RedactedPlayerView, RedactedZoneView};
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameAction, GameEngine,
    ManaCost, ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, BetrayalModeFlag, CommanderNetCommand, NetCommandError,
    RECONNECT_TOKEN_LEN, WireFrameBoundsError, WireSequenceTracker, verify_reconnect_token,
    verify_snapshot_zero_cross_seat_leak,
};
use ef_roguelike_pvpve::RaccoonAction;

fn setup_four_player_server() -> AuthoritativeServerState {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine =
        GameEngine::new(FormatRules::Commander, seats.to_vec()).expect("4-player engine");
    for (idx, &seat) in seats.iter().enumerate() {
        let hand_card = ObjectMetadata {
            object_id: ObjectId(100 + idx as u64),
            card_def_id: CardDefId::new(format!("secret_hand_{idx}")),
            name: format!("Secret Hand {idx}"),
            owner: seat,
            controller: seat,
            kind: CardKind::Creature,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: Vec::new(),
            power_toughness: Some((2, 2)),
            keywords: BTreeSet::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            abilities: Vec::new(),
            summoning_sickness: SummoningSickness::Ready,
            types: vec!["Creature".to_owned()],
            color_identity: ColorIdentity::EMPTY,
        };
        engine.register_card_in_zone(hand_card, ZoneKind::Hand, Some(seat));

        let lib_card = ObjectMetadata {
            object_id: ObjectId(200 + idx as u64),
            card_def_id: CardDefId::new(format!("secret_lib_{idx}")),
            name: format!("Secret Lib {idx}"),
            owner: seat,
            controller: seat,
            kind: CardKind::Land,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: Vec::new(),
            power_toughness: None,
            keywords: BTreeSet::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            abilities: Vec::new(),
            summoning_sickness: SummoningSickness::Ready,
            types: vec!["Land".to_owned()],
            color_identity: ColorIdentity::EMPTY,
        };
        engine.register_card_in_zone(lib_card, ZoneKind::Library, Some(seat));
    }
    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, &seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, seat);
    }
    server
}

#[test]
fn four_player_priority_rotation_and_pure_coop_gate_hold_strictly() {
    let mut server = setup_four_player_server();
    let initial = server.build_public_table_state();
    assert_eq!(initial.active_player_count, 4);
    assert_eq!(initial.betrayal_enabled, BetrayalModeFlag::PureCoOp);
    assert_eq!(initial.priority_player, PlayerId(1));

    // PvPvE betrayal action rejected on PureCoOp table.
    let err = server.execute_client_command(
        1,
        CommanderNetCommand::SubmitPvPvEAction {
            seat: PlayerId(1),
            action: RaccoonAction::EnterCovertRaccoon,
        },
    );
    assert_eq!(err, Err(NetCommandError::PvPvENotActive));

    // Non-priority holder cannot pass priority.
    let out_of_turn = server.execute_client_command(
        2,
        CommanderNetCommand::SubmitGameAction {
            seat: PlayerId(2),
            action: GameAction::PassPriority,
        },
    );
    assert!(matches!(
        out_of_turn,
        Err(NetCommandError::RulesRejected(_))
    ));

    // Legal pass rotates strictly across the 4 seats without skipping anyone.
    for client_id in 1..=4u64 {
        let holder = server.build_public_table_state().priority_player;
        assert_eq!(holder, PlayerId(client_id as u32));
        let snap = server
            .execute_client_command(
                client_id,
                CommanderNetCommand::SubmitGameAction {
                    seat: holder,
                    action: GameAction::PassPriority,
                },
            )
            .expect("priority holder pass succeeds");
        assert_eq!(snap.viewer, holder);
        assert!(verify_snapshot_zero_cross_seat_leak(&snap).is_ok());
    }
    assert_eq!(server.command_log.len(), 4);
}

#[test]
fn wire_sequence_tracker_and_reconnect_token_enforce_exact_bounds() {
    let mut tracker = WireSequenceTracker::new();
    assert_eq!(tracker.last_seq(0), Ok(0));
    assert!(tracker.validate_and_advance(0, 64, 1).is_ok());
    assert!(tracker.validate_and_advance(1, 64, 10).is_ok());
    assert_eq!(tracker.last_seq(0), Ok(1));
    assert_eq!(tracker.last_seq(1), Ok(10));

    // Replay (==) and rollback (<) rejected without mutating watermark.
    assert_eq!(
        tracker.validate_and_advance(1, 64, 10),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: 10,
            next_seq: 10,
        })
    );
    assert_eq!(
        tracker.validate_and_advance(1, 64, 9),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: 10,
            next_seq: 9,
        })
    );
    assert_eq!(tracker.last_seq(1), Ok(10));

    // u64::MAX succeeds once and blocks any subsequent frame.
    assert!(tracker.validate_and_advance(2, 16, u64::MAX).is_ok());
    assert_eq!(
        tracker.validate_and_advance(2, 16, u64::MAX),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: u64::MAX,
            next_seq: u64::MAX,
        })
    );

    // Empty frame rejected without advancing seat 3.
    assert_eq!(
        tracker.validate_and_advance(3, 0, 1),
        Err(WireFrameBoundsError::EmptyFrame)
    );
    assert_eq!(tracker.last_seq(3), Ok(0));

    // Reconnect token: exact 32-byte match passes, wrong expected length fails closed.
    let expected = [0xA5u8; RECONNECT_TOKEN_LEN];
    let candidate = [0xA5u8; RECONNECT_TOKEN_LEN];
    assert!(verify_reconnect_token(&expected, &candidate).is_ok());
    assert_eq!(
        verify_reconnect_token(&[0xA5u8; RECONNECT_TOKEN_LEN - 1], &candidate),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: RECONNECT_TOKEN_LEN - 1,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
    let mut bad = expected;
    bad[16] ^= 0x04;
    assert_eq!(
        verify_reconnect_token(&expected, &bad),
        Err(WireFrameBoundsError::TokenMismatch)
    );
}

#[test]
fn reconnect_sync_is_deterministic_and_zero_leak_for_every_seat() {
    let mut server = setup_four_player_server();
    for client_id in 1..=4u64 {
        let seat = PlayerId(client_id as u32);
        let snap_a = server
            .execute_client_command(client_id, CommanderNetCommand::RequestRedactedSync { seat })
            .expect("resync a");
        let snap_b = server
            .execute_client_command(client_id, CommanderNetCommand::RequestRedactedSync { seat })
            .expect("resync b");
        let json_a = serde_json::to_string(&snap_a).expect("serialize snap a");
        let json_b = serde_json::to_string(&snap_b).expect("serialize snap b");
        assert_eq!(json_a, json_b);
        assert!(verify_snapshot_zero_cross_seat_leak(&snap_a).is_ok());

        for player_view in &snap_a.mtg_view.players {
            assert!(matches!(
                player_view.library,
                RedactedZoneView::HiddenCount { .. }
            ));
            if player_view.player == seat {
                assert!(matches!(player_view.hand, RedactedZoneView::Public(_)));
            } else {
                assert!(matches!(
                    player_view.hand,
                    RedactedZoneView::HiddenCount { .. }
                ));
            }
        }
    }
}

#[test]
fn tampered_snapshot_rejects_viewer_mismatch_hand_leak_and_library_leak() {
    let server = setup_four_player_server();
    let base = server.build_seat_snapshot(PlayerId(1));

    // Wrapper/inner viewer mismatch.
    let mut viewer_tamper = base.clone();
    viewer_tamper.viewer = PlayerId(2);
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&viewer_tamper),
        Err(WireFrameBoundsError::ViewerMismatch {
            wrapper: 2,
            inner: 1,
        })
    );

    // Opponent hand leaked as Public.
    let mut hand_tamper = base.clone();
    if let Some(p2) = hand_tamper
        .mtg_view
        .players
        .iter_mut()
        .find(|p: &&mut RedactedPlayerView| p.player == PlayerId(2))
    {
        p2.hand = RedactedZoneView::Public(vec![ObjectId(101)]);
    }
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&hand_tamper),
        Err(WireFrameBoundsError::CrossSeatHandLeak {
            viewer: 1,
            leaked_seat: 2,
        })
    );

    // Viewer's own library leaked as Public (must stay HiddenCount).
    let mut lib_tamper = base;
    if let Some(p1) = lib_tamper
        .mtg_view
        .players
        .iter_mut()
        .find(|p: &&mut RedactedPlayerView| p.player == PlayerId(1))
    {
        p1.library = RedactedZoneView::Public(vec![ObjectId(200)]);
    }
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&lib_tamper),
        Err(WireFrameBoundsError::LibraryLeak { leaked_seat: 1 })
    );
}
