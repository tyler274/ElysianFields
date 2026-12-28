#![forbid(unsafe_code)]
//! G144.85 QA suite for `ef-net-commander`.
//!
//! Covers wire-frame byte caps, monotonic sequence tracking, cross-seat hand/library
//! fog-of-war verification, and constant-time reconnect token comparison.

use std::collections::BTreeSet;

use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameEngine, ManaCost,
    ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
    ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, MAX_COMMANDER_WIRE_FRAME_BYTES,
    RECONNECT_TOKEN_LEN, WireFrameBoundsError, WireSequenceTracker, constant_time_token_eq_pure,
    verify_reconnect_token, verify_snapshot_zero_cross_seat_leak,
};

fn build_pod() -> AuthoritativeServerState {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine =
        GameEngine::new(FormatRules::Commander, seats.to_vec()).expect("4-seat engine");
    for (idx, &seat) in seats.iter().enumerate() {
        let card = ObjectMetadata {
            object_id: ObjectId(900 + idx as u64),
            card_def_id: CardDefId::new(format!("g144_secret_{idx}")),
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
        engine.register_card_in_zone(card, ZoneKind::Hand, Some(seat));
    }
    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, &seat) in seats.iter().enumerate() {
        server.register_client(100 + idx as u64, seat);
    }
    server
}

#[test]
fn snapshot_verifier_detects_cross_seat_hand_and_library_leaks() {
    let mut server = build_pod();
    let mut snap = server
        .execute_client_command(
            100,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
        )
        .expect("authorized sync");
    assert!(verify_snapshot_zero_cross_seat_leak(&snap).is_ok());

    // Tamper opponent seat 2 hand to Public -> must report CrossSeatHandLeak.
    let opp = snap
        .mtg_view
        .players
        .iter_mut()
        .find(|p| p.player == PlayerId(2))
        .expect("opponent view");
    opp.hand = RedactedZoneView::Public(Vec::new());
    assert!(matches!(
        verify_snapshot_zero_cross_seat_leak(&snap),
        Err(WireFrameBoundsError::CrossSeatHandLeak {
            viewer: 1,
            leaked_seat: 2
        })
    ));

    // Tamper seat 1 library to Public -> must report LibraryLeak.
    let mut lib_snap = server.build_seat_snapshot(PlayerId(1));
    lib_snap.mtg_view.players[0].library = RedactedZoneView::Public(Vec::new());
    assert!(matches!(
        verify_snapshot_zero_cross_seat_leak(&lib_snap),
        Err(WireFrameBoundsError::LibraryLeak { .. })
    ));
}

#[test]
fn wire_sequence_and_reconnect_tokens_fail_closed() {
    let mut tracker = WireSequenceTracker::new();
    assert_eq!(
        tracker.validate_and_advance(0, 0, 1),
        Err(WireFrameBoundsError::EmptyFrame)
    );
    assert_eq!(
        tracker.validate_and_advance(0, MAX_COMMANDER_WIRE_FRAME_BYTES + 1, 1),
        Err(WireFrameBoundsError::FrameTooLarge {
            len: MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
            max: MAX_COMMANDER_WIRE_FRAME_BYTES,
        })
    );
    assert!(tracker.validate_and_advance(0, 64, 5).is_ok());
    assert_eq!(
        tracker.validate_and_advance(0, 64, 4),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: 5,
            next_seq: 4,
        })
    );

    let tok_a = [0xabu8; RECONNECT_TOKEN_LEN];
    let mut tok_b = tok_a;
    tok_b[0] ^= 0x80;
    assert!(constant_time_token_eq_pure(&tok_a, &tok_a));
    assert!(!constant_time_token_eq_pure(&tok_a, &tok_b));
    assert_eq!(
        verify_reconnect_token(&tok_a, &tok_b),
        Err(WireFrameBoundsError::TokenMismatch)
    );
    assert!(matches!(
        verify_reconnect_token(&tok_a[..8], &tok_a),
        Err(WireFrameBoundsError::InvalidTokenLength { .. })
    ));
}
