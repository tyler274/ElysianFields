//! Integration tests for `ef-multiplayer-pod-server`.

use ef_commander_lobby::{PowerBracket, RoomPhase, Rule0Agreement};
use ef_mtg_politics::{DealStatus, VoteStyle};
use ef_multiplayer_pod_server::{
    ClockConfig, ClockEvent, MultiplayerPodServerReport, PodAction, PodClock, PodConfig,
    PodDealTerms, PodDirectoryHost, PodServer, PodServerError, ReconnectRequest,
    TimeoutEliminationReason, derive_pod_resume_token, run_multiplayer_pod_server_showcase,
    run_multiplayer_pod_server_showcase_json,
};
use ef_net_session_sync::{DeltaOp, SeatZoneState};
use ef_net_transport::decode_frame;

fn make_zones(seat: usize, name: &str) -> SeatZoneState {
    let mut zones = SeatZoneState::new(seat, name);
    zones.command_zone = vec![format!("Commander_{seat}")];
    zones.hand = vec![
        format!("SecretHand_{seat}_A"),
        format!("SecretHand_{seat}_B"),
    ];
    zones.library = vec![
        format!("SecretLib_{seat}_Top"),
        format!("SecretLib_{seat}_Bot"),
    ];
    zones.exile_face_down = vec![format!("SecretExile_{seat}")];
    zones
}

fn fast_clock_config() -> ClockConfig {
    ClockConfig {
        chess_reserve_ms: 100_000,
        turn_priority_ms: 20_000,
        warning_threshold_ms: 10_000,
        increment_ms: 3_000,
        extension_bonus_ms: 10_000,
        initial_extensions: 0,
        max_timeout_strikes: 2,
    }
}

fn setup_started_pod(pod_id: &str, capacity: usize, grace_ms: u64) -> (PodServer, Vec<String>) {
    let mut cfg = PodConfig::new(pod_id, capacity).expect("valid capacity");
    cfg.reconnect_grace_ms = grace_ms;
    cfg.clock_config = fast_clock_config();
    cfg.initial_rule0 = Rule0Agreement {
        power_bracket: PowerBracket::Upgraded3,
        free_first_mulligan: true,
        allow_proxies: false,
        banned_cards_override: vec![],
        turn_timer_secs: 20,
        chess_clock_secs: 100,
    };

    let mut pod = PodServer::new(cfg).expect("pod created");
    let mut tokens = Vec::with_capacity(capacity);
    for seat in 0..capacity {
        let name = format!("Player_{seat}");
        let tok = pod
            .join_seat(
                seat,
                &name,
                format!("Deck_{seat}"),
                format!("Commander_{seat}"),
                make_zones(seat, &name),
            )
            .expect("join seat");
        tokens.push(tok);
    }
    for seat in 0..capacity {
        let _ = pod.vote_rule0(seat, true).expect("vote rule0");
    }
    let _ = pod.lock_rule0().expect("lock rule0");
    for seat in 0..capacity {
        pod.set_ready(seat, true).expect("set ready");
    }
    let _ = pod.start_match().expect("start match");
    (pod, tokens)
}

#[test]
fn rejects_invalid_pod_capacities() {
    for bad in [0usize, 1, 2, 3, 7, 10] {
        let err = PodConfig::new("bad-pod", bad).expect_err("must reject invalid capacity");
        assert!(matches!(
            err,
            PodServerError::InvalidSeatCount { count, min: 4, max: 6 } if count == bad
        ));
    }
}

