//! Integration tests for `ef-commander-lobby`.

use ef_commander_lobby::{
    CommanderRoom, DEFAULT_EMOTE_COOLDOWN_MS, DEFAULT_SPECTATOR_DELAY_TICKS, EmoteError, EmoteId,
    EmoteWheel, LobbyError, MAX_COMMANDER_SEATS, PowerBracket, ReconnectError, ReconnectTicket,
    ResumeTokenStore, RoomEvent, RoomPhase, RopeTimerState, Rule0Agreement, SeatZoneSnapshot,
    SpectatorFeed, TimerEvent, build_reconnect_catchup, redact_for_viewer,
    simulate_commander_lobby_session,
};
use ef_match_controller::MatchPhase;
use ef_mtg_rules::{PlayerId, ZoneKind};

fn sample_full_seats() -> Vec<SeatZoneSnapshot> {
    vec![
        SeatZoneSnapshot {
            player_id: PlayerId(1),
            battlefield: vec!["Sol Ring".to_owned(), "Command Tower".to_owned()],
            graveyard: vec!["Opt".to_owned()],
            exile_face_up: vec!["Swords to Plowshares".to_owned()],
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            stack: vec!["Lightning Bolt".to_owned()],
            hand: vec!["P1_SECRET_HAND_ALPHA".to_owned(), "Counterspell".to_owned()],
            library_order: vec![
                "P1_SECRET_LIB_TOP".to_owned(),
                "P1_SECRET_LIB_NEXT".to_owned(),
            ],
            exile_face_down: vec!["P1_SECRET_EXILE_FD".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(2),
            battlefield: vec!["Arcane Signet".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["March 7th, Preservation".to_owned()],
            stack: vec![],
            hand: vec!["P2_SECRET_HAND_BETA".to_owned()],
            library_order: vec![
                "P2_SECRET_LIB_TOP".to_owned(),
                "P2_SECRET_LIB_SECOND".to_owned(),
                "P2_SECRET_LIB_THIRD".to_owned(),
            ],
            exile_face_down: vec![
                "P2_SECRET_EXILE_FD_1".to_owned(),
                "P2_SECRET_EXILE_FD_2".to_owned(),
            ],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(3),
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            stack: vec![],
            hand: vec!["P3_SECRET_HAND_GAMMA".to_owned()],
            library_order: vec!["P3_SECRET_LIB_TOP".to_owned()],
            exile_face_down: vec![],
        },
    ]
}

fn ready_four_player_room() -> CommanderRoom {
    let mut room = CommanderRoom::new("pod-4", PlayerId(1), "Stelle", "Astral Midrange");
    room.join(PlayerId(2), "March 7th", "Ice Control").unwrap();
    room.join(PlayerId(3), "Dan Heng", "Hunt Tempo").unwrap();
    room.join(PlayerId(4), "Himeko", "Orbital Burn").unwrap();
    room.propose_rule0(
        PlayerId(1),
        Rule0Agreement {
            power_bracket: PowerBracket::Core2,
            free_first_mulligan: true,
            allow_proxies: false,
            banned_cards_override: vec![],
            turn_timer_secs: 45,
            chess_clock_secs: 1500,
        },
    )
    .unwrap();
    assert!(!room.vote_rule0(PlayerId(2), true).unwrap());
    assert!(!room.vote_rule0(PlayerId(3), true).unwrap());
    assert!(room.vote_rule0(PlayerId(4), true).unwrap());
    room.advance_to_ready_check().unwrap();
    for id in 1..=4 {
        room.set_ready(PlayerId(id), true).unwrap();
    }
    room
}

#[test]
fn enforces_two_to_six_player_caps_and_uniqueness() {
    let mut room = CommanderRoom::new("cap-room", PlayerId(1), "Host", "Deck 1");
    assert_eq!(
        room.begin_rule0_negotiation(),
        Err(LobbyError::InvalidPlayerCount {
            count: 1,
            min: 2,
            max: MAX_COMMANDER_SEATS,
        })
    );
    assert_eq!(
        room.join(PlayerId(1), "Dup", "Deck Dup"),
        Err(LobbyError::PlayerAlreadySeated(PlayerId(1)))
    );

    for id in 2..=6 {
        let _ = room
            .join(PlayerId(id), format!("P{id}"), format!("Deck {id}"))
            .unwrap();
    }
    assert_eq!(room.seats.len(), 6);
    assert_eq!(
        room.join(PlayerId(7), "Overflow", "Deck 7"),
        Err(LobbyError::RoomFull { max: 6 })
    );

    room.propose_rule0(PlayerId(1), Rule0Agreement::default())
        .unwrap();
    for id in 2..=6 {
        let _ = room.vote_rule0(PlayerId(id), true).unwrap();
    }
    room.advance_to_ready_check().unwrap();
    for id in 1..=6 {
        room.set_ready(PlayerId(id), true).unwrap();
    }
    room.start_match().unwrap();
    assert_eq!(room.phase, RoomPhase::InMatch);
    assert_eq!(room.to_match_phase(), MatchPhase::ActiveGame);
}

#[test]
fn rule0_veto_blocks_consensus_and_resets_ready_check() {
    let mut room = ready_four_player_room();
    assert_eq!(room.phase, RoomPhase::ReadyCheck);
    assert!(room.all_ready());

    // Invalid zero-timer proposal is rejected without mutating existing consensus.
    let bad_rule0 = Rule0Agreement {
        turn_timer_secs: 0,
        ..Rule0Agreement::default()
    };
    assert!(matches!(
        room.propose_rule0(PlayerId(2), bad_rule0),
        Err(LobbyError::InvalidRule0Proposal(_))
    ));
    assert!(room.has_rule0_consensus());

    // A veto from ReadyCheck returns the room to Rule0Negotiation and clears ready flags.
    let consensus = room.vote_rule0(PlayerId(3), false).unwrap();
    assert!(!consensus);
    assert_eq!(room.phase, RoomPhase::Rule0Negotiation);
    assert_eq!(room.rule0_vetoed_by, Some(PlayerId(3)));
    assert!(room.seats.iter().all(|s| !s.ready));
    assert_eq!(
        room.advance_to_ready_check(),
        Err(LobbyError::Rule0ConsensusRequired)
    );
    assert_eq!(
        room.set_ready(PlayerId(1), true),
        Err(LobbyError::Rule0ConsensusRequired)
    );

    // Accepting clears the veto and restores unanimous consensus.
    assert!(room.vote_rule0(PlayerId(3), true).unwrap());
    assert_eq!(room.rule0_vetoed_by, None);
    room.advance_to_ready_check().unwrap();
    assert_eq!(room.phase, RoomPhase::ReadyCheck);
}

#[test]
fn host_transfer_on_leave_and_drop_below_min_seats() {
    let mut room = CommanderRoom::new("host-room", PlayerId(10), "Original", "Deck A");
    let _ = room.join(PlayerId(20), "Second", "Deck B").unwrap();
    let _ = room.join(PlayerId(30), "Third", "Deck C").unwrap();
    room.begin_rule0_negotiation().unwrap();

    let new_host = room.leave(PlayerId(10)).unwrap();
    assert_eq!(new_host, Some(PlayerId(20)));
    assert_eq!(room.host, Some(PlayerId(20)));
    assert!(room.events_since(0).iter().any(|entry| {
        matches!(
            entry.event,
            RoomEvent::HostTransferred {
                from: PlayerId(10),
                to: PlayerId(20),
            }
        )
    }));

    // Leaving down to 1 player drops Rule0Negotiation back to Open.
    let _ = room.leave(PlayerId(30)).unwrap();
    assert_eq!(room.seats.len(), 1);
    assert_eq!(room.phase, RoomPhase::Open);
    assert_eq!(room.leave(PlayerId(20)).unwrap(), None);
    assert_eq!(room.host, None);
    assert_eq!(
        room.leave(PlayerId(99)),
        Err(LobbyError::PlayerNotFound(PlayerId(99)))
    );
}

#[test]
fn joining_during_ready_check_reopens_rule0_and_clears_ready() {
    let mut room = CommanderRoom::new("late-join", PlayerId(1), "A", "Deck A");
    let _ = room.join(PlayerId(2), "B", "Deck B").unwrap();
    room.propose_rule0(PlayerId(1), Rule0Agreement::default())
        .unwrap();
    assert!(room.vote_rule0(PlayerId(2), true).unwrap());
    room.advance_to_ready_check().unwrap();
    room.set_ready(PlayerId(1), true).unwrap();
    room.set_ready(PlayerId(2), true).unwrap();

    let _ = room.join(PlayerId(3), "C", "Deck C").unwrap();
    assert_eq!(room.phase, RoomPhase::Rule0Negotiation);
    assert!(!room.has_rule0_consensus());
    assert!(room.seats.iter().all(|s| !s.ready));
}

#[test]
fn full_lifecycle_and_disconnect_blocks_start_match() {
    let mut room = ready_four_player_room();
    room.disconnect(PlayerId(4)).unwrap();
    assert!(!room.all_ready());
    assert_eq!(
        room.start_match(),
        Err(LobbyError::SeatsDisconnected(vec![PlayerId(4)]))
    );
    room.reconnect(PlayerId(4)).unwrap();
    room.start_match().unwrap();
    assert_eq!(room.phase, RoomPhase::InMatch);
    assert_eq!(
        room.join(PlayerId(5), "Late", "Blocked"),
        Err(LobbyError::InvalidPhase {
            expected: "open, rule0_negotiation, or ready_check",
            actual: RoomPhase::InMatch,
        })
    );
    room.finish_match().unwrap();
    assert_eq!(room.phase, RoomPhase::PostGame);
    assert_eq!(room.to_match_phase(), MatchPhase::MatchComplete);
    room.reopen_lobby().unwrap();
    assert_eq!(room.phase, RoomPhase::Open);
    assert_eq!(room.to_match_phase(), MatchPhase::Lobby);
    assert!(
        room.seats
            .iter()
            .all(|s| !s.ready && !s.rule0_vote_accepted)
    );
}

#[test]
fn rope_warning_extension_auto_pass_and_reset() {
    let p1 = PlayerId(1);
    let mut timers = RopeTimerState::new(&[p1], 30, 600, 1);

    // Above warning threshold.
    assert_eq!(timers.tick(p1, 10), TimerEvent::None);
    assert!(!timers.seat_timer(p1).unwrap().burning);

    // Entering warning threshold emits RopeWarning once.
    assert_eq!(
        timers.tick(p1, 6),
        TimerEvent::RopeWarning {
            seat: p1,
            remaining_secs: 14,
        }
    );
    assert!(timers.seat_timer(p1).unwrap().burning);
    assert_eq!(timers.tick(p1, 4), TimerEvent::None);

    // Hitting zero consumes extension and refills rope.
    assert_eq!(
        timers.tick(p1, 10),
        TimerEvent::ExtensionConsumed {
            seat: p1,
            remaining_extensions: 0,
            new_rope_secs: 30,
        }
    );
    assert_eq!(timers.seat_timer(p1).unwrap().timeouts, 0);

    // Resetting restores full rope and clears fuse.
    assert!(timers.reset_turn_rope(p1));
    assert_eq!(timers.seat_timer(p1).unwrap().turn_rope_remaining_secs, 30);
    assert!(!timers.seat_timer(p1).unwrap().burning);

    // Without extensions, hitting zero triggers AutoPassTimeout.
    assert_eq!(
        timers.tick(p1, 20),
        TimerEvent::RopeWarning {
            seat: p1,
            remaining_secs: 10,
        }
    );
    assert_eq!(
        timers.tick(p1, 10),
        TimerEvent::AutoPassTimeout { seat: p1 }
    );

    // Granting a new extension works cleanly.
    assert!(timers.grant_extension(p1));
    assert_eq!(timers.seat_timer(p1).unwrap().timeouts, 1);
}

#[test]
fn chess_clock_expiration_overrides_rope_and_blocks_reset() {
    let p1 = PlayerId(1);
    let mut timers = RopeTimerState::new(&[p1], 60, 10, 3);
    assert_eq!(
        timers.tick(p1, 10),
        TimerEvent::ChessClockExpired { seat: p1 }
    );
    let state = timers.seat_timer(p1).unwrap();
    assert!(state.is_expired());
    assert_eq!(state.chess_clock_remaining_secs, 0);
    assert_eq!(state.turn_rope_remaining_secs, 0);
    assert!(!state.burning);
    assert!(!timers.reset_turn_rope(p1));
    assert_eq!(
        timers.tick(p1, 5),
        TimerEvent::ChessClockExpired { seat: p1 }
    );
}

#[test]
fn redaction_hides_opponent_hands_and_all_libraries_and_face_down_exile() {
    let full = sample_full_seats();
    assert_eq!(full[0].zone_count(ZoneKind::Exile), 2);
    assert_eq!(full[0].zone_count(ZoneKind::Library), 2);

    let p1_views = redact_for_viewer(&full, Some(PlayerId(1)));
    let p1_json = serde_json::to_string(&p1_views).unwrap();

    // P1 sees own hand and public zones, never own library or own face-down exile.
    let self_view = &p1_views[0];
    assert!(self_view.is_self);
    assert_eq!(self_view.hand_count, 2);
    assert_eq!(self_view.library_count, 2);
    assert_eq!(self_view.face_down_exile_count, 1);
    assert!(self_view.exposes_card_name("P1_SECRET_HAND_ALPHA"));
    assert!(self_view.exposes_card_name("Swords to Plowshares"));
    assert!(self_view.exposes_card_name("Sol Ring"));
    assert!(!p1_json.contains("P1_SECRET_LIB_TOP"));
    assert!(!p1_json.contains("P1_SECRET_LIB_NEXT"));
    assert!(!p1_json.contains("P1_SECRET_EXILE_FD"));

    // P1 sees exact counts for opponents with zero leaked card names.
    let opp_view = &p1_views[1];
    assert!(!opp_view.is_self);
    assert!(opp_view.own_hand.is_none());
    assert_eq!(opp_view.hand_count, 1);
    assert_eq!(opp_view.library_count, 3);
    assert_eq!(opp_view.face_down_exile_count, 2);
    for secret in [
        "P2_SECRET_HAND_BETA",
        "P2_SECRET_LIB_TOP",
        "P2_SECRET_LIB_SECOND",
        "P2_SECRET_LIB_THIRD",
        "P2_SECRET_EXILE_FD_1",
        "P2_SECRET_EXILE_FD_2",
        "P3_SECRET_HAND_GAMMA",
        "P3_SECRET_LIB_TOP",
    ] {
        assert!(!p1_json.contains(secret), "leaked secret: {secret}");
    }
}

#[test]
fn spectator_redaction_and_delay_buffer_gate_live_frames() {
    let full = sample_full_seats();
    let mut feed = SpectatorFeed::default();
    assert_eq!(feed.delay_ticks(), DEFAULT_SPECTATOR_DELAY_TICKS);

    feed.push_frame(10, &full);
    feed.push_frame(20, &full);
    assert!(feed.latest_visible(39).is_none());

    // Exact boundary: frame at tick 10 becomes visible at tick 40 (10 + 30).
    let visible = feed.latest_visible(40).unwrap();
    assert_eq!(visible.tick, 10);
    let json = serde_json::to_string(visible).unwrap();
    for secret in [
        "P1_SECRET_HAND_ALPHA",
        "P1_SECRET_LIB_TOP",
        "P1_SECRET_EXILE_FD",
        "P2_SECRET_HAND_BETA",
        "P3_SECRET_HAND_GAMMA",
    ] {
        assert!(!json.contains(secret), "spectator leaked secret: {secret}");
    }
    assert!(
        visible
            .views
            .iter()
            .all(|v| !v.is_self && v.own_hand.is_none())
    );

    // Push past buffer capacity to verify circular eviction stays bounded.
    for tick in 21..=100 {
        feed.push_frame(tick, &full);
    }
    assert!(feed.buffered_len() <= DEFAULT_SPECTATOR_DELAY_TICKS as usize + 2);
    let ready = feed.drain_ready(105);
    assert!(!ready.is_empty());
    assert!(ready.windows(2).all(|w| w[0].tick < w[1].tick));
    assert!(ready.iter().all(|f| f.tick <= 75));
}

#[test]
fn emote_wheel_enforces_cooldown_and_custom_bounds() {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut wheel = EmoteWheel::default_for(seats);
    assert_eq!(wheel.cooldown_ms, DEFAULT_EMOTE_COOLDOWN_MS);

    assert_eq!(
        wheel.send_emote(PlayerId(9), EmoteId::Oops, 0),
        Err(EmoteError::UnknownSender(PlayerId(9)))
    );
    assert_eq!(
        wheel.send_emote(PlayerId(1), EmoteId::Custom("   ".to_owned()), 100),
        Err(EmoteError::EmptyCustomEmote)
    );
    assert!(matches!(
        wheel.send_emote(PlayerId(1), EmoteId::Custom("x".repeat(65)), 100),
        Err(EmoteError::CustomEmoteTooLong { len: 65, max: 64 })
    ));

    let first = wheel
        .send_emote(PlayerId(1), EmoteId::Thinking, 1000)
        .unwrap();
    assert_eq!(first.len(), 2);

    // Blocked 1ms before cooldown ends.
    assert_eq!(
        wheel.send_emote(PlayerId(1), EmoteId::Oops, 3999),
        Err(EmoteError::CooldownActive {
            sender: PlayerId(1),
            retry_after_ms: 1,
        })
    );

    // Allowed exactly at cooldown expiry.
    let second = wheel
        .send_emote(PlayerId(1), EmoteId::PhaseTwoCue, 4000)
        .unwrap();
    assert_eq!(second.len(), 2);
    assert!(
        !EmoteId::PhaseTwoCue.voice_line_cue().is_empty(),
        "voice line cue should be populated"
    );
}

#[test]
fn emote_wheel_respects_per_viewer_mute_and_mute_all() {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut wheel = EmoteWheel::default_for(seats);
    wheel.mute_sender(PlayerId(2), PlayerId(1));
    wheel.set_mute_all(PlayerId(4), true);

    let deliveries = wheel
        .send_emote(PlayerId(1), EmoteId::NicePlay, 5000)
        .unwrap();
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].recipient, PlayerId(3));

    wheel.unmute_sender(PlayerId(2), PlayerId(1));
    wheel.set_mute_all(PlayerId(4), false);
    let after_unmute = wheel
        .send_emote(PlayerId(1), EmoteId::GoodGame, 8000)
        .unwrap();
    assert_eq!(after_unmute.len(), 3);
}

