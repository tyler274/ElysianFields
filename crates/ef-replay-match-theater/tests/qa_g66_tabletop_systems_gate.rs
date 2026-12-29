//! [G66.4] Cross-crate integration QA gate covering:
//! 1. Live `DedicatedCommanderServer` (`127.0.0.1:0`) 4-player TCP match `.efreplay` export
//!    -> `ef-replay-match-theater::ReplayTheaterPlayer` (including custom-deck header parity,
//!    forward/backward scrubbing, Fog-of-War perspective redaction, highlights, and 4x4 analytics).
//! 2. `ef-library-scry-tutor-ux` Scry / Surveil / Tutor / Cascade redaction & conservation gauntlet.
//! 3. `ef-tabletop-audio-haptics` 500-token + Storm-40 + Critical stingers stress test under
//!    10 ms ticking, hard 12-voice cap, Critical preemption, Wildfire OST crossfade, BGM ducking
//!    recovery, reduced haptics, and mute suppression.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedCommanderServer, DedicatedServerClient, DedicatedServerMsg,
    verify_efreplay_jsonl,
};
use ef_commander_live_session::{ClientCommand, DeckId};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_library_scry_tutor_ux::{
    CascadeHitChoice, CascadePhase, LibraryCard, LibraryInspectionKind, LibraryModalController,
    LibraryModalError, ModalCardSlot, ModalViewForSeat, ScryDestination, TutorDestination,
    TutorPredicate, TutorRevealPolicy,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_replay_match_theater::{
    HighlightKind, MAX_MATRIX_SEATS, PerspectiveMode, PlaybackControl, ReplayTheaterError,
    ReplayTheaterPlayer, TheaterFrameView, compute_analytics_digest,
};
use ef_tabletop_audio_haptics::{
    AccessibilityConfig, BPS_SCALE, DEFAULT_MAX_SIMULTANEOUS_VOICES, DirectorConfig, HsrPath,
    ManaColor, REDUCED_HAPTICS_CEILING_BPS, TabletopAudioEvent, TabletopAudioHapticsDirector,
    ThrottleReason, VoiceOutcome, VoicePriority,
};
use serde_json::Value;

const TEST_TIMEOUT: Duration = Duration::from_secs(5);

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50)) {
            if let Some(val) = pred(msg.clone()) {
                return val;
            }
            seen.push(format!("{msg:?}"));
        }
    }
    panic!("timed out waiting for expected message; seen: {seen:?}");
}

fn collect_object_ids(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if (k == "object_id" || k == "source_object_id")
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_object_ids(v, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_object_ids(item, out);
            }
        }
        _ => {}
    }
}

fn assert_frame_perspective_redaction(
    frame_idx: usize,
    omni: &TheaterFrameView,
    spectator: &TheaterFrameView,
    seat_views: &[TheaterFrameView],
) {
    assert_eq!(omni.seats.len(), 4);
    assert!(omni.legal_actions.is_none());

    let mut all_hand_ids: Vec<BTreeSet<u64>> = Vec::with_capacity(4);
    let mut all_library_ids = BTreeSet::new();

    for seat in &omni.seats {
        let hand = seat
            .hand_cards
            .as_ref()
            .expect("omniscient must reveal every hand");
        assert_eq!(hand.len(), seat.hand_count);
        let hand_set: BTreeSet<u64> = hand.iter().map(|c| c.object_id.0).collect();
        all_hand_ids.push(hand_set);

        let lib = seat
            .library_cards
            .as_ref()
            .expect("omniscient must reveal every library");
        assert_eq!(lib.len(), seat.library_count);
        for c in lib {
            let _ = all_library_ids.insert(c.object_id.0);
        }
    }

    // SpectatorPublic must never leak ANY hand or library object ID, nor legal_actions.
    assert!(spectator.legal_actions.is_none());
    let spec_json = serde_json::to_value(spectator).expect("spectator frame serializes");
    assert!(spec_json.get("legal_actions").is_none());
    let mut spec_exposed = BTreeSet::new();
    collect_object_ids(&spec_json, &mut spec_exposed);
    for (seat_idx, seat) in spectator.seats.iter().enumerate() {
        assert!(
            seat.hand_cards.is_none(),
            "frame {frame_idx}: spectator must hide seat {seat_idx} hand"
        );
        assert!(
            seat.library_cards.is_none(),
            "frame {frame_idx}: spectator must hide seat {seat_idx} library"
        );
        for hidden_id in &all_hand_ids[seat_idx] {
            assert!(
                !spec_exposed.contains(hidden_id)
                    && !spectator.visible_object_ids.contains(hidden_id),
                "frame {frame_idx}: spectator leaked seat {seat_idx} hand object {hidden_id}"
            );
        }
    }
    for hidden_lib_id in &all_library_ids {
        assert!(
            !spec_exposed.contains(hidden_lib_id)
                && !spectator.visible_object_ids.contains(hidden_lib_id),
            "frame {frame_idx}: spectator leaked library object {hidden_lib_id}"
        );
    }

    // Each Seat(s) view must reveal ONLY seat s's hand, hide all other hands, and hide all libraries.
    for (viewer_idx, view) in seat_views.iter().enumerate() {
        assert!(
            view.legal_actions.is_some(),
            "frame {frame_idx}: seat {viewer_idx} must receive its legal_actions"
        );
        let view_json = serde_json::to_value(view).expect("seat frame serializes");
        let mut exposed = BTreeSet::new();
        collect_object_ids(&view_json, &mut exposed);

        for (target_idx, seat) in view.seats.iter().enumerate() {
            assert!(
                seat.library_cards.is_none(),
                "frame {frame_idx}: seat {viewer_idx} must never see seat {target_idx} library"
            );
            if target_idx == viewer_idx {
                let own_hand = seat
                    .hand_cards
                    .as_ref()
                    .expect("viewer must see its own hand");
                assert_eq!(own_hand.len(), seat.hand_count);
                let own_ids: BTreeSet<u64> = own_hand.iter().map(|c| c.object_id.0).collect();
                assert_eq!(own_ids, all_hand_ids[viewer_idx]);
            } else {
                assert!(
                    seat.hand_cards.is_none(),
                    "frame {frame_idx}: seat {viewer_idx} must hide seat {target_idx} hand"
                );
                for hidden_id in &all_hand_ids[target_idx] {
                    assert!(
                        !exposed.contains(hidden_id)
                            && !view.visible_object_ids.contains(hidden_id),
                        "frame {frame_idx}: seat {viewer_idx} leaked seat {target_idx} hand object {hidden_id}"
                    );
                }
            }
        }
        for hidden_lib_id in &all_library_ids {
            assert!(
                !exposed.contains(hidden_lib_id)
                    && !view.visible_object_ids.contains(hidden_lib_id),
                "frame {frame_idx}: seat {viewer_idx} leaked library object {hidden_lib_id}"
            );
        }
    }
}