#[test]
fn four_player_pod_lifecycle_and_rule0_lock() {
    let cfg = PodConfig::new("pod-lock-4p", 4).expect("cfg");
    let mut pod = PodServer::new(cfg).expect("pod");
    assert_eq!(pod.phase(), RoomPhase::Open);

    for seat in 0..4 {
        let _ = pod
            .join_seat(
                seat,
                format!("P{seat}"),
                format!("D{seat}"),
                format!("C{seat}"),
                make_zones(seat, &format!("P{seat}")),
            )
            .expect("join");
    }
    assert_eq!(pod.phase(), RoomPhase::Rule0Negotiation);
    assert!(!pod.has_rule0_consensus());

    // Cannot lock before unanimous vote.
    assert!(matches!(
        pod.lock_rule0(),
        Err(PodServerError::Rule0ConsensusRequired { .. })
    ));

    for seat in 0..3 {
        assert!(!pod.vote_rule0(seat, true).expect("vote"));
    }
    assert!(pod.vote_rule0(3, true).expect("final vote"));
    assert_eq!(pod.lock_rule0().expect("lock"), PowerBracket::Upgraded3);
    assert!(pod.is_rule0_locked());
    assert_eq!(pod.phase(), RoomPhase::ReadyCheck);

    // Mutations after lock fail closed.
    assert!(matches!(
        pod.propose_rule0(Rule0Agreement::default()),
        Err(PodServerError::Rule0Locked { .. })
    ));
    assert!(matches!(
        pod.vote_rule0(0, false),
        Err(PodServerError::Rule0Locked { .. })
    ));

    // Cannot start before everyone is ready.
    for seat in 0..3 {
        pod.set_ready(seat, true).expect("ready");
    }
    assert!(matches!(
        pod.start_match(),
        Err(PodServerError::NotAllSeatsReady { ref unready_seats }) if unready_seats == &[3]
    ));
    pod.set_ready(3, true).expect("ready seat 3");
    let _ = pod.start_match().expect("launch");
    assert_eq!(pod.phase(), RoomPhase::InMatch);
    assert!(pod.framed_packets_emitted() >= 4);
}

#[test]
fn six_player_pod_full_cycle_and_sequencing() {
    let (mut pod, _tokens) = setup_started_pod("pod-6p-seq", 6, 30_000);
    assert_eq!(pod.capacity(), 6);
    assert_eq!(pod.phase(), RoomPhase::InMatch);

    let mut prev_seq = pod.server_seq();
    for expected_seat in 0..6 {
        assert_eq!(pod.active_seat(), expected_seat);
        let res = pod
            .submit_action(expected_seat, PodAction::EndTurn)
            .expect("end turn");
        assert!(res.action_seq > prev_seq);
        prev_seq = res.action_seq;
    }
    assert_eq!(pod.active_seat(), 0);
    assert_eq!(pod.turn_number(), 2);
}

#[test]
fn clock_pause_resume_and_fischer_increment() {
    let cfg = ClockConfig {
        chess_reserve_ms: 60_000,
        turn_priority_ms: 15_000,
        warning_threshold_ms: 5_000,
        increment_ms: 4_000,
        extension_bonus_ms: 10_000,
        initial_extensions: 1,
        max_timeout_strikes: 2,
    };
    let mut clock = PodClock::new(&[0, 1, 2, 3], cfg).expect("clock");
    clock.pause();
    assert!(clock.is_paused());
    assert_eq!(
        clock.tick(0, 12_000).expect("paused tick"),
        ClockEvent::None
    );
    assert_eq!(clock.paused_total_ms(), 12_000);
    assert_eq!(
        clock.seat_state(0).expect("seat 0").chess_remaining_ms,
        60_000
    );

    clock.resume();
    let _ = clock.tick(0, 5_000).expect("active tick");
    assert_eq!(
        clock.seat_state(0).expect("seat 0").chess_remaining_ms,
        55_000
    );
    clock.on_action_completed(0).expect("increment");
    assert_eq!(
        clock.seat_state(0).expect("seat 0").chess_remaining_ms,
        59_000
    );
    assert_eq!(
        clock.seat_state(0).expect("seat 0").turn_remaining_ms,
        15_000
    );
}

#[test]
fn clock_warning_extension_autopass_and_overtime_elimination() {
    let cfg = ClockConfig {
        chess_reserve_ms: 100_000,
        turn_priority_ms: 20_000,
        warning_threshold_ms: 10_000,
        increment_ms: 0,
        extension_bonus_ms: 10_000,
        initial_extensions: 1,
        max_timeout_strikes: 2,
    };
    let mut clock = PodClock::new(&[0, 1], cfg).expect("clock");

    assert_eq!(
        clock.tick(0, 10_000).expect("warn"),
        ClockEvent::RopeWarning {
            seat: 0,
            remaining_ms: 10_000
        }
    );
    assert_eq!(
        clock.tick(0, 10_000).expect("extension"),
        ClockEvent::ExtensionConsumed {
            seat: 0,
            remaining_extensions: 0,
            refilled_turn_ms: 10_000
        }
    );
    assert_eq!(
        clock.tick(0, 10_000).expect("auto pass"),
        ClockEvent::AutoPassTimeout {
            seat: 0,
            timeout_strikes: 1,
            max_strikes: 2
        }
    );
    assert_eq!(
        clock.tick(0, 20_000).expect("eliminate"),
        ClockEvent::EliminatedOnTimeout {
            seat: 0,
            reason: TimeoutEliminationReason::OvertimeStrikesExceeded
        }
    );
    assert_eq!(clock.active_seats(), vec![1]);
}

