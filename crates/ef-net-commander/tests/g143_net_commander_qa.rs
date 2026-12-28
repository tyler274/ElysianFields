#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameEngine, ManaCost,
    ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
    ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, MAX_COMMANDER_WIRE_FRAME_BYTES, MAX_POD_SEATS,
    NetCommandError, RECONNECT_TOKEN_LEN, WireFrameBoundsError, WireSequenceTracker,
    check_wire_frame_pure, validate_wire_frame_pure, verify_reconnect_token,
    verify_snapshot_zero_cross_seat_leak,
};

fn build_server() -> AuthoritativeServerState {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine =
        GameEngine::new(FormatRules::Commander, seats.to_vec()).expect("4-player engine");
    for (idx, &seat) in seats.iter().enumerate() {
        let card = ObjectMetadata {
            object_id: ObjectId(500 + idx as u64),
            card_def_id: CardDefId::new(format!("g143_hand_{idx}")),
            name: format!("G143 Secret {idx}"),
            owner: seat,
            controller: seat,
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
            summoning_sickness: SummoningSickness::Ready,
            types: vec!["Creature".to_owned()],
            color_identity: ColorIdentity::EMPTY,
        };
        engine.register_card_in_zone(card, ZoneKind::Hand, Some(seat));
    }
    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, &seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 10, seat);
    }
    server
}

#[test]
fn unauthorized_unknown_seat_and_politics_vote_preserve_redacted_snapshots() {
    let mut server = build_server();

    assert_eq!(
        server.execute_client_command(
            999,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
        ),
        Err(NetCommandError::UnknownSeat(PlayerId(1)))
    );
    assert_eq!(
        server.execute_client_command(
            10,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(2) },
        ),
        Err(NetCommandError::UnauthorizedSeat {
            expected: PlayerId(1),
            got: PlayerId(2),
        })
    );

    let snap = server
        .execute_client_command(
            10,
            CommanderNetCommand::CastPoliticsVote {
                seat: PlayerId(1),
                option_index: 1,
            },
        )
        .expect("authorized vote succeeds");
    assert_eq!(server.politics_votes.get(&PlayerId(1)), Some(&1));
    assert!(verify_snapshot_zero_cross_seat_leak(&snap).is_ok());

    let public_state = server.build_public_table_state();
    assert_eq!(public_state.active_player_count, 4);
    assert_eq!(public_state.turn_number, 1);
    assert!(
        serde_json::to_string(&public_state)
            .expect("public json")
            .is_ascii()
    );
    assert!(serde_json::to_string(&snap).expect("snap json").is_ascii());
}

#[test]
fn wire_frame_tracker_enforces_byte_cap_and_constant_time_token_length() {
    assert!(!check_wire_frame_pure(0, 0, 1));
    assert!(check_wire_frame_pure(1, 0, 1));
    assert!(check_wire_frame_pure(MAX_COMMANDER_WIRE_FRAME_BYTES, 0, 1));
    assert!(!check_wire_frame_pure(
        MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
        0,
        1
    ));
    assert_eq!(
        validate_wire_frame_pure(0, 0, 1),
        Err(WireFrameBoundsError::EmptyFrame)
    );
    assert_eq!(
        validate_wire_frame_pure(MAX_COMMANDER_WIRE_FRAME_BYTES + 1, 0, 1),
        Err(WireFrameBoundsError::FrameTooLarge {
            len: MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
            max: MAX_COMMANDER_WIRE_FRAME_BYTES,
        })
    );

    let mut tracker = WireSequenceTracker::new();
    assert!(matches!(
        tracker.last_seq(MAX_POD_SEATS),
        Err(WireFrameBoundsError::InvalidSeatIndex { .. })
    ));
    assert!(tracker.validate_and_advance(0, 128, 1).is_ok());
    assert_eq!(
        tracker.validate_and_advance(0, 128, 1),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: 1,
            next_seq: 1,
        })
    );

    let expected = [0x5au8; RECONNECT_TOKEN_LEN];
    let mut flipped = expected;
    flipped[RECONNECT_TOKEN_LEN - 1] ^= 0x01;
    assert!(verify_reconnect_token(&expected, &expected).is_ok());
    assert_eq!(
        verify_reconnect_token(&expected, &flipped),
        Err(WireFrameBoundsError::TokenMismatch)
    );
    assert_eq!(
        verify_reconnect_token(&expected, &expected[..RECONNECT_TOKEN_LEN - 1]),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: RECONNECT_TOKEN_LEN - 1,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
}