#[test]
fn live_four_player_tcp_match_efreplay_to_replay_theater_pipeline() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind server");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");
    let mut p2 = DedicatedServerClient::connect(addr).expect("p2");
    let mut p3 = DedicatedServerClient::connect(addr).expect("p3");

    p0.create_room(CreateRoomRequest {
        name: "G66 Live Theater Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Stelle".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(0x6600_2026_CAFE_0001),
    })
    .expect("create room");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, seat, .. } => {
            assert_eq!(seat, 0);
            Some(room_id)
        }
        _ => None,
    });

    for (client, name, deck, expected_seat) in [
        (&mut p1, "March 7th", DeckId::BelobogCitadel, 1u8),
        (&mut p2, "Dan Heng", DeckId::XianzhouLuofu, 2u8),
        (&mut p3, "Kafka", DeckId::PenaconyReverie, 3u8),
    ] {
        client
            .join_room(room_id.clone(), name, None, deck, None)
            .expect("join room");
        let seat = wait_for(client, |m| match m {
            DedicatedServerMsg::JoinedRoom { seat, .. } => Some(seat),
            _ => None,
        });
        assert_eq!(seat, expected_seat);
        client.set_ready(true).expect("ready");
    }

    p0.update_rule0(LobbyRulesetOverride {
        starting_life_override: Some(35),
        custom_label: Some("G66 QA Fast Pod".to_owned()),
        ..LobbyRulesetOverride::none()
    })
    .expect("update rule0");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::Rule0Updated { .. } => Some(()),
        _ => None,
    });

    // Disable smart auto-pass so the test deterministically drives manual PassPriority.
    for client in [&mut p0, &mut p1, &mut p2, &mut p3] {
        client
            .set_auto_pass_no_moves(false)
            .expect("disable auto_pass_no_moves");
    }
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.len() == 4 && lobby.seats.iter().all(|s| !s.auto_pass_no_moves) =>
        {
            Some(())
        }
        _ => None,
    });

    p0.start_match().expect("start match");
    for client in [&mut p0, &mut p1, &mut p2, &mut p3] {
        wait_for(client, |m| match m {
            DedicatedServerMsg::MatchStarted { .. } => Some(()),
            _ => None,
        });
    }

    // All 4 real TCP clients keep their opening hands.
    for client in [&mut p0, &mut p1, &mut p2, &mut p3] {
        client
            .submit_command(ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            })
            .expect("keep hand");
    }
    let p0_snap = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.seats.iter().all(|s| s.has_kept_hand) =>
        {
            Some(snapshot)
        }
        _ => None,
    });

    // If seat 0 has a playable land in its opening hand, play it for richer analytics.
    if let Some(land_action) = p0_snap
        .legal_actions
        .iter()
        .find(|a| matches!(a.command, ClientCommand::PlayLand { .. }))
    {
        p0.submit_command(land_action.command.clone())
            .expect("play land");
        wait_for(&mut p0, |m| match m {
            DedicatedServerMsg::PlayerSnapshot { .. } => Some(()),
            _ => None,
        });
    }

    // Advance one priority window so multiple real gameplay records exist.
    p0.submit_command(ClientCommand::PassPriority)
        .expect("pass priority");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { .. } => Some(()),
        _ => None,
    });

    // Trigger a live raccoon betrayal emote callout for highlight verification.
    p1.submit_command(ClientCommand::ChatEmote {
        emote_id: "raccoon_betrayal".to_owned(),
        message: "Raccoon betrayal triggered over the loot vault!".to_owned(),
    })
    .expect("emote");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot
                .recent_emotes
                .iter()
                .any(|e| e.emote_id == "raccoon_betrayal") =>
        {
            Some(())
        }
        _ => None,
    });

    // Seats 1, 2, 3 concede sequentially so the live match finishes with winner seat 0.
    for client in [&mut p1, &mut p2, &mut p3] {
        client
            .submit_command(ClientCommand::Concede)
            .expect("concede");
        wait_for(client, |m| match m {
            DedicatedServerMsg::PlayerSnapshot { .. } => Some(()),
            _ => None,
        });
    }
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. } if snapshot.winner.is_some() => {
            Some(())
        }
        _ => None,
    });

    // Export the exact live `.efreplay` JSONL transcript over TCP.
    p0.request_replay().expect("request replay");
    let (live_jsonl, record_count, server_final_digest) = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    });
    assert!(
        record_count >= 9,
        "expected >=9 recorded commands, got {record_count}"
    );

    // 1. Server's own verifier must accept the live transcript.
    let server_report = verify_efreplay_jsonl(&live_jsonl).expect("server verify efreplay");
    assert!(
        server_report.verified,
        "server verify failed: {:?}",
        server_report.error
    );
    assert_eq!(server_report.commands_replayed, record_count);
    assert_eq!(server_report.actual_final_digest, server_final_digest);

    // 2. Load the EXACT live JSONL string into ReplayTheaterPlayer (100% wire compatibility).
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl_with_interval(&live_jsonl, 4)
        .expect("ReplayTheaterPlayer must accept live server .efreplay JSONL");
    assert_eq!(player.max_frame(), record_count);
    assert_eq!(
        player
            .keyframe(player.max_frame())
            .expect("final keyframe")
            .state_digest,
        server_final_digest
    );

    // 3. Scrub forward across EVERY frame and audit ALL 6 perspectives at every frame.
    for frame in 0..=player.max_frame() {
        let target = if frame == 0 {
            player.scrub_to_frame(0).expect("scrub 0")
        } else {
            assert!(player.step_forward().expect("step forward"));
            player.current_frame()
        };
        assert_eq!(target, frame);
        let expected_digest = player.keyframe(frame).expect("kf").state_digest;
        assert_eq!(player.current_state_digest(), expected_digest);

        let omni = player
            .view_frame(frame, PerspectiveMode::Omniscient)
            .expect("omniscient view");
        let spectator = player
            .view_frame(frame, PerspectiveMode::SpectatorPublic)
            .expect("spectator view");
        let seat_views: Vec<TheaterFrameView> = (0..4u8)
            .map(|s| {
                player
                    .view_frame(frame, PerspectiveMode::Seat(s))
                    .expect("seat view")
            })
            .collect();
        assert_frame_perspective_redaction(frame, &omni, &spectator, &seat_views);
    }

    // 4. Scrub backward across EVERY frame and confirm bit-exact digest parity + bounded replay steps.
    for frame in (0..player.max_frame()).rev() {
        assert!(player.step_backward().expect("step backward"));
        assert_eq!(player.current_frame(), frame);
        assert!(
            player.last_replay_steps() < player.checkpoint_interval(),
            "backward scrub exceeded checkpoint interval bound"
        );
        let expected_digest = player.keyframe(frame).expect("kf").state_digest;
        assert_eq!(player.current_state_digest(), expected_digest);
    }

    // 5. Verify highlight bookmarks and jump-to-highlight control.
    let highlight_kinds: BTreeSet<HighlightKind> =
        player.highlights().iter().map(|h| h.kind).collect();
    assert!(
        highlight_kinds.contains(&HighlightKind::Rule0Override),
        "expected Rule0Override highlight, got {highlight_kinds:?}"
    );
    assert!(
        highlight_kinds.contains(&HighlightKind::RaccoonBetrayal),
        "expected RaccoonBetrayal highlight, got {highlight_kinds:?}"
    );
    assert!(
        highlight_kinds.contains(&HighlightKind::PlayerEliminated),
        "expected PlayerEliminated highlight, got {highlight_kinds:?}"
    );
    for idx in 0..player.highlights().len() {
        let marker_start = player.highlights()[idx].start_frame;
        let outcome = player
            .apply_control(PlaybackControl::JumpToHighlight { idx })
            .expect("jump to highlight");
        assert_eq!(outcome.frame_idx, marker_start);
    }

    // 6. Verify 4x4 commander analytics matrix, life curve, eliminations, and digest determinism.
    let analytics = player.analytics();
    assert_eq!(analytics.seats.len(), 4);
    assert_eq!(analytics.winner_seat, Some(0));
    assert_eq!(analytics.total_commands, record_count);
    assert_eq!(analytics.commander_damage_matrix.seats, vec![0, 1, 2, 3]);
    assert_eq!(
        analytics.commander_damage_matrix.damage.len(),
        MAX_MATRIX_SEATS
    );
    for row in &analytics.commander_damage_matrix.damage {
        assert_eq!(row.len(), MAX_MATRIX_SEATS);
    }
    assert!(!analytics.life_curve.is_empty());
    for pt in &analytics.life_curve[0].lives {
        assert_eq!(
            pt.life, 35,
            "Rule-0 starting life should be reflected in life curve"
        );
    }
    assert!(analytics.seats[0].is_winner);
    for seat_idx in 1..4 {
        assert!(!analytics.seats[seat_idx].is_winner);
        assert!(analytics.seats[seat_idx].eliminated_on_turn.is_some());
    }
    let digest_a = compute_analytics_digest(analytics);
    let player_reloaded = ReplayTheaterPlayer::from_efreplay_jsonl(&live_jsonl).expect("reload");
    assert_eq!(
        digest_a,
        compute_analytics_digest(player_reloaded.analytics())
    );

    // 7. Fail-closed verification on tampered digest inside live transcript.
    let mut lines: Vec<String> = live_jsonl.lines().map(str::to_owned).collect();
    let last = lines.len() - 1;
    let mut footer_val: Value = serde_json::from_str(&lines[last]).expect("footer json");
    let orig = footer_val["final_digest"].as_u64().expect("digest u64");
    footer_val["final_digest"] = Value::from(orig ^ 0x55aa_u64);
    lines[last] = serde_json::to_string(&footer_val).expect("re-encode footer");
    let tampered = format!("{}\n", lines.join("\n"));
    assert!(matches!(
        ReplayTheaterPlayer::from_efreplay_jsonl(&tampered),
        Err(ReplayTheaterError::FooterMismatch(_))
    ));

    server.shutdown();
}