#[test]
fn clock_chess_reserve_expiry_eliminates_seat() {
    let cfg = ClockConfig {
        chess_reserve_ms: 15_000,
        turn_priority_ms: 20_000,
        warning_threshold_ms: 5_000,
        increment_ms: 0,
        extension_bonus_ms: 10_000,
        initial_extensions: 2,
        max_timeout_strikes: 0,
    };
    let mut clock = PodClock::new(&[0, 1], cfg).expect("clock");
    assert_eq!(
        clock.tick(0, 15_000).expect("chess expiry"),
        ClockEvent::EliminatedOnTimeout {
            seat: 0,
            reason: TimeoutEliminationReason::ChessClockExpired
        }
    );
    assert!(clock.seat_state(0).expect("seat 0").eliminated);
}

#[test]
fn pod_timeout_autopass_advances_turn_and_second_strike_eliminates() {
    let (mut pod, _tokens) = setup_started_pod("pod-timeout-4p", 4, 30_000);
    let ev1 = pod.tick_clock(20_000).expect("strike 1");
    assert!(matches!(
        ev1.as_slice(),
        [ClockEvent::AutoPassTimeout {
            seat: 0,
            timeout_strikes: 1,
            max_strikes: 2
        }]
    ));
    assert_eq!(pod.active_seat(), 1);
    assert_eq!(pod.timeouts_auto_passed(), 1);

    // Cycle back to seat 0.
    for seat in 1..4 {
        let _ = pod
            .submit_action(seat, PodAction::EndTurn)
            .expect("end turn");
    }
    assert_eq!(pod.active_seat(), 0);
    let ev2 = pod.tick_clock(20_000).expect("strike 2");
    assert!(matches!(
        ev2.as_slice(),
        [ClockEvent::EliminatedOnTimeout {
            seat: 0,
            reason: TimeoutEliminationReason::OvertimeStrikesExceeded
        }]
    ));
    assert_eq!(pod.timeout_eliminations(), 1);
    assert_eq!(pod.active_seat(), 1);
    assert!(matches!(
        pod.submit_action(0, PodAction::EndTurn),
        Err(PodServerError::SeatEliminated { seat: 0 })
    ));
}

#[test]
fn last_seat_standing_transitions_pod_to_post_game() {
    let (mut pod, _tokens) = setup_started_pod("pod-last-seat", 4, 5_000);
    let _ = pod.disconnect_seat(1).expect("disc 1");
    let _ = pod.disconnect_seat(2).expect("disc 2");
    let _ = pod.disconnect_seat(3).expect("disc 3");
    let _ = pod.tick_clock(6_000).expect("expire 1,2,3");
    assert_eq!(pod.phase(), RoomPhase::PostGame);
    assert_eq!(pod.grace_expirations(), 3);
    assert_eq!(pod.summary().alive_count, 1);
}

#[test]
fn reconnect_within_grace_delivers_redacted_catchup_and_transport_frame() {
    let (mut pod, tokens) = setup_started_pod("pod-catchup-4p", 4, 30_000);
    let disc_seq = pod.disconnect_seat(2).expect("disconnect 2");
    let _ = pod
        .submit_action(
            0,
            PodAction::Delta {
                tick_advance: 4,
                ops: vec![
                    DeltaOp::DrawCard {
                        seat: 0,
                        card: "SecretLib_0_Top".to_owned(),
                    },
                    DeltaOp::AdjustLife { seat: 2, delta: -6 },
                ],
            },
        )
        .expect("delta while disconnected");
    let _ = pod.tick_clock(10_000).expect("inside grace");

    let catchup = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-catchup-4p".to_owned(),
            seat_index: 2,
            last_seen_seq: disc_seq,
            resume_token: tokens[2].clone(),
        })
        .expect("reconnect catchup");

    assert_eq!(catchup.sync_checksum, pod.sync_checksum());
    assert!(!catchup.missed_events.is_empty());
    assert!(catchup.sync_packet.exposes_card_name("SecretHand_2_A"));
    assert!(!catchup.sync_packet.exposes_card_name("SecretHand_0_A"));
    assert!(!catchup.sync_packet.exposes_card_name("SecretLib_0_Top"));
    assert!(!catchup.sync_packet.exposes_card_name("SecretExile_2"));

    let wire = catchup.framed_bytes.expect("4p transport frame");
    let decoded = decode_frame(&wire).expect("valid framed packet");
    assert_eq!(decoded.header.seq, catchup.sync_packet.envelope.seq);
    assert_eq!(pod.reconnects_succeeded(), 1);
}