#[test]
fn reconnect_rejects_invalid_tokens_rooms_seats_and_future_seq() {
    let mut room = ready_four_player_room();
    room.start_match().unwrap();
    let full = sample_full_seats();

    let mut store = ResumeTokenStore::new(&room.room_id);
    let ticket = store.issue_ticket(&room, PlayerId(2), 777).unwrap();

    let mut bad_token = ticket.clone();
    bad_token.resume_token = "0000000000000000".to_owned();
    assert_eq!(
        build_reconnect_catchup(&mut room, &full, &bad_token, &store),
        Err(ReconnectError::InvalidToken)
    );

    let bad_room = ReconnectTicket {
        room_id: "other-pod".to_owned(),
        ..ticket.clone()
    };
    assert!(matches!(
        build_reconnect_catchup(&mut room, &full, &bad_room, &store),
        Err(ReconnectError::RoomMismatch { .. })
    ));

    let unseated = ReconnectTicket {
        player_id: PlayerId(99),
        ..ticket.clone()
    };
    assert_eq!(
        build_reconnect_catchup(&mut room, &full, &unseated, &store),
        Err(ReconnectError::PlayerNotSeated(PlayerId(99)))
    );

    let ahead = ReconnectTicket {
        last_seen_seq: room.current_seq() + 10,
        ..ticket.clone()
    };
    assert!(matches!(
        build_reconnect_catchup(&mut room, &full, &ahead, &store),
        Err(ReconnectError::SequenceAhead { .. })
    ));

    store.revoke(PlayerId(2));
    assert_eq!(
        build_reconnect_catchup(&mut room, &full, &ticket, &store),
        Err(ReconnectError::InvalidToken)
    );
}