#[test]
fn live_custom_deck_efreplay_round_trips_through_replay_theater() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind server");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    // Valid 100-card Commander custom deck (unlimited basic Plains + offline catalog commander).
    let custom_deck = DeckList {
        name: Some("G66 Custom Atraxa Plains".to_owned()),
        commander: vec![DeckEntry::new(1, "Atraxa, Praetors' Voice")],
        companion: Vec::new(),
        deck: vec![DeckEntry::new(99, "Plains")],
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    };

    host.create_room(CreateRoomRequest {
        name: "G66 Custom Deck Replay".to_owned(),
        format: FormatId::Commander,
        max_seats: 2,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: Some(custom_deck),
        seed: Some(0x6600_2026_0000_C0DE),
    })
    .expect("create custom deck room");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    host.set_bot_seat(
        1,
        true,
        Some("Bot".to_owned()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("set bot");
    host.start_match().expect("start");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    host.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("keep");
    host.submit_command(ClientCommand::Concede)
        .expect("concede");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. } if snapshot.winner.is_some() => {
            Some(())
        }
        _ => None,
    });

    host.request_replay().expect("request replay");
    let (jsonl, record_count, final_digest) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    });
    assert!(
        jsonl.contains("\"custom_decks\""),
        "expected custom_decks header field"
    );

    let server_report = verify_efreplay_jsonl(&jsonl).expect("server verify custom deck replay");
    assert!(
        server_report.verified,
        "server verify failed: {:?}",
        server_report.error
    );

    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl)
        .expect("ReplayTheaterPlayer must reconstruct custom_decks identically");
    assert_eq!(player.max_frame(), record_count);
    assert_eq!(
        player
            .keyframe(record_count)
            .expect("final kf")
            .state_digest,
        final_digest
    );
    let omni_end = player
        .view_frame(record_count, PerspectiveMode::Omniscient)
        .expect("omni end");
    assert_eq!(
        omni_end.seats[0].command_zone[0].name,
        "Atraxa, Praetors' Voice"
    );

    server.shutdown();
}

