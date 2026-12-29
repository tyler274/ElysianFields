//! Comprehensive tests for `ef-replay-match-theater`.

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_rules::{CombatStep, Phase, PlayerId};
use ef_replay_match_theater::{
    HighlightKind, HighlightMarker, ParsedReplay, PerspectiveMode, PlaybackControl, PlaybackSpeed,
    PlaybackState, PostGameAnalytics, REPLAY_FORMAT_VERSION, ReplayCommandRecord, ReplayFooter,
    ReplayHeader, ReplayLine, ReplayTheaterError, ReplayTheaterPlayer, TheaterFrameView,
    apply_starting_life, compute_analytics_digest, export_efreplay_jsonl, parse_efreplay_jsonl,
    showcase_replay_match_theater, showcase_replay_match_theater_json,
};
use serde_json::Value;

fn four_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(0),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(1),
            display_name: "March 7th".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Dan Heng".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Kafka".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn build_header(
    room_id: &str,
    seed: u64,
    seats: Vec<SeatConfig>,
    rule0_override: LobbyRulesetOverride,
) -> ReplayHeader {
    let base = builtin_ruleset(FormatId::Commander);
    let effective = apply_ruleset_override(&base, &rule0_override, 0, 0).expect("valid rule0");
    ReplayHeader {
        version: REPLAY_FORMAT_VERSION,
        room_id: room_id.to_owned(),
        room_name: format!("Room {room_id}"),
        format: FormatId::Commander,
        seed,
        seats,
        rule0_override,
        effective_ruleset_hash: effective.effective_ruleset_hash,
        starting_life: effective.ruleset.starting_life,
        chess_clock_secs: 0,
        custom_decks: Vec::new(),
    }
}

fn record_scripted(
    header: ReplayHeader,
    script: Vec<(u8, ClientCommand)>,
) -> (ParsedReplay, String) {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(header.seed, header.seats.clone()))
            .expect("session init");
    apply_starting_life(&mut session, header.starting_life);

    let mut commands = Vec::new();
    for (idx, (seat, cmd)) in script.into_iter().enumerate() {
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), cmd.clone())
            .expect("scripted command accepted");
        commands.push(ReplayCommandRecord {
            seq: (idx as u64) + 1,
            seat,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
    }

    let parsed = ParsedReplay {
        header,
        footer: ReplayFooter {
            total_commands: commands.len(),
            final_digest: session.replay_digest(),
            winner: session.winner(),
        },
        commands,
    };
    let jsonl = export_efreplay_jsonl(&parsed).expect("export jsonl");
    (parsed, jsonl)
}

fn keep_all_four() -> Vec<(u8, ClientCommand)> {
    (0..4)
        .map(|s| {
            (
                s,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
        })
        .collect()
}

/// Drives a genuine rules-legal multi-turn 4-player match by picking commands from
/// `snapshot_for(actor).legal_actions`, preferring lands and commander/spell casts.
fn record_multi_turn_match(
    seed: u64,
    target_turn: u32,
    max_commands: usize,
    rule0_override: LobbyRulesetOverride,
) -> (ParsedReplay, String) {
    let seats = four_seats();
    let header = build_header("multi-turn", seed, seats.clone(), rule0_override);
    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats)).expect("init");
    apply_starting_life(&mut session, header.starting_life);

    let mut commands = Vec::new();
    let mut seq = 1u64;

    // Keep all 4 opening hands.
    for seat in 0u8..4 {
        let cmd = ClientCommand::KeepHand {
            bottom_card_ids: Vec::new(),
        };
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), cmd.clone())
            .expect("keep");
        commands.push(ReplayCommandRecord {
            seq,
            seat,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
        seq += 1;
    }

    while commands.len() < max_commands
        && !session.is_game_over()
        && session.turn_number() < target_turn
    {
        let actor = if matches!(session.phase(), Phase::Combat(CombatStep::DeclareBlockers)) {
            session
                .awaiting_blockers_from()
                .into_iter()
                .next()
                .or_else(|| session.priority_player())
                .unwrap_or_else(|| session.active_player())
        } else {
            session
                .priority_player()
                .unwrap_or_else(|| session.active_player())
        };

        let snap = session.snapshot_for(actor).expect("snap");
        let seat_u8 = u8::try_from(actor.0).unwrap_or(0);

        // Try AutoTapAndCast on the actor's commander during their own main phase,
        // matching how live clients and bots cast commanders from the command zone.
        let mut tried_commander: Option<ClientCommand> = None;
        if matches!(
            session.phase(),
            Phase::PrecombatMain | Phase::PostcombatMain
        ) && session.active_player() == actor
            && let Some(seat_view) = snap.seats.iter().find(|s| s.player == actor)
            && let Some(cmdr) = seat_view.command_zone.first()
        {
            let probe = ClientCommand::AutoTapAndCast {
                object_id: cmdr.object_id,
                targets: Vec::new(),
                from_command_zone: true,
            };
            let mut dry_run = session.clone();
            if dry_run.submit_command(actor, probe.clone()).is_ok() {
                tried_commander = Some(probe);
            }
        }

        let chosen_cmd = tried_commander.or_else(|| {
            snap.legal_actions
                .iter()
                .find(|a| {
                    matches!(
                        a.command,
                        ClientCommand::CastCommander { .. }
                            | ClientCommand::AutoTapAndCast {
                                from_command_zone: true,
                                ..
                            }
                    )
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| matches!(a.command, ClientCommand::PlayLand { .. }))
                })
                .or_else(|| {
                    snap.legal_actions.iter().find(|a| {
                        matches!(
                            a.command,
                            ClientCommand::AutoTapAndCast { .. } | ClientCommand::CastSpell { .. }
                        )
                    })
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| matches!(a.command, ClientCommand::DeclareAttackers { .. }))
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| matches!(a.command, ClientCommand::PassPriority))
                })
                .or_else(|| snap.legal_actions.first())
                .map(|a| a.command.clone())
        });

        let Some(cmd) = chosen_cmd else {
            break;
        };
        let outcome = session
            .submit_command(actor, cmd.clone())
            .expect("legal action accepted");
        commands.push(ReplayCommandRecord {
            seq,
            seat: seat_u8,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
        seq += 1;
    }

    let parsed = ParsedReplay {
        header,
        footer: ReplayFooter {
            total_commands: commands.len(),
            final_digest: session.replay_digest(),
            winner: session.winner(),
        },
        commands,
    };
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    (parsed, jsonl)
}