#[test]
fn reconnect_after_grace_expiry_forfeits_and_rejects() {
    let (mut pod, tokens) = setup_started_pod("pod-grace-6p", 6, 8_000);
    let dseq = pod.disconnect_seat(4).expect("disconnect 4");
    let _ = pod.tick_clock(9_000).expect("advance past grace");

    let err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-grace-6p".to_owned(),
            seat_index: 4,
            last_seen_seq: dseq,
            resume_token: tokens[4].clone(),
        })
        .expect_err("must reject expired grace");
    assert!(matches!(
        err,
        PodServerError::ReconnectGraceExpired { seat: 4, .. }
    ));
    assert_eq!(pod.grace_expirations(), 1);
    assert_eq!(pod.reconnects_rejected(), 1);
}

#[test]
fn malformed_and_mismatched_tokens_rejected_fail_closed() {
    let (mut pod, tokens) = setup_started_pod("pod-tokens-4p", 4, 30_000);
    let dseq = pod.disconnect_seat(1).expect("disc 1");

    let bad_tokens = [
        "",
        "short",
        "0123456789ABCDEF", // uppercase rejected
        "0123456789abcdeg", // non-hex rejected
        "0123456789abcdef00",
        &tokens[0], // valid format, wrong seat token
    ];
    for bad in bad_tokens {
        let err = pod
            .reconnect_seat(&ReconnectRequest {
                pod_id: "pod-tokens-4p".to_owned(),
                seat_index: 1,
                last_seen_seq: dseq,
                resume_token: bad.to_owned(),
            })
            .expect_err("must reject malformed/wrong token");
        assert!(matches!(err, PodServerError::InvalidToken { seat: 1, .. }));
    }

    // Wrong pod id.
    let err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "other-pod".to_owned(),
            seat_index: 1,
            last_seen_seq: dseq,
            resume_token: tokens[1].clone(),
        })
        .expect_err("must reject wrong pod id");
    assert!(matches!(err, PodServerError::PodMismatch { .. }));

    // Claimed sequence ahead of server head.
    let err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-tokens-4p".to_owned(),
            seat_index: 1,
            last_seen_seq: pod.server_seq() + 99,
            resume_token: tokens[1].clone(),
        })
        .expect_err("must reject sequence ahead");
    assert!(matches!(err, PodServerError::SequenceAhead { seat: 1, .. }));
    assert_eq!(pod.reconnects_rejected(), bad_tokens.len() as u32 + 2);
}

#[test]
fn zero_hidden_info_leakage_across_all_4p_seats_and_spectator() {
    let (mut pod, tokens) = setup_started_pod("pod-redact-4p", 4, 30_000);
    pod.register_spectator("spec-public").expect("reg spec");

    for viewer in 0..4 {
        let view = pod.seat_view(viewer).expect("seat view");
        assert!(view.exposes_card_name(&format!("SecretHand_{viewer}_A")));
        for (owner, token) in tokens.iter().enumerate().take(4) {
            if owner != viewer {
                assert!(!view.exposes_card_name(&format!("SecretHand_{owner}_A")));
                assert!(!view.exposes_card_name(&format!("SecretHand_{owner}_B")));
            }
            assert!(!view.exposes_card_name(&format!("SecretLib_{owner}_Top")));
            assert!(!view.exposes_card_name(&format!("SecretLib_{owner}_Bot")));
            assert!(!view.exposes_card_name(&format!("SecretExile_{owner}")));
            assert!(!view.exposes_secret(token));
        }
    }

    let spec = pod.spectator_view("spec-public").expect("spec view");
    for (owner, token) in tokens.iter().enumerate().take(4) {
        assert!(!spec.exposes_card_name(&format!("SecretHand_{owner}_A")));
        assert!(!spec.exposes_card_name(&format!("SecretLib_{owner}_Top")));
        assert!(!spec.exposes_card_name(&format!("SecretExile_{owner}")));
        assert!(!spec.exposes_secret(token));
    }
}

