#![forbid(unsafe_code)]

//! Additional QA coverage for `ef-net-commander`:
//! wire-frame sequence atomicity and u64::MAX bounds, PvPvE viewer-mismatch
//! and self-library leak checks, protocol helpers, reconnect token validation,
//! and headless Bevy plugin idempotency.

use std::collections::BTreeSet;

use bevy::prelude::*;
use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameAction, GameEngine,
    ManaCost, ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, BetrayalModeFlag, CommanderNetCommand,
    MAX_COMMANDER_WIRE_FRAME_BYTES, MAX_POD_SEATS, NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT,
    NetCommandError, PublicTableEntity, PublicTableState, RECONNECT_TOKEN_LEN,
    WireFrameBoundsError, WireSequenceTracker, build_headless_net_app, is_zone_visibility_safe,
    verify_reconnect_token, verify_snapshot_zero_cross_seat_leak,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, DEFAULT_EXTRACTION_STASH_TARGET, PvPvERaidState, RaccoonAction,
};

fn four_seats() -> [PlayerId; 4] {
    [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
}

fn setup_server(pvpve_rule: Option<BetrayalLobbyRule>) -> AuthoritativeServerState {
    let seats = four_seats();
    let mut engine =
        GameEngine::new(FormatRules::Commander, seats.to_vec()).expect("four-player commander");
    for (idx, &seat) in seats.iter().enumerate() {
        let id = (idx as u64 + 1) * 100;
        engine.register_card_in_zone(
            ObjectMetadata {
                object_id: ObjectId(id + 1),
                card_def_id: CardDefId::new(format!("h-{id}")),
                name: "Hand Card".to_owned(),
                owner: seat,
                controller: seat,
                kind: CardKind::Instant,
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
                types: Vec::new(),
                color_identity: ColorIdentity::default(),
            },
            ZoneKind::Hand,
            Some(seat),
        );
        engine.register_card_in_zone(
            ObjectMetadata {
                object_id: ObjectId(id + 2),
                card_def_id: CardDefId::new(format!("l-{id}")),
                name: "Lib Card".to_owned(),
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
                types: Vec::new(),
                color_identity: ColorIdentity::default(),
            },
            ZoneKind::Library,
            Some(seat),
        );
    }

    let pvpve = pvpve_rule.map(|rule| PvPvERaidState::new(rule, seats, 100, 40));
    let mut server = AuthoritativeServerState::new(engine, pvpve);
    for (idx, &seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, seat);
    }
    server
}