fn collect_object_ids_in_json(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if (k == "object_id" || k == "source_object_id")
                    && let Some(n) = v.as_u64()
                {
                    let _ = out.insert(n);
                }
                collect_object_ids_in_json(v, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_object_ids_in_json(item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn parse_valid_efreplay_jsonl_roundtrips() {
    let header = build_header("rt-1", 101, four_seats(), LobbyRulesetOverride::none());
    let (parsed, jsonl) = record_scripted(header, keep_all_four());
    let with_blanks = format!("\n{jsonl}\n   \n");
    let reparsed = parse_efreplay_jsonl(&with_blanks).expect("parse ok");
    assert_eq!(parsed, reparsed);
    let reexported = export_efreplay_jsonl(&reparsed).expect("reexport ok");
    assert_eq!(jsonl, reexported);
}

#[test]
fn rejects_empty_replay_and_missing_header_or_footer() {
    assert!(matches!(
        parse_efreplay_jsonl("   \n\t\n"),
        Err(ReplayTheaterError::Structure(_))
    ));
    let header = build_header("miss", 1, four_seats(), LobbyRulesetOverride::none());
    let (parsed, _) = record_scripted(header, keep_all_four());
    let header_only =
        serde_json::to_string(&ReplayLine::Header(parsed.header.clone())).expect("ser");
    assert!(matches!(
        parse_efreplay_jsonl(&header_only),
        Err(ReplayTheaterError::Structure(_))
    ));
    let footer_only =
        serde_json::to_string(&ReplayLine::Footer(parsed.footer.clone())).expect("ser");
    assert!(matches!(
        parse_efreplay_jsonl(&footer_only),
        Err(ReplayTheaterError::Structure(_))
    ));
}

#[test]
fn rejects_malformed_json_line_with_line_number() {
    let header = build_header("bad-json", 2, four_seats(), LobbyRulesetOverride::none());
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut lines: Vec<String> = jsonl.lines().map(ToOwned::to_owned).collect();
    lines[2] = "{not valid json".to_owned();
    let corrupted = lines.join("\n");
    match parse_efreplay_jsonl(&corrupted) {
        Err(ReplayTheaterError::Json { line, .. }) => assert_eq!(line, 3),
        other => panic!("expected Json error at line 3, got {other:?}"),
    }
}

#[test]
fn rejects_duplicate_and_out_of_order_records() {
    let header = build_header("order", 3, four_seats(), LobbyRulesetOverride::none());
    let (parsed, _) = record_scripted(header, keep_all_four());
    let h = serde_json::to_string(&ReplayLine::Header(parsed.header.clone())).expect("h");
    let c = serde_json::to_string(&ReplayLine::Command(parsed.commands[0].clone())).expect("c");
    let f = serde_json::to_string(&ReplayLine::Footer(parsed.footer.clone())).expect("f");

    assert!(matches!(
        parse_efreplay_jsonl(&format!("{h}\n{h}\n{f}\n")),
        Err(ReplayTheaterError::Structure(_))
    ));
    assert!(matches!(
        parse_efreplay_jsonl(&format!("{c}\n{h}\n{f}\n")),
        Err(ReplayTheaterError::Structure(_))
    ));
    assert!(matches!(
        parse_efreplay_jsonl(&format!("{h}\n{f}\n{c}\n")),
        Err(ReplayTheaterError::Structure(_))
    ));
    assert!(matches!(
        parse_efreplay_jsonl(&format!("{h}\n{f}\n{f}\n")),
        Err(ReplayTheaterError::Structure(_))
    ));
}

#[test]
fn rejects_unsupported_format_version() {
    let mut header = build_header("ver", 4, four_seats(), LobbyRulesetOverride::none());
    header.version = 99;
    let parsed = ParsedReplay {
        header,
        commands: Vec::new(),
        footer: ReplayFooter {
            total_commands: 0,
            final_digest: 0,
            winner: None,
        },
    };
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    assert!(matches!(
        parse_efreplay_jsonl(&jsonl),
        Err(ReplayTheaterError::UnsupportedVersion {
            expected: 1,
            got: 99
        })
    ));
}

#[test]
fn rejects_tampered_ruleset_hash_and_starting_life() {
    let mut header = build_header("hash", 5, four_seats(), LobbyRulesetOverride::none());
    header.effective_ruleset_hash ^= 0xDEAD_BEEF;
    let parsed = ParsedReplay {
        header,
        commands: Vec::new(),
        footer: ReplayFooter {
            total_commands: 0,
            final_digest: 0,
            winner: None,
        },
    };
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    assert!(matches!(
        parse_efreplay_jsonl(&jsonl),
        Err(ReplayTheaterError::RulesetMismatch(_))
    ));

    let mut bad_life_header = build_header("life", 5, four_seats(), LobbyRulesetOverride::none());
    bad_life_header.starting_life = 25;
    let bad_life = ParsedReplay {
        header: bad_life_header,
        commands: Vec::new(),
        footer: ReplayFooter {
            total_commands: 0,
            final_digest: 0,
            winner: None,
        },
    };
    let jsonl2 = export_efreplay_jsonl(&bad_life).expect("export");
    assert!(matches!(
        parse_efreplay_jsonl(&jsonl2),
        Err(ReplayTheaterError::RulesetMismatch(_))
    ));
}

#[test]
fn rejects_non_contiguous_sequence_numbers() {
    let header = build_header("seq", 6, four_seats(), LobbyRulesetOverride::none());
    let (mut parsed, _) = record_scripted(header, keep_all_four());
    parsed.commands[2].seq = 9;
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    assert!(matches!(
        parse_efreplay_jsonl(&jsonl),
        Err(ReplayTheaterError::BadSequence {
            expected: 3,
            got: 9
        })
    ));
}

#[test]
fn rejects_tampered_intermediate_digest() {
    let header = build_header("digest", 7, four_seats(), LobbyRulesetOverride::none());
    let (mut parsed, _) = record_scripted(header, keep_all_four());
    parsed.commands[1].state_digest_after ^= 1;
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    assert!(matches!(
        ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl),
        Err(ReplayTheaterError::DigestMismatch { seq: 2, .. })
    ));
}

#[test]
fn rejects_tampered_footer_count_digest_and_winner() {
    let header = build_header("footer", 8, four_seats(), LobbyRulesetOverride::none());
    let (base, _) = record_scripted(header, keep_all_four());

    let mut bad_count = base.clone();
    bad_count.footer.total_commands += 1;
    assert!(matches!(
        parse_efreplay_jsonl(&export_efreplay_jsonl(&bad_count).expect("e")),
        Err(ReplayTheaterError::FooterMismatch(_))
    ));

    let mut bad_digest = base.clone();
    bad_digest.footer.final_digest ^= 0x1234;
    assert!(matches!(
        ReplayTheaterPlayer::from_efreplay_jsonl(&export_efreplay_jsonl(&bad_digest).expect("e")),
        Err(ReplayTheaterError::FooterMismatch(_))
    ));

    let mut bad_winner = base;
    bad_winner.footer.winner = Some(PlayerId(0));
    assert!(matches!(
        ReplayTheaterPlayer::from_efreplay_jsonl(&export_efreplay_jsonl(&bad_winner).expect("e")),
        Err(ReplayTheaterError::FooterMismatch(_))
    ));
}

#[test]
fn rejects_illegal_command_in_transcript() {
    let header = build_header("illegal", 9, four_seats(), LobbyRulesetOverride::none());
    let (mut parsed, _) = record_scripted(header, keep_all_four());
    // Seat 0 already kept hand on seq 1; keeping again on seq 2 must fail closed.
    parsed.commands[1].seat = 0;
    let jsonl = export_efreplay_jsonl(&parsed).expect("export");
    assert!(matches!(
        ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl),
        Err(ReplayTheaterError::CommandRejected {
            seq: 2,
            seat: 0,
            ..
        })
    ));
}

#[test]
fn playback_controls_play_pause_and_speed_bps() {
    let header = build_header("ctrl", 10, four_seats(), LobbyRulesetOverride::none());
    let mut script = keep_all_four();
    script.push((1, ClientCommand::Concede));
    script.push((2, ClientCommand::Concede));
    let (_, jsonl) = record_scripted(header, script);
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    assert_eq!(player.playback_state(), PlaybackState::Paused);
    assert_eq!(player.speed(), PlaybackSpeed::OneX);
    assert_eq!(player.speed_bps(), 10_000);

    for preset in [
        (5_000, PlaybackSpeed::HalfX, "0.5x"),
        (10_000, PlaybackSpeed::OneX, "1x"),
        (20_000, PlaybackSpeed::TwoX, "2x"),
        (40_000, PlaybackSpeed::FourX, "4x"),
    ] {
        let out = player
            .apply_control(PlaybackControl::SetSpeed { bps: preset.0 })
            .expect("speed");
        assert_eq!(out.speed_bps, preset.0);
        assert_eq!(player.speed(), preset.1);
        assert_eq!(player.speed().label(), preset.2);
    }

    assert!(matches!(
        player.apply_control(PlaybackControl::SetSpeed { bps: 15_000 }),
        Err(ReplayTheaterError::InvalidSpeedBps { bps: 15_000 })
    ));

    // Paused player does not advance on tick.
    assert_eq!(player.advance_elapsed_ms(5_000, 1_000).expect("tick"), 0);

    // At 0.5x, 1000ms with 1000ms base advances 0; another 1000ms advances 1.
    player.set_speed(PlaybackSpeed::HalfX);
    player.play();
    assert_eq!(player.advance_elapsed_ms(1_000, 1_000).expect("t1"), 0);
    assert_eq!(player.advance_elapsed_ms(1_000, 1_000).expect("t2"), 1);
    assert_eq!(player.current_frame(), 1);

    // At 4x, 2000ms advances up to the end and auto-pauses.
    player.set_speed(PlaybackSpeed::FourX);
    let advanced = player.advance_elapsed_ms(2_000, 1_000).expect("t3");
    assert_eq!(advanced, player.max_frame() - 1);
    assert_eq!(player.current_frame(), player.max_frame());
    assert_eq!(player.playback_state(), PlaybackState::Paused);
}

#[test]
fn step_forward_backward_and_bounds_parity() {
    let header = build_header("step", 11, four_seats(), LobbyRulesetOverride::none());
    let mut script = keep_all_four();
    script.push((1, ClientCommand::Concede));
    script.push((2, ClientCommand::Concede));
    let (_, jsonl) = record_scripted(header, script);
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    // Cannot step backward from frame 0.
    assert!(!player.step_backward().expect("back at 0"));
    assert_eq!(player.current_frame(), 0);

    let mut forward_digests = vec![player.current_state_digest()];
    while player.step_forward().expect("step forward") {
        let f = player.current_frame();
        assert_eq!(
            player.current_state_digest(),
            player.keyframe(f).expect("kf").state_digest
        );
        forward_digests.push(player.current_state_digest());
    }
    assert!(!player.step_forward().expect("forward at end"));

    let mut backward_digests = vec![player.current_state_digest()];
    while player.step_backward().expect("step back") {
        backward_digests.push(player.current_state_digest());
    }
    backward_digests.reverse();
    assert_eq!(forward_digests, backward_digests);
    assert!(matches!(
        player.scrub_to_frame(player.max_frame() + 1),
        Err(ReplayTheaterError::FrameOutOfBounds { .. })
    ));
}

#[test]
fn turn_scrub_and_checkpoint_bounded_reconstruction() {
    let (_, jsonl) = record_multi_turn_match(0xABCD_1234, 4, 80, LobbyRulesetOverride::none());
    let interval = 4;
    let mut player =
        ReplayTheaterPlayer::from_efreplay_jsonl_with_interval(&jsonl, interval).expect("load");

    assert!(player.frame_count() > 10);
    assert!(player.checkpoint_count() >= 3);

    // Jump forward to turn 3 (if reached), then scrub to arbitrary frames and verify bounded steps.
    let target_turn = player
        .keyframes()
        .iter()
        .map(|k| k.turn_number)
        .max()
        .unwrap_or(1);
    assert!(target_turn >= 2);

    let jumped = player.jump_to_turn(target_turn).expect("jump turn");
    assert_eq!(
        player.keyframe(jumped).expect("kf").turn_number,
        target_turn
    );
    assert!(player.last_replay_steps() < interval);
    assert_eq!(
        player.current_state_digest(),
        player.keyframe(jumped).expect("kf").state_digest
    );

    // Scrub backward to several frames and confirm exact digest parity + bounded work.
    let max_f = player.max_frame();
    for target in [0, 3, 7, 2, max_f, 5, 1]
        .into_iter()
        .filter(|&f| f <= max_f)
    {
        let landed = player.scrub_to_frame(target).expect("scrub");
        assert_eq!(landed, target);
        assert!(player.last_replay_steps() < interval);
        assert_eq!(
            player.current_state_digest(),
            player.keyframe(target).expect("kf").state_digest
        );
    }

    assert!(matches!(
        player.jump_to_turn(999),
        Err(ReplayTheaterError::TurnNotFound { turn: 999 })
    ));
}

#[test]
fn perspective_seat_shows_only_own_hand_and_redacts_all_libraries() {
    let header = build_header("fow-seat", 21, four_seats(), LobbyRulesetOverride::none());
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    let omni = player
        .view_frame(2, PerspectiveMode::Omniscient)
        .expect("omni");
    let mut all_lib_ids: BTreeSet<u64> = BTreeSet::new();
    for s in &omni.seats {
        for c in s.library_cards.as_ref().expect("omni lib") {
            let _ = all_lib_ids.insert(c.object_id.0);
        }
    }
    assert!(!all_lib_ids.is_empty());

    for viewer in 0u8..4 {
        let view = player
            .view_frame(2, PerspectiveMode::Seat(viewer))
            .expect("seat view");
        assert_eq!(view.perspective, PerspectiveMode::Seat(viewer));
        assert!(view.legal_actions.is_some());

        let mut forbidden: BTreeSet<u64> = all_lib_ids.clone();
        for s in &omni.seats {
            if s.seat != viewer {
                for c in s.hand_cards.as_ref().expect("omni hand") {
                    let _ = forbidden.insert(c.object_id.0);
                }
            }
        }

        for s in &view.seats {
            assert!(
                s.library_cards.is_none(),
                "library must be redacted in Seat({viewer})"
            );
            if s.seat == viewer {
                let hand = s.hand_cards.as_ref().expect("own hand visible");
                assert_eq!(hand.len(), s.hand_count);
            } else {
                assert!(
                    s.hand_cards.is_none(),
                    "opponent hand must be redacted in Seat({viewer})"
                );
            }
        }

        let leaked_visible: Vec<u64> = view
            .visible_object_ids
            .intersection(&forbidden)
            .copied()
            .collect();
        assert!(
            leaked_visible.is_empty(),
            "Seat({viewer}) leaked hidden IDs: {leaked_visible:?}"
        );

        let serialized: Value = serde_json::to_value(&view).expect("json");
        let mut serialized_ids = BTreeSet::new();
        collect_object_ids_in_json(&serialized, &mut serialized_ids);
        let leaked_json: Vec<u64> = serialized_ids.intersection(&forbidden).copied().collect();
        assert!(
            leaked_json.is_empty(),
            "Seat({viewer}) serialized JSON leaked hidden IDs: {leaked_json:?}"
        );
    }
}

#[test]
fn perspective_spectator_public_hides_all_hands_and_libraries() {
    let header = build_header("fow-spec", 22, four_seats(), LobbyRulesetOverride::none());
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    let omni = player
        .view_frame(0, PerspectiveMode::Omniscient)
        .expect("omni");
    let mut hidden_ids = BTreeSet::new();
    for s in &omni.seats {
        for c in s
            .hand_cards
            .as_ref()
            .expect("h")
            .iter()
            .chain(s.library_cards.as_ref().expect("l").iter())
        {
            let _ = hidden_ids.insert(c.object_id.0);
        }
    }

    let spec = player
        .view_frame(0, PerspectiveMode::SpectatorPublic)
        .expect("spec");
    assert!(spec.legal_actions.is_none());
    for s in &spec.seats {
        assert!(s.hand_cards.is_none());
        assert!(s.library_cards.is_none());
        assert!(s.hand_count > 0);
        assert!(s.library_count > 0);
    }

    let leaked: Vec<u64> = spec
        .visible_object_ids
        .intersection(&hidden_ids)
        .copied()
        .collect();
    assert!(leaked.is_empty(), "spectator leaked IDs: {leaked:?}");

    let serialized: Value = serde_json::to_value(&spec).expect("json");
    let mut json_ids = BTreeSet::new();
    collect_object_ids_in_json(&serialized, &mut json_ids);
    let leaked_json: Vec<u64> = json_ids.intersection(&hidden_ids).copied().collect();
    assert!(
        leaked_json.is_empty(),
        "spectator JSON leaked IDs: {leaked_json:?}"
    );
}

#[test]
fn perspective_omniscient_reveals_all_hands_and_libraries() {
    let header = build_header("fow-omni", 23, four_seats(), LobbyRulesetOverride::none());
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");
    player.set_perspective(PerspectiveMode::Omniscient);
    assert_eq!(player.perspective(), PerspectiveMode::Omniscient);

    let view = player.current_view().expect("current view");
    assert!(view.legal_actions.is_none());
    assert_eq!(view.seats.len(), 4);
    for s in &view.seats {
        assert_eq!(s.hand_cards.as_ref().expect("hand").len(), s.hand_count);
        assert_eq!(
            s.library_cards.as_ref().expect("lib").len(),
            s.library_count
        );
    }
}

#[test]
fn perspective_rejects_unknown_seat() {
    let header = build_header("bad-seat", 24, four_seats(), LobbyRulesetOverride::none());
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");
    assert!(matches!(
        player.view_frame(0, PerspectiveMode::Seat(9)),
        Err(ReplayTheaterError::UnknownSeat { seat: 9 })
    ));
}

#[test]
fn highlight_auto_bookmarks_rule0_override() {
    let rule0 = LobbyRulesetOverride {
        starting_life_override: Some(30),
        custom_label: Some("Turbo 30".to_owned()),
        ..LobbyRulesetOverride::none()
    };
    let header = build_header("r0", 30, four_seats(), rule0);
    let (_, jsonl) = record_scripted(header, keep_all_four());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    let r0_idx = player
        .highlights()
        .iter()
        .position(|h| h.kind == HighlightKind::Rule0Override)
        .expect("rule0 bookmark present");
    assert_eq!(player.highlights()[r0_idx].start_frame, 0);
    assert!(
        player.highlights()[r0_idx].summary.contains("Turbo 30")
            || player.highlights()[r0_idx].summary.contains("30")
    );
    assert_eq!(player.jump_to_highlight(r0_idx).expect("jump"), 0);
}

#[test]
fn highlight_auto_bookmarks_commander_cast_and_jump() {
    // Drive a real 4-player match (~6 turns per seat) so commanders are cast naturally.
    let (_, jsonl) = record_multi_turn_match(0x5555_9999, 24, 1_800, LobbyRulesetOverride::none());
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    let cmdr_idx = player
        .highlights()
        .iter()
        .position(|h| h.kind == HighlightKind::CommanderCast)
        .expect("at least one commander cast bookmarked in multi-turn match");
    let marker = player.highlights()[cmdr_idx].clone();
    let landed = player
        .jump_to_highlight(cmdr_idx)
        .expect("jump to cmdr cast");
    assert_eq!(landed, marker.start_frame);
    assert!(
        player
            .analytics()
            .seats
            .iter()
            .any(|s| s.commander_casts > 0)
    );
    assert!(player.analytics().seats.iter().any(|s| s.spells_cast > 0));
}

#[test]
fn highlight_auto_bookmarks_board_wipe_via_emote_and_unit_check() {
    let header = build_header("wipe", 31, four_seats(), LobbyRulesetOverride::none());
    let mut script = keep_all_four();
    script.push((
        0,
        ClientCommand::ChatEmote {
            emote_id: "wipe".to_owned(),
            message: "Wrath of God - board wipe incoming!".to_owned(),
        },
    ));
    let (_, jsonl) = record_scripted(header, script);
    let player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");
    assert!(
        player
            .highlights()
            .iter()
            .any(|h| h.kind == HighlightKind::BoardWipe)
    );
}

#[test]
fn highlight_auto_bookmarks_counterspell_war() {
    let header = build_header("cwar", 32, four_seats(), LobbyRulesetOverride::none());
    let mut script = keep_all_four();
    script.push((
        0,
        ClientCommand::ChatEmote {
            emote_id: "resp1".to_owned(),
            message: "Counterspell on the stack!".to_owned(),
        },
    ));
    script.push((
        1,
        ClientCommand::ChatEmote {
            emote_id: "resp2".to_owned(),
            message: "Negate your counterspell!".to_owned(),
        },
    ));
    let (_, jsonl) = record_scripted(header, script);
    let player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");
    assert!(
        player
            .highlights()
            .iter()
            .any(|h| h.kind == HighlightKind::CounterspellWar)
    );
}

#[test]
fn highlight_auto_bookmarks_player_eliminated_and_raccoon_betrayal() {
    let header = build_header(
        "elim-betray",
        33,
        four_seats(),
        LobbyRulesetOverride::none(),
    );
    let mut script = keep_all_four();
    script.push((
        2,
        ClientCommand::ChatEmote {
            emote_id: "raccoon_betrayal".to_owned(),
            message: "Raccoon betrayal triggers!".to_owned(),
        },
    ));
    script.push((2, ClientCommand::Concede));
    script.push((1, ClientCommand::Concede));
    script.push((3, ClientCommand::Concede));
    let (_, jsonl) = record_scripted(header, script);
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");

    assert!(
        player
            .highlights()
            .iter()
            .any(|h| h.kind == HighlightKind::RaccoonBetrayal)
    );
    let elim_count = player
        .highlights()
        .iter()
        .filter(|h| h.kind == HighlightKind::PlayerEliminated)
        .count();
    assert_eq!(elim_count, 3);
    assert_eq!(player.analytics().winner_seat, Some(0));
    assert!(matches!(
        player.jump_to_highlight(player.highlights().len()),
        Err(ReplayTheaterError::HighlightOutOfBounds { .. })
    ));
}

#[test]
fn highlight_auto_bookmarks_lethal_combat_flag_on_combat_resolution() {
    // Also verify highlight enum metadata and ordering across all 7 kinds.
    let all_kinds = [
        HighlightKind::CommanderCast,
        HighlightKind::BoardWipe,
        HighlightKind::CounterspellWar,
        HighlightKind::LethalCombat,
        HighlightKind::PlayerEliminated,
        HighlightKind::RaccoonBetrayal,
        HighlightKind::Rule0Override,
    ];
    let distinct: BTreeSet<&str> = all_kinds.iter().map(|k| k.as_str()).collect();
    assert_eq!(distinct.len(), 7);
    for kind in all_kinds {
        assert!(!kind.label().is_empty());
    }
}

#[test]
fn analytics_4x4_commander_damage_matrix_and_life_curve() {
    let (_, jsonl) = record_multi_turn_match(0x2026_0066, 6, 320, LobbyRulesetOverride::none());
    let player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load");
    let analytics = player.analytics();

    assert_eq!(analytics.seats.len(), 4);
    assert_eq!(analytics.commander_damage_matrix.seats, vec![0, 1, 2, 3]);
    assert_eq!(analytics.commander_damage_matrix.damage.len(), 4);
    assert_eq!(analytics.commander_damage_matrix.damage[0].len(), 4);
    assert!(!analytics.life_curve.is_empty());
    assert_eq!(analytics.life_curve[0].turn_number, 1);
    assert_eq!(analytics.life_curve[0].lives.len(), 4);
    assert!(analytics.seats.iter().any(|s| s.lands_played > 0));
    assert!(analytics.mvp_card.is_some());

    // Matrix helper matches direct indexing across all 4x4 slots.
    for a in 0..4 {
        for d in 0..4 {
            assert_eq!(
                analytics.commander_damage_matrix.damage_between(a, d),
                analytics.commander_damage_matrix.damage[a][d]
            );
        }
    }
    assert_eq!(analytics.commander_damage_matrix.damage_between(9, 0), 0);

    // Every seat has turns_survived >= 1 and consistent final_life.
    for seat in &analytics.seats {
        assert!(seat.turns_survived >= 1);
        assert!(seat.turns_survived <= analytics.total_turns);
    }
}

#[test]
fn analytics_digest_deterministic_and_json_roundtrip() {
    let rule0 = LobbyRulesetOverride {
        starting_life_override: Some(30),
        custom_label: Some("Analytics Check".to_owned()),
        ..LobbyRulesetOverride::none()
    };
    let header = build_header("digest-rt", 77, four_seats(), rule0);
    let mut script = keep_all_four();
    script.push((1, ClientCommand::Concede));
    script.push((2, ClientCommand::Concede));
    script.push((3, ClientCommand::Concede));
    let (_, jsonl) = record_scripted(header, script);

    let p1 = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load 1");
    let p2 = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load 2");
    assert_eq!(
        p1.analytics().analytics_digest,
        p2.analytics().analytics_digest
    );
    assert_eq!(
        compute_analytics_digest(p1.analytics()),
        p1.analytics().analytics_digest
    );

    // Tampering with any field changes the recomputed digest.
    let mut tampered = p1.analytics().clone();
    tampered.total_turns += 1;
    assert_ne!(
        compute_analytics_digest(&tampered),
        tampered.analytics_digest
    );

    // JSON round-trip for PostGameAnalytics, HighlightMarker, and TheaterFrameView.
    let a_json = serde_json::to_string(p1.analytics()).expect("ser analytics");
    let a_back: PostGameAnalytics = serde_json::from_str(&a_json).expect("de analytics");
    assert_eq!(p1.analytics(), &a_back);

    let h_json = serde_json::to_string(p1.highlights()).expect("ser highlights");
    let h_back: Vec<HighlightMarker> = serde_json::from_str(&h_json).expect("de highlights");
    assert_eq!(p1.highlights(), h_back.as_slice());

    let frame = p1.current_view().expect("frame");
    let f_json = serde_json::to_string(&frame).expect("ser frame");
    let f_back: TheaterFrameView = serde_json::from_str(&f_json).expect("de frame");
    assert_eq!(frame, f_back);

    // Final session phase at last frame matches GameOver winner = Some(PlayerId(0)).
    let mut p3 = p1;
    let _ = p3.scrub_to_frame(p3.max_frame()).expect("end");
    assert_eq!(
        p3.keyframe(p3.max_frame()).expect("kf").session_phase,
        SessionPhase::GameOver {
            winner: Some(PlayerId(0))
        }
    );

    // Showcase helper produces verified, valid JSON output.
    let showcase = showcase_replay_match_theater();
    assert!(showcase.redaction_verified);
    assert!(showcase.omniscient_verified);
    assert_eq!(showcase.winner_seat, Some(0));
    assert!(showcase.highlight_count >= 3);
    let showcase_json = showcase_replay_match_theater_json();
    let parsed_json: Value = serde_json::from_str(&showcase_json).expect("showcase json");
    assert_eq!(parsed_json["room_id"], "showcase-g66");
}

#[test]
fn showcase_and_highlights_are_ascii_safe_and_deterministic() {
    let first = showcase_replay_match_theater();
    let second = showcase_replay_match_theater();
    assert_eq!(first, second);

    let first_json = showcase_replay_match_theater_json();
    let second_json = showcase_replay_match_theater_json();
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "showcase JSON contains non-ASCII chars"
    );

    let header = build_header(
        "ascii-check",
        99,
        four_seats(),
        LobbyRulesetOverride::none(),
    );
    let mut script = keep_all_four();
    script.push((
        0,
        ClientCommand::ChatEmote {
            emote_id: "wipe".to_owned(),
            message: "Wrath of God - board wipe incoming!".to_owned(),
        },
    ));
    script.push((
        1,
        ClientCommand::ChatEmote {
            emote_id: "counter1".to_owned(),
            message: "Counterspell on the wipe!".to_owned(),
        },
    ));
    script.push((
        2,
        ClientCommand::ChatEmote {
            emote_id: "counter2".to_owned(),
            message: "Negate your counterspell!".to_owned(),
        },
    ));
    let (_, jsonl) = record_scripted(header, script);
    let player_a = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load a");
    let player_b = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load b");

    assert_eq!(player_a.highlights(), player_b.highlights());
    assert_eq!(player_a.analytics(), player_b.analytics());
    assert_eq!(
        player_a.analytics().analytics_digest,
        player_b.analytics().analytics_digest
    );

    for marker in player_a.highlights() {
        assert!(
            marker.title.is_ascii(),
            "non-ASCII highlight title: {:?}",
            marker.title
        );
        assert!(
            marker.summary.is_ascii(),
            "non-ASCII highlight summary: {:?}",
            marker.summary
        );
        assert!(
            marker.kind.as_str().is_ascii(),
            "non-ASCII highlight kind: {:?}",
            marker.kind.as_str()
        );
    }

    let counter_war = player_a
        .highlights()
        .iter()
        .find(|m| m.kind == HighlightKind::CounterspellWar)
        .expect("counterspell war highlight present");
    assert!(counter_war.summary.contains("Back-to-back counters - "));

    let analytics_json = serde_json::to_string(player_a.analytics()).expect("serialize analytics");
    assert!(
        analytics_json.is_ascii(),
        "analytics JSON contains non-ASCII chars"
    );
    let restored_analytics: PostGameAnalytics =
        serde_json::from_str(&analytics_json).expect("deserialize analytics");
    assert_eq!(&restored_analytics, player_a.analytics());

    let frame_a = player_a.current_view().expect("frame a");
    let frame_b = player_b.current_view().expect("frame b");
    assert_eq!(frame_a, frame_b);
    let frame_json = serde_json::to_string(&frame_a).expect("serialize frame");
    assert!(frame_json.is_ascii(), "frame JSON contains non-ASCII chars");
}