#[test]
fn zero_hidden_info_leakage_across_all_6p_seats_and_spectator() {
    let (mut pod, tokens) = setup_started_pod("pod-redact-6p", 6, 30_000);
    pod.register_spectator("spec-6p").expect("reg spec");

    for viewer in 0..6 {
        let view = pod.seat_view(viewer).expect("seat view");
        assert!(view.exposes_card_name(&format!("SecretHand_{viewer}_A")));
        for (owner, token) in tokens.iter().enumerate().take(6) {
            if owner != viewer {
                assert!(!view.exposes_card_name(&format!("SecretHand_{owner}_A")));
            }
            assert!(!view.exposes_card_name(&format!("SecretLib_{owner}_Top")));
            assert!(!view.exposes_card_name(&format!("SecretExile_{owner}")));
            assert!(!view.exposes_secret(token));
        }
    }

    let spec = pod.spectator_view("spec-6p").expect("spec view");
    for (owner, token) in tokens.iter().enumerate().take(6) {
        assert!(!spec.exposes_card_name(&format!("SecretHand_{owner}_A")));
        assert!(!spec.exposes_secret(token));
    }
}

#[test]
fn unregistered_spectator_rejected() {
    let (mut pod, _tokens) = setup_started_pod("pod-spec-err", 4, 30_000);
    let err = pod
        .spectator_view("ghost-viewer")
        .expect_err("must reject unregistered spectator");
    assert!(matches!(err, PodServerError::SpectatorNotFound { .. }));
}

#[test]
fn politics_vote_tally_and_deal_lifecycle() {
    let (mut pod, _tokens) = setup_started_pod("pod-politics", 4, 30_000);
    pod.open_vote(ef_mtg_politics::VoteProposal {
        id: "council-vote".to_owned(),
        title: "Trial of the Council".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["Grace".to_owned(), "Condemnation".to_owned()],
    })
    .expect("open vote");

    let _ = pod
        .submit_action(
            0,
            PodAction::CastVote {
                proposal_id: "council-vote".to_owned(),
                option_index: 0,
                extra_votes: 1,
            },
        )
        .expect("vote 0");
    let _ = pod
        .submit_action(
            1,
            PodAction::CastVote {
                proposal_id: "council-vote".to_owned(),
                option_index: 1,
                extra_votes: 0,
            },
        )
        .expect("vote 1");
    assert!(matches!(
        pod.submit_action(
            0,
            PodAction::CastVote {
                proposal_id: "council-vote".to_owned(),
                option_index: 1,
                extra_votes: 0,
            },
        ),
        Err(PodServerError::VoteError(_))
    ));

    let _ = pod
        .submit_action(
            0,
            PodAction::ProposeDeal {
                counterparty: 2,
                terms: PodDealTerms::NoAttackUntilTurn { until_turn: 4 },
            },
        )
        .expect("propose deal");
    let _ = pod
        .submit_action(2, PodAction::AcceptDeal { deal_id: 1 })
        .expect("accept deal");
    let _ = pod
        .submit_action(
            2,
            PodAction::BreakDeal {
                deal_id: 1,
                note: "swung anyway".to_owned(),
            },
        )
        .expect("break deal");

    let view = pod.seat_view(0).expect("view");
    assert_eq!(view.active_votes[0].outcome.winners, vec![0]);
    assert_eq!(view.active_votes[0].outcome.counts, vec![2, 1]);
    assert_eq!(view.active_deals[0].status, DealStatus::Broken);
    assert_eq!(view.active_deals[0].breached_by, Some(2));
}

#[test]
fn interactive_duel_commander_step_bridged() {
    let (mut pod, _tokens) = setup_started_pod("pod-duel-bridge", 4, 30_000);
    let action_id = pod
        .duel_session()
        .expect("duel session active")
        .legal_actions()
        .into_iter()
        .next()
        .expect("at least one legal commander action")
        .action_id;

    let res = pod
        .submit_action(0, PodAction::InteractiveStep { action_id })
        .expect("step bridged duel");
    assert_eq!(res.acting_seat, 0);
    assert_eq!(pod.duel_session().expect("duel").replay_log().len(), 1);
}