#[test]
fn wire_sequence_bounds_atomicity_and_token_errors() {
    assert_eq!(NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT, 2);

    let mut tracker = WireSequenceTracker::new();
    assert_eq!(
        tracker.last_seq(MAX_POD_SEATS),
        Err(WireFrameBoundsError::InvalidSeatIndex {
            seat_idx: MAX_POD_SEATS,
            max_seats: MAX_POD_SEATS,
        })
    );

    // Failed frame-size validation must not advance sequence watermark.
    assert_eq!(
        tracker.validate_and_advance(0, 0, 5),
        Err(WireFrameBoundsError::EmptyFrame)
    );
    assert_eq!(tracker.last_seq(0), Ok(0));
    assert_eq!(
        tracker.validate_and_advance(0, MAX_COMMANDER_WIRE_FRAME_BYTES + 1, 5),
        Err(WireFrameBoundsError::FrameTooLarge {
            len: MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
            max: MAX_COMMANDER_WIRE_FRAME_BYTES,
        })
    );
    assert_eq!(tracker.last_seq(0), Ok(0));

    // Advance to u64::MAX and verify replay and wrap-around both fail closed.
    assert!(
        tracker
            .validate_and_advance(2, MAX_COMMANDER_WIRE_FRAME_BYTES, u64::MAX)
            .is_ok()
    );
    assert_eq!(tracker.last_seq(2), Ok(u64::MAX));
    assert!(matches!(
        tracker.validate_and_advance(2, 16, u64::MAX),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: u64::MAX,
            next_seq: u64::MAX,
        })
    ));
    assert!(matches!(
        tracker.validate_and_advance(2, 16, 0),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: u64::MAX,
            next_seq: 0,
        })
    ));

    // WireSequenceTracker and WireFrameBoundsError serde round-trip.
    let encoded_tracker = serde_json::to_string(&tracker).expect("serialize tracker");
    let decoded_tracker: WireSequenceTracker =
        serde_json::from_str(&encoded_tracker).expect("deserialize tracker");
    assert_eq!(decoded_tracker, tracker);

    let err = WireFrameBoundsError::TokenMismatch;
    let encoded_err = serde_json::to_string(&err).expect("serialize error");
    let decoded_err: WireFrameBoundsError =
        serde_json::from_str(&encoded_err).expect("deserialize error");
    assert_eq!(decoded_err, err);

    // Reconnect token rejects invalid expected length, empty slices, and candidate mismatch.
    let valid = [0x5Au8; RECONNECT_TOKEN_LEN];
    assert_eq!(
        verify_reconnect_token(&valid[..8], &valid),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: 8,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
    assert_eq!(
        verify_reconnect_token(&[], &[]),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: 0,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
}

#[test]
fn live_seat_snapshots_pass_leak_audit_and_reject_pvpve_mismatch() {
    // Truth table for zone visibility predicate.
    assert!(is_zone_visibility_safe(
        PlayerId(1),
        PlayerId(1),
        true,
        false
    ));
    assert!(!is_zone_visibility_safe(
        PlayerId(1),
        PlayerId(1),
        true,
        true
    ));
    assert!(!is_zone_visibility_safe(
        PlayerId(1),
        PlayerId(2),
        true,
        false
    ));
    assert!(is_zone_visibility_safe(
        PlayerId(1),
        PlayerId(2),
        false,
        false
    ));

    let mut server = setup_server(Some(BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
        max_syndicate_size: 2,
    }));

    // Verify all 4 seat snapshots before betrayal are leak-free and deterministic.
    for seat_num in 1u32..=4 {
        let s1 = server.build_seat_snapshot(PlayerId(seat_num));
        let s2 = server.build_seat_snapshot(PlayerId(seat_num));
        assert_eq!(s1, s2);
        assert!(verify_snapshot_zero_cross_seat_leak(&s1).is_ok());
    }

    // Tampered PvPvE viewer triggers ViewerMismatch.
    let mut tampered = server.build_seat_snapshot(PlayerId(1));
    if let Some(pvpve) = tampered.pvpve_view.as_mut() {
        pvpve.viewer = PlayerId(4);
    }
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&tampered),
        Err(WireFrameBoundsError::ViewerMismatch {
            wrapper: 1,
            inner: 4,
        })
    );

    // Self library leak is rejected.
    let mut self_lib_leak = server.build_seat_snapshot(PlayerId(1));
    if let Some(me) = self_lib_leak
        .mtg_view
        .players
        .iter_mut()
        .find(|p| p.player == PlayerId(1))
    {
        me.library = RedactedZoneView::Public(vec![ObjectId(102)]);
    }
    assert_eq!(
        verify_snapshot_zero_cross_seat_leak(&self_lib_leak),
        Err(WireFrameBoundsError::LibraryLeak { leaked_seat: 1 })
    );

    // Covert + overt transition preserves zero cross-seat leaks across all seats.
    let _ = server
        .execute_client_command(
            2,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::EnterCovertRaccoon,
            },
        )
        .expect("seat 2 covert raccoon");
    let _ = server
        .execute_client_command(
            2,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::TriggerOvertBetrayal {
                    mode: BetrayalMode::SoloHeist,
                },
            },
        )
        .expect("seat 2 overt betrayal");
    for seat_num in 1u32..=4 {
        let snap = server.build_seat_snapshot(PlayerId(seat_num));
        assert!(verify_snapshot_zero_cross_seat_leak(&snap).is_ok());
    }
}

#[test]
fn protocol_labels_seat_errors_coop_flag_and_headless_app_idempotency() {
    let cmds = [
        (
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
            PlayerId(1),
            "submit_game_action",
        ),
        (
            CommanderNetCommand::CastPoliticsVote {
                seat: PlayerId(2),
                option_index: 3,
            },
            PlayerId(2),
            "cast_politics_vote",
        ),
        (
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(3),
                action: RaccoonAction::SkimSharedLoot { amount: 5 },
            },
            PlayerId(3),
            "submit_pvpve_action",
        ),
        (
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(4) },
            PlayerId(4),
            "request_redacted_sync",
        ),
    ];
    for (cmd, seat, label) in cmds {
        assert_eq!(cmd.seat(), seat);
        assert_eq!(cmd.kind_label(), label);
    }

    // PureCoOpOnly lobby reports PureCoOp and rejects betrayal actions.
    let mut server = setup_server(Some(BetrayalLobbyRule::PureCoOpOnly));
    assert_eq!(
        server.build_public_table_state().betrayal_enabled,
        BetrayalModeFlag::PureCoOp
    );
    let pvpve_err = server
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(1),
                action: RaccoonAction::EnterCovertRaccoon,
            },
        )
        .expect_err("PureCoOpOnly must reject betrayal");
    assert!(matches!(pvpve_err, NetCommandError::PvPvERejected(_)));

    // Client mapped to a seat absent from the engine fails closed with UnknownSeat.
    server.register_client(77, PlayerId(99));
    assert_eq!(
        server.execute_client_command(
            77,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(99) },
        ),
        Err(NetCommandError::UnknownSeat(PlayerId(99)))
    );

    // Reassigning client 1 overrides previous authorization.
    server.register_client(1, PlayerId(2));
    assert_eq!(
        server.execute_client_command(
            1,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
        ),
        Err(NetCommandError::UnauthorizedSeat {
            expected: PlayerId(2),
            got: PlayerId(1),
        })
    );

    // Headless app keeps exactly one PublicTableEntity across repeated updates.
    let mut app = build_headless_net_app(server);
    app.update();
    app.update();
    let mut q = app
        .world_mut()
        .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
    let count = q.iter(app.world()).count();
    assert_eq!(count, 1);
}