fn sample_library() -> Vec<LibraryCard> {
    use ef_library_scry_tutor_ux::{CardColor, CardType};
    vec![
        LibraryCard::basic_land("c1", "Plains Alpha", "Plains"),
        LibraryCard::spell(
            "c2",
            "Lightning Helix Secret",
            2,
            "{R}{W}",
            vec![CardType::Instant],
            vec![CardColor::Red, CardColor::White],
        ),
        LibraryCard::basic_land("c3", "Mountain Beta", "Mountain"),
        LibraryCard::spell(
            "c4",
            "Astral Sol Ring",
            1,
            "{1}",
            vec![CardType::Artifact],
            vec![CardColor::Colorless],
        ),
        LibraryCard::spell(
            "c5",
            "Apex Horizon Titan",
            6,
            "{4}{R}{G}",
            vec![CardType::Creature],
            vec![CardColor::Red, CardColor::Green],
        )
        .with_subtypes(vec!["Giant"])
        .with_pt("6/6"),
        LibraryCard::spell(
            "c6",
            "Starlight Opt",
            1,
            "{U}",
            vec![CardType::Instant],
            vec![CardColor::Blue],
        ),
        LibraryCard::spell(
            "c7",
            "Celestial Wrath",
            4,
            "{2}{W}{W}",
            vec![CardType::Sorcery],
            vec![CardColor::White],
        ),
        LibraryCard::spell(
            "c8",
            "Comet Express Engine",
            7,
            "{5}{U}{R}",
            vec![CardType::Artifact, CardType::Creature],
            vec![CardColor::Blue, CardColor::Red],
        ),
    ]
}