#[test]
fn reconnect_catchup_reconnects_seat_and_returns_delta_and_redacted_view() {
    let mut room = ready_four_player_room();
    room.start_match().unwrap();
    let full = sample_full_seats();

    let mut store = ResumeTokenStore::new(&room.room_id);
    let ticket = store.issue_ticket(&room, PlayerId(2), 99).unwrap();

    room.disconnect(PlayerId(2)).unwrap();
    let _ = room.record_event(RoomEvent::EmoteBroadcast {
        sender: PlayerId(1),
        emote: EmoteId::WatchOut,
        timestamp_ms: 1234,
    });

    let packet = build_reconnect_catchup(&mut room, &full, &ticket, &store).unwrap();
    assert_eq!(packet.room_phase, RoomPhase::InMatch);
    assert!(
        packet
            .seats
            .iter()
            .find(|s| s.player_id == PlayerId(2))
            .unwrap()
            .connected
    );
    assert_eq!(packet.missed_events.len(), 3);
    assert_eq!(packet.current_seq, room.current_seq());
    assert!(
        packet
            .redacted_view
            .iter()
            .find(|v| v.player_id == PlayerId(2))
            .unwrap()
            .exposes_card_name("P2_SECRET_HAND_BETA")
    );
    let packet_json = serde_json::to_string(&packet).unwrap();
    assert!(!packet_json.contains("P1_SECRET_HAND_ALPHA"));
    assert!(!packet_json.contains("P2_SECRET_LIB_TOP"));
    assert!(!packet_json.contains("P1_SECRET_EXILE_FD"));
}