#[test]
fn out_of_turn_and_disconnected_actions_rejected() {
    let (mut pod, _tokens) = setup_started_pod("pod-turn-guard", 4, 30_000);
    assert!(matches!(
        pod.submit_action(2, PodAction::EndTurn),
        Err(PodServerError::NotActiveSeat {
            expected: 0,
            got: 2
        })
    ));
    let _ = pod.disconnect_seat(0).expect("disconnect 0");
    assert!(matches!(
        pod.submit_action(0, PodAction::PassPriority),
        Err(PodServerError::SeatNotConnected { seat: 0 })
    ));
}

#[test]
fn directory_host_multi_pod_listing_and_audit_digest() {
    let mut host = PodDirectoryHost::new("host-alpha");
    let _ = host
        .create_pod(PodConfig::new("pod-b", 4).expect("cfg"))
        .expect("create b");
    let _ = host
        .create_pod(PodConfig::new("pod-a", 6).expect("cfg"))
        .expect("create a");

    assert!(matches!(
        host.create_pod(PodConfig::new("pod-a", 4).expect("cfg")),
        Err(PodServerError::DuplicatePodId { .. })
    ));
    assert!(matches!(
        host.pod("missing"),
        Err(PodServerError::PodNotFound { .. })
    ));

    let ids: Vec<String> = host.list_pods().into_iter().map(|s| s.pod_id).collect();
    assert_eq!(ids, vec!["pod-a".to_owned(), "pod-b".to_owned()]);
    let d1 = host.directory_audit_digest();
    let _ = host.remove_pod("pod-b").expect("remove b");
    let d2 = host.directory_audit_digest();
    assert_ne!(d1, d2);
    assert_eq!(host.pod_count(), 1);
}

#[test]
fn deterministic_replay_produces_identical_checksums_and_digests() {
    let (mut p1, t1) = setup_started_pod("pod-det", 4, 30_000);
    let (mut p2, t2) = setup_started_pod("pod-det", 4, 30_000);
    assert_eq!(t1, t2);
    assert_eq!(t1[0], derive_pod_resume_token("pod-det", 0, 2026_1226));

    for pod in [&mut p1, &mut p2] {
        let _ = pod
            .submit_action(
                0,
                PodAction::Delta {
                    tick_advance: 3,
                    ops: vec![DeltaOp::AdjustLife { seat: 3, delta: -5 }],
                },
            )
            .expect("delta");
        let _ = pod.tick_clock(4_000).expect("tick");
        let _ = pod.submit_action(0, PodAction::EndTurn).expect("end turn");
    }

    assert_eq!(p1.sync_checksum(), p2.sync_checksum());
    assert_eq!(p1.audit_digest(), p2.audit_digest());
    assert_eq!(p1.framed_bytes_emitted(), p2.framed_bytes_emitted());
}

#[test]
fn showcase_and_showcase_json_roundtrip_and_all_checks_pass() {
    let first = run_multiplayer_pod_server_showcase();
    let second = run_multiplayer_pod_server_showcase();
    assert_eq!(first, second);

    assert_eq!(first.pod_count, 2);
    assert_eq!(first.pod_4p_final_phase, RoomPhase::InMatch);
    assert_eq!(first.pod_6p_final_phase, RoomPhase::InMatch);
    assert!(first.pod_4p_framed_packets > 0);
    assert!(first.pod_4p_framed_bytes > 0);
    assert!(first.reconnect.catchup_verified);
    assert!(first.reconnect.grace_expiry_verified);
    assert!(first.reconnect.malformed_token_rejected);
    assert!(first.timeouts.auto_pass_verified);
    assert!(first.timeouts.elimination_verified);
    assert!(first.timeouts.pause_verified);
    assert!(first.security.zero_hidden_info_leaks);
    assert!(first.security.spectator_redaction_verified);
    assert!(first.security.politics_and_duel_bridged);

    let json = run_multiplayer_pod_server_showcase_json().expect("showcase json");
    let decoded: MultiplayerPodServerReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(decoded, first);
}