fn assert_no_card_leaks(serialized: &Value, secret_cards: &[LibraryCard], context: &str) {
    let text = serde_json::to_string(serialized).expect("json string");
    for card in secret_cards {
        assert!(
            !text.contains(&card.card_id),
            "{context}: leaked card_id {}",
            card.card_id
        );
        assert!(
            !text.contains(&card.name),
            "{context}: leaked card name {}",
            card.name
        );
    }
}

#[test]
fn scry_surveil_tutor_cascade_redaction_and_conservation_gauntlet() {
    let mut controller = LibraryModalController::new();
    let owner = 0u8;
    let opponents = [1u8, 2u8, 3u8];
    let library = sample_library();

    // 1. SCRY 4: reorder top + bottom 2, verify strict opponent redaction + exact conservation.
    let scry_cards = library[0..4].to_vec();
    let scry_expected_ids: BTreeSet<String> =
        scry_cards.iter().map(|c| c.card_id.clone()).collect();
    controller
        .open_scry(owner, "Trailblaze Foresight", scry_cards.clone())
        .expect("open scry");
    {
        let m = controller.scry_surveil_mut().expect("scry mut");
        m.move_to_secondary("c1", None).expect("bottom c1");
        m.move_to_secondary("c3", Some(0)).expect("bottom c3 at 0");
        m.move_top_up("c4").expect("promote c4");
        m.validate_conservation().expect("scry conserved");
    }
    for opp in opponents {
        let view = match controller.view_for_seat(opp).expect("opp scry view") {
            ModalViewForSeat::ScrySurveil(v) => v,
            other => panic!("expected ScrySurveil view, got {other:?}"),
        };
        assert!(!view.is_owner);
        assert_eq!(view.secondary_destination, ScryDestination::BottomOfLibrary);
        assert!(
            view.top_slots
                .iter()
                .all(|s| matches!(s, ModalCardSlot::Hidden { .. }))
        );
        assert!(
            view.secondary_slots
                .iter()
                .all(|s| matches!(s, ModalCardSlot::Hidden { .. }))
        );
        let val = serde_json::to_value(&view).expect("scry view json");
        assert_no_card_leaks(&val, &scry_cards, "scry opponent view");
    }
    let scry_out = controller.commit_scry_surveil().expect("commit scry");
    assert_eq!(scry_out.kind, LibraryInspectionKind::Scry);
    assert_eq!(
        scry_out.top_cards.len() + scry_out.bottom_or_graveyard_cards.len(),
        4
    );
    let scry_actual_ids: BTreeSet<String> = scry_out
        .top_cards
        .iter()
        .chain(scry_out.bottom_or_graveyard_cards.iter())
        .map(|c| c.card_id.clone())
        .collect();
    assert_eq!(scry_actual_ids, scry_expected_ids);
    assert_eq!(scry_out.top_cards[0].card_id, "c4");
    assert_eq!(scry_out.bottom_or_graveyard_cards[0].card_id, "c3");
    assert_no_card_leaks(
        &serde_json::to_value(&scry_out.public_log).expect("log json"),
        &scry_cards,
        "scry public log",
    );

    // 2. SURVEIL 4: send 2 to graveyard, verify destination + redaction + exact conservation.
    let surveil_cards = library[4..8].to_vec();
    let surveil_expected_ids: BTreeSet<String> =
        surveil_cards.iter().map(|c| c.card_id.clone()).collect();
    controller
        .open_surveil(owner, "Quantum Scan", surveil_cards.clone())
        .expect("open surveil");
    {
        let m = controller.scry_surveil_mut().expect("surveil mut");
        m.move_to_secondary("c5", None).expect("graveyard c5");
        m.move_to_secondary("c7", None).expect("graveyard c7");
        m.reorder_top(1, 0).expect("swap top");
        m.validate_conservation().expect("surveil conserved");
    }
    for opp in opponents {
        let view = match controller.view_for_seat(opp).expect("opp surveil view") {
            ModalViewForSeat::ScrySurveil(v) => v,
            other => panic!("expected ScrySurveil view, got {other:?}"),
        };
        assert_eq!(view.secondary_destination, ScryDestination::Graveyard);
        assert_no_card_leaks(
            &serde_json::to_value(&view).expect("surveil view json"),
            &surveil_cards,
            "surveil opponent view",
        );
    }
    let surveil_out = controller.commit_scry_surveil().expect("commit surveil");
    assert_eq!(surveil_out.kind, LibraryInspectionKind::Surveil);
    assert_eq!(
        surveil_out.secondary_destination,
        ScryDestination::Graveyard
    );
    let surveil_actual_ids: BTreeSet<String> = surveil_out
        .top_cards
        .iter()
        .chain(surveil_out.bottom_or_graveyard_cards.iter())
        .map(|c| c.card_id.clone())
        .collect();
    assert_eq!(surveil_actual_ids, surveil_expected_ids);
    assert_no_card_leaks(
        &serde_json::to_value(&surveil_out.public_log).expect("log json"),
        &surveil_cards,
        "surveil public log",
    );

    // 3a. TUTOR (AnyCard, hidden): CR 701.19b forbids FailToFind; opponent sees zero cards.
    controller
        .open_tutor(
            owner,
            "Stellaron Contract",
            library.clone(),
            TutorPredicate::AnyCard,
            TutorDestination::Hand,
            false,
        )
        .expect("open hidden tutor");
    assert!(matches!(
        controller.commit_tutor_fail_to_find(),
        Err(LibraryModalError::FailToFindNotAllowed)
    ));
    controller
        .tutor_mut()
        .expect("tutor mut")
        .select_card("c2")
        .expect("select c2");
    for opp in opponents {
        let view = match controller.view_for_seat(opp).expect("opp tutor view") {
            ModalViewForSeat::TutorSearch(v) => v,
            other => panic!("expected TutorSearch view, got {other:?}"),
        };
        assert_eq!(view.reveal_policy, TutorRevealPolicy::KeepHidden);
        assert!(!view.can_fail_to_find);
        assert!(view.filter.is_none());
        assert!(view.candidates.is_empty());
        assert!(view.selected_card_ids.is_empty());
        assert_no_card_leaks(
            &serde_json::to_value(&view).expect("tutor view json"),
            &library,
            "hidden tutor opponent view",
        );
    }
    let tutor_hidden_out = controller.commit_tutor_pick().expect("commit hidden tutor");
    assert!(tutor_hidden_out.requires_shuffle);
    assert!(tutor_hidden_out.revealed_cards.is_empty());
    assert_eq!(
        tutor_hidden_out.selected_cards.len() + tutor_hidden_out.remaining_library.len(),
        library.len()
    );
    assert_no_card_leaks(
        &serde_json::to_value(&tutor_hidden_out.public_log).expect("tutor log"),
        &library,
        "hidden tutor public log",
    );

    // 3b. TUTOR (BasicLand, revealed): reveals pick in public log while hiding rest of library.
    controller
        .open_tutor(
            owner,
            "Evolving Horizon",
            library.clone(),
            TutorPredicate::BasicLand,
            TutorDestination::BattlefieldTapped,
            true,
        )
        .expect("open revealed tutor");
    controller
        .tutor_mut()
        .expect("tutor mut")
        .select_card("c3")
        .expect("select basic land c3");
    for opp in opponents {
        let view = match controller.view_for_seat(opp).expect("opp tutor view") {
            ModalViewForSeat::TutorSearch(v) => v,
            other => panic!("expected TutorSearch view, got {other:?}"),
        };
        assert_eq!(view.reveal_policy, TutorRevealPolicy::RevealToOpponents);
        assert!(view.can_fail_to_find);
        assert!(view.candidates.is_empty());
        assert_no_card_leaks(
            &serde_json::to_value(&view).expect("tutor view json"),
            &library,
            "revealed tutor opponent view before commit",
        );
    }
    let tutor_rev_out = controller
        .commit_tutor_pick()
        .expect("commit revealed tutor");
    assert_eq!(tutor_rev_out.revealed_cards.len(), 1);
    assert_eq!(tutor_rev_out.revealed_cards[0].card_id, "c3");
    assert!(tutor_rev_out.public_log.message.contains("Mountain Beta"));
    let unpicked: Vec<LibraryCard> = library
        .iter()
        .filter(|c| c.card_id != "c3")
        .cloned()
        .collect();
    assert_no_card_leaks(
        &serde_json::to_value(&tutor_rev_out.public_log).expect("log"),
        &unpicked,
        "revealed tutor public log unpicked cards",
    );

    // 3c. TUTOR (constrained FailToFind per CR 701.19b).
    controller
        .open_tutor(
            owner,
            "Dragon Call",
            library.clone(),
            TutorPredicate::SubtypeIs {
                subtype: "Dragon".to_owned(),
            },
            TutorDestination::Hand,
            true,
        )
        .expect("open fail-to-find tutor");
    let ftf_out = controller
        .commit_tutor_fail_to_find()
        .expect("commit fail to find");
    assert!(ftf_out.failed_to_find);
    assert!(ftf_out.requires_shuffle);
    assert!(ftf_out.selected_cards.is_empty());
    assert_eq!(ftf_out.remaining_library.len(), library.len());

    // 4. CASCADE (MV 5): flip sequentially, verify unrevealed deck stays redacted, assert conservation.
    let cascade_lib = vec![
        library[0].clone(), // land (skip)
        library[4].clone(), // MV 6 creature (skip)
        library[1].clone(), // MV 2 instant (HIT!)
        library[7].clone(), // remains unrevealed
        library[6].clone(), // remains unrevealed
    ];
    let unrevealed_tail = cascade_lib[3..5].to_vec();
    let expected_cascade_ids: BTreeSet<String> =
        cascade_lib.iter().map(|c| c.card_id.clone()).collect();

    controller
        .open_cascade(
            owner,
            "Apex Express Cascade",
            5,
            cascade_lib.clone(),
            0xC45C_ADE1,
        )
        .expect("open cascade");
    {
        let m = controller.cascade_mut().expect("cascade mut");
        let _ = m.reveal_next().expect("flip land");
        assert_eq!(m.phase, CascadePhase::Revealing);
        let _ = m.reveal_next().expect("flip mv 6");
        assert_eq!(m.phase, CascadePhase::Revealing);
        let hit = m.reveal_next().expect("flip mv 2").expect("hit card");
        assert_eq!(hit.card_id, "c2");
        assert_eq!(m.phase, CascadePhase::AwaitingChoice);
    }
    for seat in [0u8, 1u8, 2u8, 3u8] {
        let view = match controller.view_for_seat(seat).expect("cascade view") {
            ModalViewForSeat::CascadeReveal(v) => v,
            other => panic!("expected CascadeReveal view, got {other:?}"),
        };
        assert_eq!(view.revealed_strip.len(), 3);
        assert_eq!(view.remaining_deck_count, 2);
        assert!(view.can_cast_hit);
        assert_no_card_leaks(
            &serde_json::to_value(&view).expect("cascade json"),
            &unrevealed_tail,
            "cascade unrevealed library",
        );
    }
    let cascade_out = controller
        .resolve_cascade(CascadeHitChoice::CastWithoutPayingManaCost)
        .expect("resolve cascade cast");
    assert_eq!(
        cascade_out.cast_card.as_ref().expect("cast card").card_id,
        "c2"
    );
    assert_eq!(cascade_out.bottom_cards.len(), 2);
    assert_eq!(cascade_out.remaining_library.len(), 2);
    let actual_cascade_ids: BTreeSet<String> = cascade_out
        .cast_card
        .iter()
        .chain(cascade_out.bottom_cards.iter())
        .chain(cascade_out.remaining_library.iter())
        .map(|c| c.card_id.clone())
        .collect();
    assert_eq!(actual_cascade_ids, expected_cascade_ids);

    // Second Cascade with Decline preserves exact conservation and public log integrity.
    controller
        .open_cascade(owner, "Apex Express Cascade", 5, cascade_lib, 0xC45C_ADE2)
        .expect("open cascade decline");
    let _ = controller
        .cascade_mut()
        .expect("mut")
        .reveal_until_hit()
        .expect("reveal");
    let decline_out = controller
        .resolve_cascade(CascadeHitChoice::Decline)
        .expect("resolve decline");
    assert!(decline_out.cast_card.is_none());
    assert_eq!(decline_out.bottom_cards.len(), 3);
    assert_eq!(decline_out.remaining_library.len(), 2);
    assert!(!controller.is_open());
    assert_eq!(controller.public_log().len(), 7);
}