#[test]
fn simulate_commander_lobby_session_is_deterministic_and_passes_all_invariants() {
    let first = simulate_commander_lobby_session();
    let second = simulate_commander_lobby_session();
    assert_eq!(first, second);
    assert_eq!(first.player_count, 4);
    assert_eq!(first.final_phase, RoomPhase::InMatch);
    assert!(first.rule0_consensus);
    assert!(first.redaction_verified);
    assert_eq!(
        first.timer_events,
        vec![
            TimerEvent::RopeWarning {
                seat: PlayerId(1),
                remaining_secs: 10,
            },
            TimerEvent::ExtensionConsumed {
                seat: PlayerId(1),
                remaining_extensions: 0,
                new_rope_secs: 30,
            },
        ]
    );
    assert_eq!(first.emote_deliveries, 2);
    assert!(first.reconnect_missed_events >= 4);
    assert!(first.spectator_delay.hidden_before_delay);
    assert!(first.spectator_delay.visible_at_delay);

    let roundtrip: serde_json::Value = serde_json::to_value(&first).unwrap();
    let decoded = serde_json::from_value(roundtrip).unwrap();
    assert_eq!(first, decoded);
}

#[test]
fn builtin_emote_cues_are_ascii_safe() {
    let builtin = [
        EmoteId::HelloTrailblazer,
        EmoteId::GoodGame,
        EmoteId::Thinking,
        EmoteId::NicePlay,
        EmoteId::WatchOut,
        EmoteId::Oops,
        EmoteId::PhaseTwoCue,
    ];
    for emote in &builtin {
        let cue = emote.voice_line_cue();
        assert!(
            cue.is_ascii(),
            "emote {emote:?} voice_line_cue must be ASCII-only, got: {cue:?}"
        );
    }
    assert_eq!(
        EmoteId::HelloTrailblazer.voice_line_cue(),
        "Rules are made to be broken - hello, Trailblazer!"
    );
    assert_eq!(
        EmoteId::WatchOut.voice_line_cue(),
        "Anomaly detected on the stack - watch out!"
    );
}

#[test]
fn lobby_simulation_summary_snapshot_is_deterministic_and_ascii_safe() {
    let summary = simulate_commander_lobby_session();
    let json = serde_json::to_string_pretty(&summary).expect("serialize lobby summary");
    assert!(json.is_ascii(), "lobby summary JSON must be ASCII-only");

    let expected = serde_json::json!({
        "room_id": "astral-pod-01",
        "player_count": 4,
        "final_phase": "in_match",
        "rule0_consensus": true,
        "redaction_verified": true,
        "timer_events": [
            { "rope_warning": { "seat": 1, "remaining_secs": 10 } },
            { "extension_consumed": { "seat": 1, "remaining_extensions": 0, "new_rope_secs": 30 } }
        ],
        "emote_deliveries": 2,
        "reconnect_missed_events": 5,
        "spectator_delay": {
            "hidden_before_delay": true,
            "visible_at_delay": true
        }
    });
    let actual: serde_json::Value = serde_json::from_str(&json).expect("parse lobby summary JSON");
    assert_eq!(actual, expected);
}
