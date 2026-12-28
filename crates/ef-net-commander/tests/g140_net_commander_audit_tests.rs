#![forbid(unsafe_code)]

//! Regression tests for G140.476 `ef-net-commander` audit hardening:
//! bounded server audit/error logs, cross-seat covert allegiance leak detection,
//! all-variant seat-spoofing rejection, and wire-frame/token boundary checks.

use ef_mtg_rules::{FormatRules, GameAction, GameEngine, PlayerId};
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, MAX_COMMAND_LOG_ENTRIES,
    MAX_COMMANDER_WIRE_FRAME_BYTES, MAX_ERROR_LOG_ENTRIES, MAX_POD_SEATS, NetCommandError,
    RECONNECT_TOKEN_LEN, WireFrameBoundsError, WireSequenceTracker, constant_time_token_eq_32_pure,
    constant_time_token_eq_pure, validate_wire_frame_pure, verify_reconnect_token,
    verify_snapshot_zero_cross_seat_leak,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET, PvPvERaidState, RaccoonAction,
    RedactedAllegianceView, SuspicionTier,
};

fn setup_server(with_pvpve: bool) -> AuthoritativeServerState {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let engine = match GameEngine::new(FormatRules::Commander, seats.to_vec()) {
        Ok(engine) => engine,
        Err(err) => panic!("failed to initialize 4-player commander engine: {err}"),
    };
    let pvpve = with_pvpve.then(|| {
        PvPvERaidState::new(
            BetrayalLobbyRule::PvPvEBetrayalEnabled {
                extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
                max_syndicate_size: 2,
            },
            seats,
            100,
            40,
        )
    });
    let mut server = AuthoritativeServerState::new(engine, pvpve);
    for (idx, seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, *seat);
    }
    server
}

#[test]
fn bounded_error_and_command_logs_drop_oldest_entries_at_cap() {
    let mut server = setup_server(false);

    let error_overflow = 25usize;
    let total_errors = MAX_ERROR_LOG_ENTRIES + error_overflow;
    for client_id in 0..total_errors {
        let err = server.execute_client_command(
            10_000 + client_id as u64,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
        );
        assert_eq!(err, Err(NetCommandError::UnknownSeat(PlayerId(1))));
    }
    assert_eq!(server.last_errors.len(), MAX_ERROR_LOG_ENTRIES);
    assert!(
        server.last_errors[0].starts_with(&format!("client {}:", 10_000 + error_overflow)),
        "oldest errors must be evicted first, got: {}",
        server.last_errors[0]
    );
    assert!(
        server.last_errors[MAX_ERROR_LOG_ENTRIES - 1]
            .starts_with(&format!("client {}:", 10_000 + total_errors - 1))
    );

    // Pre-oversized log also clamps cleanly back down to MAX_ERROR_LOG_ENTRIES.
    for i in 0..10 {
        server.last_errors.push(format!("manual-{i}"));
    }
    assert!(server.last_errors.len() > MAX_ERROR_LOG_ENTRIES);
    let _ = server.execute_client_command(
        99_999,
        CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
    );
    assert_eq!(server.last_errors.len(), MAX_ERROR_LOG_ENTRIES);
    assert!(
        server.last_errors[MAX_ERROR_LOG_ENTRIES - 1].starts_with("client 99999:"),
        "latest error must be retained after trimming"
    );

    let cmd_overflow = 10usize;
    let total_cmds = MAX_COMMAND_LOG_ENTRIES + cmd_overflow;
    for _ in 0..total_cmds {
        assert!(
            server
                .execute_client_command(
                    1,
                    CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
                )
                .is_ok()
        );
    }
    assert_eq!(server.command_log.len(), MAX_COMMAND_LOG_ENTRIES);
}