fn build_stress_event_stream() -> Vec<(u64, TabletopAudioEvent)> {
    let mana_colors = ManaColor::all();
    let mut events = Vec::with_capacity(543);
    let mut t = 0u64;

    // 500 rapid token events on a 10 ms cadence (mixing Low/Normal/High foley & WUBRG+C chimes).
    for i in 0..500u64 {
        let color = mana_colors[(i as usize) % mana_colors.len()];
        let ev = match i % 4 {
            0 => TabletopAudioEvent::CardHoverRustle,
            1 => TabletopAudioEvent::HandFanFlick,
            2 => TabletopAudioEvent::ManaTapChime { color },
            _ => TabletopAudioEvent::LandDropThud { color },
        };
        events.push((t, ev));

        // Inject 40 storm events evenly across the burst, including Critical stingers mid-storm.
        if i % 12 == 0 && (i / 12) < 40 {
            let storm_idx = i / 12;
            let mv = u16::try_from((storm_idx % 8) + 1).unwrap_or(1);
            events.push((
                t,
                TabletopAudioEvent::SpellCastWhoosh {
                    mv,
                    instant: storm_idx % 2 == 0,
                },
            ));
        }
        if i == 120 {
            events.push((
                t,
                TabletopAudioEvent::CommanderSummonFanfare {
                    hsr_path: HsrPath::Trailblaze,
                },
            ));
        }
        if i == 240 {
            events.push((
                t,
                TabletopAudioEvent::BossPhaseTransition {
                    boss_id: "cocolia".to_owned(),
                    phase_index: 2,
                    ost_stem: "wildfire_vocal".to_owned(),
                },
            ));
        }
        if i == 360 {
            events.push((t, TabletopAudioEvent::RaccoonBetrayalSiren));
        }

        t = t.saturating_add(10);
    }

    events
}

#[test]
fn stress_500_tokens_storm_40_audio_and_haptics_director() {
    let events = build_stress_event_stream();
    assert_eq!(events.len(), 543);

    // 1. Full stress run under strict 10 ms tick assertions.
    let mut director = TabletopAudioHapticsDirector::new(DirectorConfig::default())
        .expect("default director config valid");
    let mut critical_outcomes = Vec::new();
    let mut saw_wildfire_crossfade_mid_flight = false;

    for (ts, ev) in &events {
        let report = director.trigger(*ts, ev).expect("trigger event");
        assert!(
            director.active_voices().len() <= DEFAULT_MAX_SIMULTANEOUS_VOICES,
            "voice cap exceeded at t={ts}ms: {}",
            director.active_voices().len()
        );
        assert!(report.active_voices <= DEFAULT_MAX_SIMULTANEOUS_VOICES);

        if report.priority == VoicePriority::Critical {
            critical_outcomes.push((report.kind, report.outcome));
        }
        if let Some(cf) = director.ost_crossfade()
            && cf.to_stem == "wildfire_vocal"
            && cf.progress_bps < BPS_SCALE
        {
            saw_wildfire_crossfade_mid_flight = true;
        }
    }

    // All 3 Critical stingers (Commander Fanfare, Boss Phase Wildfire, Betrayal Siren) must play.
    assert_eq!(critical_outcomes.len(), 3);
    for (kind, outcome) in &critical_outcomes {
        assert!(
            matches!(
                outcome,
                VoiceOutcome::Played { .. } | VoiceOutcome::Coalesced { .. }
            ),
            "critical event {kind:?} was throttled: {outcome:?}"
        );
    }
    assert!(saw_wildfire_crossfade_mid_flight);
    assert_eq!(director.active_ost_stem(), Some("wildfire_vocal"));

    // Tick through cooldown tail on 10 ms steps verifying voice cap, crossfade completion,
    // and full BGM duck recovery back to 10_000 bps.
    let end_ms = director.now_ms() + 6_000;
    let mut t = director.now_ms() + 10;
    while t <= end_ms {
        director.advance_to(t).expect("advance 10ms tick");
        assert!(
            director.active_voices().len() <= DEFAULT_MAX_SIMULTANEOUS_VOICES,
            "voice cap exceeded during cooldown at t={t}ms"
        );
        t += 10;
    }

    let snap = director.snapshot();
    assert_eq!(
        snap.max_simultaneous_voices,
        DEFAULT_MAX_SIMULTANEOUS_VOICES
    );
    assert!(snap.peak_active_voices <= DEFAULT_MAX_SIMULTANEOUS_VOICES);
    assert_eq!(snap.active_voices.len(), 0);
    assert!(
        snap.bgm_duck_bps == BPS_SCALE,
        "BGM duck failed to recover cleanly: {} bps",
        snap.bgm_duck_bps
    );
    assert!(
        director.min_bgm_duck_bps() <= director.config().siren_duck_bps,
        "expected ducking down to <= {} bps, got {}",
        director.config().siren_duck_bps,
        director.min_bgm_duck_bps()
    );
    assert_eq!(
        director.ost_crossfade().expect("crossfade").progress_bps,
        BPS_SCALE
    );

    // 2. Determinism check: identical event stream yields identical FNV-1a digest.
    let mut replay_director =
        TabletopAudioHapticsDirector::new(DirectorConfig::default()).expect("default config");
    for (ts, ev) in &events {
        let _ = replay_director.trigger(*ts, ev).expect("replay trigger");
    }
    replay_director.advance_to(end_ms).expect("replay cooldown");
    assert_eq!(replay_director.digest_fnv1a64(), snap.digest_fnv1a64);

    // 3. Explicit Critical preemption test when all 12 voice slots are saturated with Low/Normal voices.
    let mut preempt_dir = TabletopAudioHapticsDirector::new(DirectorConfig {
        coalesce_window_override_ms: Some(0),
        ..DirectorConfig::default()
    })
    .expect("config");
    for i in 0..12u64 {
        let r = preempt_dir
            .trigger(i, &TabletopAudioEvent::CardHoverRustle)
            .expect("fill slot");
        assert!(matches!(r.outcome, VoiceOutcome::Played { .. }));
    }
    assert_eq!(preempt_dir.active_voices().len(), 12);
    let preempt_report = preempt_dir
        .trigger(
            12,
            &TabletopAudioEvent::CommanderSummonFanfare {
                hsr_path: HsrPath::Destruction,
            },
        )
        .expect("critical preempt");
    assert!(matches!(
        preempt_report.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: Some(_),
            ..
        }
    ));
    assert_eq!(preempt_dir.active_voices().len(), 12);
    assert!(preempt_dir.snapshot().total_preempted >= 1);

    // 4. Reduced-haptics toggle clamps all emitted pulses <= REDUCED_HAPTICS_CEILING_BPS.
    let mut reduced_dir = TabletopAudioHapticsDirector::new(DirectorConfig {
        accessibility: AccessibilityConfig {
            reduced_haptics: true,
            ..AccessibilityConfig::default()
        },
        ..DirectorConfig::default()
    })
    .expect("reduced config");
    let mut reduced_pulses = 0usize;
    for (ts, ev) in &events {
        let report = reduced_dir.trigger(*ts, ev).expect("reduced trigger");
        if let Some(p) = report.haptic {
            reduced_pulses += 1;
            assert!(p.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
            assert!(p.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
        }
    }
    assert!(reduced_pulses > 0);

    // 5. Mute toggle suppresses BOTH voices and haptics while keeping OST stem state synced.
    let mut muted_dir = TabletopAudioHapticsDirector::new(DirectorConfig {
        accessibility: AccessibilityConfig {
            muted: true,
            ..AccessibilityConfig::default()
        },
        ..DirectorConfig::default()
    })
    .expect("muted config");
    for (ts, ev) in &events {
        let report = muted_dir.trigger(*ts, ev).expect("muted trigger");
        assert!(matches!(
            report.outcome,
            VoiceOutcome::Throttled {
                reason: ThrottleReason::Muted
            }
        ));
        assert!(report.haptic.is_none());
        assert_eq!(report.active_voices, 0);
    }
    assert_eq!(muted_dir.active_ost_stem(), Some("wildfire_vocal"));
}