#[test]
fn fow_verifier_rejects_cross_seat_covert_allegiance_leak() {
    let mut server = setup_server(true);
    assert!(
        server
            .execute_client_command(
                2,
                CommanderNetCommand::SubmitPvPvEAction {
                    seat: PlayerId(2),
                    action: RaccoonAction::EnterCovertRaccoon,
                },
            )
            .is_ok()
    );
    assert!(
        server
            .execute_client_command(
                2,
                CommanderNetCommand::SubmitPvPvEAction {
                    seat: PlayerId(2),
                    action: RaccoonAction::SkimSharedLoot { amount: 15 },
                },
            )
            .is_ok()
    );

    // Legitimate self-view and loyalist-view snapshots both pass verification.
    let self_snap = server.build_seat_snapshot(PlayerId(2));
    assert!(verify_snapshot_zero_cross_seat_leak(&self_snap).is_ok());

    let mut tampered = server.build_seat_snapshot(PlayerId(1));
    assert!(verify_snapshot_zero_cross_seat_leak(&tampered).is_ok());

    // Tampering seat 2 into SelfCovertRaccoon inside seat 1's view must fail closed.
    if let Some(pvpve) = tampered.pvpve_view.as_mut() {
        let _ = pvpve.seats.insert(
            PlayerId(2),
            RedactedAllegianceView::SelfCovertRaccoon {
                suspicion: 42,
                suspicion_tier: SuspicionTier::from_suspicion(42),
                stolen_gold: 15,
                contraband_curios: vec!["stolen-shard".to_owned()],
            },
        );
    }
    let err = verify_snapshot_zero_cross_seat_leak(&tampered);
    assert_eq!(
        err,
        Err(WireFrameBoundsError::CrossSeatCovertLeak {
            viewer: 1,
            leaked_seat: 2,
        })
    );

    let encoded = match serde_json::to_string(&WireFrameBoundsError::CrossSeatCovertLeak {
        viewer: 1,
        leaked_seat: 2,
    }) {
        Ok(s) => s,
        Err(e) => panic!("serialize error: {e}"),
    };
    let decoded: WireFrameBoundsError = match serde_json::from_str(&encoded) {
        Ok(v) => v,
        Err(e) => panic!("deserialize error: {e}"),
    };
    assert_eq!(
        decoded,
        WireFrameBoundsError::CrossSeatCovertLeak {
            viewer: 1,
            leaked_seat: 2,
        }
    );
}

#[test]
fn all_command_variants_reject_cross_seat_spoofing_without_state_mutation() {
    let mut server = setup_server(true);
    let initial_public = server.build_public_table_state();
    let spoofed = [
        CommanderNetCommand::SubmitGameAction {
            seat: PlayerId(2),
            action: GameAction::PassPriority,
        },
        CommanderNetCommand::CastPoliticsVote {
            seat: PlayerId(3),
            option_index: 99,
        },
        CommanderNetCommand::SubmitPvPvEAction {
            seat: PlayerId(4),
            action: RaccoonAction::EnterCovertRaccoon,
        },
        CommanderNetCommand::RequestRedactedSync { seat: PlayerId(2) },
    ];

    for cmd in spoofed {
        let claimed = cmd.seat();
        assert_eq!(
            server.execute_client_command(1, cmd),
            Err(NetCommandError::UnauthorizedSeat {
                expected: PlayerId(1),
                got: claimed,
            })
        );
    }

    assert!(server.politics_votes.is_empty());
    assert!(server.command_log.is_empty());
    assert_eq!(server.last_errors.len(), 4);
    assert_eq!(server.build_public_table_state(), initial_public);
}

#[test]
fn wire_frame_and_token_edge_boundaries_fail_closed() {
    assert_eq!(
        validate_wire_frame_pure(1, 0, 0),
        Err(WireFrameBoundsError::NonMonotonicSequence {
            prev_seq: 0,
            next_seq: 0,
        })
    );
    assert!(validate_wire_frame_pure(MAX_COMMANDER_WIRE_FRAME_BYTES, 0, 1).is_ok());
    assert_eq!(
        validate_wire_frame_pure(MAX_COMMANDER_WIRE_FRAME_BYTES + 1, 0, 1),
        Err(WireFrameBoundsError::FrameTooLarge {
            len: MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
            max: MAX_COMMANDER_WIRE_FRAME_BYTES,
        })
    );

    let mut tracker = WireSequenceTracker::new();
    assert_eq!(
        tracker.validate_and_advance(usize::MAX, 16, 1),
        Err(WireFrameBoundsError::InvalidSeatIndex {
            seat_idx: usize::MAX,
            max_seats: MAX_POD_SEATS,
        })
    );
    assert_eq!(
        tracker.last_seq(usize::MAX),
        Err(WireFrameBoundsError::InvalidSeatIndex {
            seat_idx: usize::MAX,
            max_seats: MAX_POD_SEATS,
        })
    );

    let token = [0x3Cu8; RECONNECT_TOKEN_LEN];
    let mut flip_first = token;
    flip_first[0] ^= 0x80;
    let mut flip_last = token;
    flip_last[RECONNECT_TOKEN_LEN - 1] ^= 0x01;
    assert!(!constant_time_token_eq_32_pure(&token, &flip_first));
    assert!(!constant_time_token_eq_32_pure(&token, &flip_last));
    assert!(!constant_time_token_eq_pure(
        &token,
        &[0x3Cu8; RECONNECT_TOKEN_LEN - 1]
    ));
    assert!(!constant_time_token_eq_pure(
        &token,
        &[0x3Cu8; RECONNECT_TOKEN_LEN + 1]
    ));
    assert_eq!(
        verify_reconnect_token(&token, &[0x3Cu8; RECONNECT_TOKEN_LEN + 1]),
        Err(WireFrameBoundsError::InvalidTokenLength {
            len: RECONNECT_TOKEN_LEN + 1,
            expected: RECONNECT_TOKEN_LEN,
        })
    );
}
