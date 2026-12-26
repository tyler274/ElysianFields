//! Integration tests for `ef-replay-theater-format`.

use ef_mtg_corpus::{DEFAULT_CORPUS_SEED, MultiplayerFormat};
use ef_net_transport::SERVER_SEAT_ID;
use ef_replay_theater_format::{
    CommentaryMarker, CommentaryRole, CommentaryTrack, REPLAY_HEADER_LEN, REPLAY_MAGIC,
    REPLAY_SCHEMA_VERSION, ReplayArchiveBuilder, ReplayArchiveV1, ReplayDelta, ReplayDeltaKind,
    ReplayHeader, ReplayScrubber, ReplaySeat, ReplayState, ReplayTheaterError, ReplayTheaterReport,
    ReplayViewScope, SeatState, compute_archive_digest, full_replay_to_tick, redact_state,
    run_replay_theater_showcase, run_replay_theater_showcase_json, validate_replay_actor,
    validate_schema_version, verify_all_ticks_seek_parity, verify_no_hidden_leak,
};
use ef_spectator_broadcast_ui::{MomentKind, SpectatorOverlayMode, TOTAL_WIN_PROB_BPS};
use ef_stage3d_theater_player::{CameraShotKind, PlaybackSpeedMode};

fn build_sample_archive(frame_count: usize, keyframe_interval: u32) -> ReplayArchiveV1 {
    let seats = (0..4u8)
        .map(|seat_id| ReplaySeat {
            seat_id,
            display_name: format!("Player {seat_id}"),
            commander_name: Some(format!("Commander {seat_id}")),
            team_id: None,
        })
        .collect();

    let initial_seats = (0..4u8)
        .map(|seat_id| SeatState {
            seat_id,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec![
                format!("HiddenHand_{seat_id}_A"),
                format!("HiddenHand_{seat_id}_B"),
            ],
            library: (0..8)
                .map(|idx| format!("SecretLib_{seat_id}_{idx}"))
                .collect(),
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec![format!("HiddenExile_{seat_id}")],
            command_zone: vec![format!("Commander {seat_id}")],
            eliminated: false,
        })
        .collect();

    let initial_state = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "start".to_owned(),
        stack: vec![],
        seats: initial_seats,
        music_state_hint: Some("explore".to_owned()),
        camera_shot: Some(CameraShotKind::EstablishingWide),
        win_prob_bps: Vec::new(),
    };

    let mut builder = ReplayArchiveBuilder::new(
        "test-commander-replay",
        MultiplayerFormat::FreeForAllCommander,
        DEFAULT_CORPUS_SEED,
        keyframe_interval,
        seats,
        initial_state,
    )
    .expect("builder init")
    .with_metadata("suite", "integration");

    for idx in 0..frame_count {
        let seat_id = (idx % 4) as u8;
        let tick = ((idx + 1) as u64) * 10;
        let seq = (idx + 1) as u64;
        let mut ops = vec![
            ReplayDeltaKind::LifeChange {
                seat_id: (seat_id + 1) % 4,
                delta: -1,
            },
            ReplayDeltaKind::AdvanceTurn {
                next_seat: seat_id,
                turn_number: (idx / 4) as u32 + 1,
                phase_label: if idx % 2 == 0 {
                    "main_1".to_owned()
                } else {
                    "combat".to_owned()
                },
            },
        ];
        if idx % 3 == 0 {
            ops.push(ReplayDeltaKind::DrawCard {
                seat_id,
                card: format!("SecretLib_{seat_id}_{}", (idx / 4) % 8),
            });
        }
        if idx % 5 == 0 {
            ops.push(ReplayDeltaKind::PlayPublicCard {
                seat_id,
                card: format!("Artifact_{idx}"),
                from_hand: false,
            });
            ops.push(ReplayDeltaKind::TheaterCue {
                camera_shot: CameraShotKind::ALL[idx % CameraShotKind::ALL.len()],
                music_hint: format!("phase_{}", idx % 3),
            });
        }
        builder
            .push_delta(ReplayDelta {
                tick,
                seq,
                actor_seat: seat_id,
                ops,
            })
            .expect("push delta");
    }

    let mut track = CommentaryTrack::new("desk-track");
    if frame_count >= 6 {
        track
            .add_marker(CommentaryMarker {
                marker_id: "m-1".to_owned(),
                tick_start: 10,
                tick_end: 20,
                role: CommentaryRole::Caster,
                speaker: "Caster A".to_owned(),
                text: "Opening play sequence".to_owned(),
                moment_kind: Some(MomentKind::CommanderCast),
                camera_shot: Some(CameraShotKind::SpeakerCloseUp),
                featured_seats: vec![2, 0, 0],
                spoiler_safe: true,
            })
            .expect("marker 1");
        track
            .add_marker(CommentaryMarker {
                marker_id: "m-2-overlap".to_owned(),
                tick_start: 15,
                tick_end: 25,
                role: CommentaryRole::Director,
                speaker: "Director".to_owned(),
                text: "Overlapping camera note".to_owned(),
                moment_kind: Some(MomentKind::CounterWar),
                camera_shot: Some(CameraShotKind::TwoShotConversation),
                featured_seats: vec![1],
                spoiler_safe: true,
            })
            .expect("marker 2");
        track
            .add_marker(CommentaryMarker {
                marker_id: "m-3-judge".to_owned(),
                tick_start: 30,
                tick_end: 40,
                role: CommentaryRole::Judge,
                speaker: "Judge".to_owned(),
                text: "Private deck check note".to_owned(),
                moment_kind: Some(MomentKind::ComboLoopDetected),
                camera_shot: None,
                featured_seats: vec![3],
                spoiler_safe: false,
            })
            .expect("marker 3");
        track
            .add_marker(CommentaryMarker {
                marker_id: "m-4-finale".to_owned(),
                tick_start: 50,
                tick_end: 60,
                role: CommentaryRole::AutoHighlight,
                speaker: "Auto".to_owned(),
                text: "Closing push".to_owned(),
                moment_kind: Some(MomentKind::LethalSwing),
                camera_shot: Some(CameraShotKind::BossPhaseReveal),
                featured_seats: vec![0, 3],
                spoiler_safe: true,
            })
            .expect("marker 4");
    }
    builder.set_commentary(track).expect("set commentary");
    builder.build().expect("build archive")
}

fn resign_header(bytes: &mut [u8]) {
    let mut prefix = [0u8; 32];
    prefix.copy_from_slice(&bytes[0..32]);
    let digest = compute_archive_digest(&prefix, &bytes[REPLAY_HEADER_LEN..]);
    bytes[32..40].copy_from_slice(&digest.to_le_bytes());
}

#[test]
fn binary_and_json_round_trip_preserve_exact_archive() {
    let archive = build_sample_archive(24, 4);
    let encoded = archive.encode_binary().expect("encode binary");
    assert_eq!(&encoded[0..4], &REPLAY_MAGIC);
    let header = ReplayHeader::from_bytes(&encoded).expect("header parse");
    assert_eq!(header.schema_version, REPLAY_SCHEMA_VERSION);
    assert_eq!(header.frame_count as usize, 24);
    assert_eq!(header.seat_count, 4);

    let decoded = ReplayArchiveV1::decode_binary(&encoded).expect("decode binary");
    assert_eq!(decoded, archive);

    let json = archive.encode_json().expect("encode json");
    let decoded_json = ReplayArchiveV1::decode_json(&json).expect("decode json");
    assert_eq!(decoded_json, archive);
}

#[test]
fn corrupted_payload_byte_fails_closed_with_digest_mismatch() {
    let archive = build_sample_archive(12, 3);
    let mut encoded = archive.encode_binary().expect("encode");
    let idx = encoded.len() / 2;
    encoded[idx] ^= 0x01;
    let err = ReplayArchiveV1::decode_binary(&encoded).expect_err("must reject corruption");
    assert!(matches!(err, ReplayTheaterError::DigestMismatch { .. }));
}

#[test]
fn bad_magic_and_truncated_archive_are_rejected() {
    let archive = build_sample_archive(8, 2);
    let mut encoded = archive.encode_binary().expect("encode");
    let short_err =
        ReplayArchiveV1::decode_binary(&encoded[..10]).expect_err("must reject truncation");
    assert!(matches!(
        short_err,
        ReplayTheaterError::TruncatedArchive { .. }
    ));

    encoded[0] = b'X';
    let magic_err = ReplayArchiveV1::decode_binary(&encoded).expect_err("must reject bad magic");
    assert!(matches!(magic_err, ReplayTheaterError::BadMagic { .. }));
}

#[test]
fn payload_length_mismatch_and_nonzero_reserved_are_rejected() {
    let archive = build_sample_archive(8, 4);
    let encoded = archive.encode_binary().expect("encode");

    let truncated_payload = encoded[..encoded.len() - 3].to_vec();
    let len_err = ReplayArchiveV1::decode_binary(&truncated_payload)
        .expect_err("must reject payload length mismatch");
    assert!(matches!(
        len_err,
        ReplayTheaterError::PayloadLengthMismatch { .. }
    ));

    let mut bad_reserved = encoded;
    bad_reserved[22] = 1;
    resign_header(&mut bad_reserved);
    let res_err =
        ReplayArchiveV1::decode_binary(&bad_reserved).expect_err("must reject nonzero reserved");
    assert!(matches!(
        res_err,
        ReplayTheaterError::NonZeroReserved { got: 1 }
    ));
}

#[test]
fn forward_and_backward_schema_versions_are_rejected() {
    assert!(validate_schema_version(REPLAY_SCHEMA_VERSION).is_ok());
    assert!(matches!(
        validate_schema_version(0),
        Err(ReplayTheaterError::SchemaTooOld { got: 0, .. })
    ));
    assert!(matches!(
        validate_schema_version(REPLAY_SCHEMA_VERSION + 1),
        Err(ReplayTheaterError::SchemaTooNew { .. })
    ));

    let archive = build_sample_archive(8, 4);
    let encoded = archive.encode_binary().expect("encode");

    let mut old_ver = encoded.clone();
    old_ver[4..6].copy_from_slice(&0u16.to_le_bytes());
    resign_header(&mut old_ver);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&old_ver),
        Err(ReplayTheaterError::SchemaTooOld { got: 0, .. })
    ));

    let mut new_ver = encoded;
    new_ver[4..6].copy_from_slice(&42u16.to_le_bytes());
    resign_header(&mut new_ver);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&new_ver),
        Err(ReplayTheaterError::SchemaTooNew { got: 42, .. })
    ));
}

#[test]
fn tampered_keyframe_digest_fails_validation() {
    let mut archive = build_sample_archive(12, 3);
    archive.keyframes[1].state.seats[0].life = 999;
    let err = archive
        .validate()
        .expect_err("tampered keyframe must fail validation");
    assert!(matches!(err, ReplayTheaterError::KeyframeMismatch { .. }));
}

#[test]
fn header_body_seed_mismatch_is_rejected() {
    let archive = build_sample_archive(8, 4);
    let mut encoded = archive.encode_binary().expect("encode");
    encoded[8..16].copy_from_slice(&999_999u64.to_le_bytes());
    resign_header(&mut encoded);
    let err = ReplayArchiveV1::decode_binary(&encoded).expect_err("seed mismatch must fail");
    assert!(matches!(
        err,
        ReplayTheaterError::HeaderBodyMismatch { field: "seed", .. }
    ));
}

#[test]
fn keyframe_seek_achieves_exact_parity_and_logarithmic_probes() {
    // 128 frames, keyframe every 4 frames => ~32 keyframes => log2(33) <= 6 probes.
    let archive = build_sample_archive(128, 4);
    let summary = verify_all_ticks_seek_parity(&archive).expect("parity check");
    assert!(summary.all_exact_matches);
    assert_eq!(summary.ticks_verified, 129);
    assert!(
        summary.max_keyframe_probes <= 6,
        "expected O(log K) probes <= 6, got {}",
        summary.max_keyframe_probes
    );
    assert!(
        summary.avg_deltas_replayed < 4.0,
        "expected bounded replay tail < 4 deltas, got {}",
        summary.avg_deltas_replayed
    );
}

#[test]
fn scrubber_steps_forward_backward_and_resolves_between_ticks() {
    let archive = build_sample_archive(20, 5);
    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");

    let mid = scrubber.seek_tick(95).expect("between ticks 90 and 100");
    assert_eq!(mid.resolved_tick, 90);
    assert_eq!(mid.state, full_replay_to_tick(&archive, 90).expect("ref"));

    let forward = scrubber.step_forward(4).expect("step forward");
    assert_eq!(forward.frame_index, Some(12));
    assert_eq!(forward.resolved_tick, 130);

    let backward = scrubber.step_backward(8).expect("step backward");
    assert_eq!(backward.frame_index, Some(4));
    assert_eq!(backward.resolved_tick, 50);

    let rewind_all = scrubber.step_backward(100).expect("rewind past start");
    assert_eq!(rewind_all.resolved_tick, 0);
    assert_eq!(rewind_all.frame_index, None);
    assert_eq!(rewind_all.state, archive.initial_state);
}

#[test]
fn seek_out_of_range_and_empty_replay_errors() {
    let archive = build_sample_archive(8, 2);
    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");
    assert!(matches!(
        scrubber.seek_tick(999),
        Err(ReplayTheaterError::SeekOutOfRange { .. })
    ));
    assert!(matches!(
        scrubber.seek_frame(99),
        Err(ReplayTheaterError::FrameIndexOutOfRange { .. })
    ));

    let empty = build_sample_archive(0, 4);
    let mut empty_scrubber = ReplayScrubber::new(&empty).expect("empty scrubber");
    assert!(matches!(
        empty_scrubber.seek_frame(0),
        Err(ReplayTheaterError::EmptyReplay)
    ));
}

#[test]
fn win_probabilities_always_sum_to_10000_bps() {
    let archive = build_sample_archive(24, 4);
    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");
    for idx in 0..24 {
        let seeked = scrubber.seek_frame(idx).expect("seek");
        let total: u32 = seeked
            .state
            .win_prob_bps
            .iter()
            .map(|&v| u32::from(v))
            .sum();
        assert_eq!(total, u32::from(TOTAL_WIN_PROB_BPS));
    }
}

#[test]
fn spectator_redaction_leaks_zero_private_cards() {
    let archive = build_sample_archive(12, 4);
    let state = full_replay_to_tick(&archive, 60).expect("state");
    let frame = redact_state(
        &state,
        &archive.seats,
        ReplayViewScope::BroadcastSpectator,
        false,
    )
    .expect("spectator redact");
    verify_no_hidden_leak(&frame, &state).expect("leak check");
    assert!(!frame.has_any_revealed_hand());
    assert!(!frame.has_any_revealed_library());

    let encoded = serde_json::to_string(&frame).expect("json");
    for seat in &state.seats {
        for card in seat
            .hand
            .iter()
            .chain(&seat.library)
            .chain(&seat.exile_face_down)
        {
            assert!(
                !encoded.contains(card),
                "spectator JSON leaked private card {card}"
            );
        }
    }
    assert_eq!(frame.seats[0].hand_count, state.seats[0].hand.len());
    assert_eq!(frame.seats[0].library_count, state.seats[0].library.len());
}

#[test]
fn seat_redaction_exposes_only_own_hand_and_exile_never_library_or_opponents() {
    let archive = build_sample_archive(12, 4);
    let state = full_replay_to_tick(&archive, 60).expect("state");
    let frame = redact_state(&state, &archive.seats, ReplayViewScope::Seat(2), false)
        .expect("seat 2 redact");
    verify_no_hidden_leak(&frame, &state).expect("leak check");

    assert_eq!(frame.seats[2].hand.as_ref(), Some(&state.seats[2].hand));
    assert_eq!(
        frame.seats[2].exile_face_down.as_ref(),
        Some(&state.seats[2].exile_face_down)
    );
    assert!(frame.seats[2].library.is_none());

    for opp in [0usize, 1, 3] {
        assert!(frame.seats[opp].hand.is_none());
        assert!(frame.seats[opp].library.is_none());
        assert!(frame.seats[opp].exile_face_down.is_none());
    }

    assert!(matches!(
        redact_state(&state, &archive.seats, ReplayViewScope::Seat(9), false),
        Err(ReplayTheaterError::InvalidSeatId { seat_id: 9, .. })
    ));
}

#[test]
fn post_game_judge_view_fails_closed_mid_game_and_unlocks_post_game() {
    let archive = build_sample_archive(10, 5);
    let state = full_replay_to_tick(&archive, 50).expect("state");

    let err = redact_state(
        &state,
        &archive.seats,
        ReplayViewScope::PostGameJudge,
        false,
    )
    .expect_err("mid-game judge view must fail closed");
    assert!(matches!(
        err,
        ReplayTheaterError::ForbiddenRedactionLeak { .. }
    ));

    let judge = redact_state(&state, &archive.seats, ReplayViewScope::PostGameJudge, true)
        .expect("post-game judge view allowed");
    assert!(judge.has_any_revealed_library());
    assert_eq!(
        judge.seats[0].library.as_ref(),
        Some(&state.seats[0].library)
    );
}

#[test]
fn redacted_frame_bridges_cleanly_to_broadcast_overlay_frame() {
    let archive = build_sample_archive(12, 4);
    let state = full_replay_to_tick(&archive, 40).expect("state");
    let spec = redact_state(
        &state,
        &archive.seats,
        ReplayViewScope::BroadcastSpectator,
        false,
    )
    .expect("spec");
    let judge =
        redact_state(&state, &archive.seats, ReplayViewScope::PostGameJudge, true).expect("judge");

    let public_overlay = spec
        .to_broadcast_frame(&archive.seats, 2, SpectatorOverlayMode::DelayRedacted, None)
        .expect("public overlay");
    assert!(!public_overlay.has_revealed_hands());
    assert_eq!(
        public_overlay.total_win_prob_bps(),
        u32::from(TOTAL_WIN_PROB_BPS)
    );

    let caster_overlay = judge
        .to_broadcast_frame(
            &archive.seats,
            2,
            SpectatorOverlayMode::CasterHandRevealDelayed,
            None,
        )
        .expect("caster overlay");
    assert!(caster_overlay.has_revealed_hands());
    assert!(!caster_overlay.exposes_card_name("SecretLib_0_7"));
}

#[test]
fn commentary_markers_sort_filter_and_build_non_overlapping_highlight_reel() {
    let archive = build_sample_archive(12, 4);
    let track = &archive.commentary;
    assert_eq!(track.len(), 4);
    assert_eq!(track.markers[0].featured_seats, vec![0, 2]);
    assert_eq!(track.markers_at_tick(16).len(), 2);
    assert_eq!(track.markers_by_role(CommentaryRole::Judge).len(), 1);
    assert_eq!(track.spoiler_safe_markers().len(), 3);

    // Public reel skips overlapping m-2-overlap and non-spoiler-safe m-3-judge.
    let public_reel = track
        .build_highlight_reel("public-reel", true)
        .expect("public reel");
    assert_eq!(public_reel.len(), 2);
    assert_eq!(public_reel.bookmarks()[0].bookmark_id, "m-1");
    assert_eq!(public_reel.bookmarks()[1].bookmark_id, "m-4-finale");

    // Full reel still resolves overlaps deterministically and keeps judge clip.
    let full_reel = track
        .build_highlight_reel("full-reel", false)
        .expect("full reel");
    assert_eq!(full_reel.len(), 3);
}

#[test]
fn commentary_track_rejects_invalid_and_duplicate_markers() {
    let mut track = CommentaryTrack::new("bad");
    assert!(matches!(
        track.add_marker(CommentaryMarker {
            marker_id: "m1".to_owned(),
            tick_start: 20,
            tick_end: 10,
            role: CommentaryRole::Caster,
            speaker: "A".to_owned(),
            text: "Inverted".to_owned(),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![],
            spoiler_safe: true,
        }),
        Err(ReplayTheaterError::InvalidMarkerRange { .. })
    ));

    let ok_marker = CommentaryMarker {
        marker_id: "dup".to_owned(),
        tick_start: 1,
        tick_end: 5,
        role: CommentaryRole::Director,
        speaker: "Desk".to_owned(),
        text: "Hold shot".to_owned(),
        moment_kind: None,
        camera_shot: None,
        featured_seats: vec![],
        spoiler_safe: true,
    };
    track.add_marker(ok_marker.clone()).expect("first insert");
    assert!(matches!(
        track.add_marker(ok_marker),
        Err(ReplayTheaterError::DuplicateMarkerId { .. })
    ));
}

#[test]
fn six_player_emperor_archive_and_transport_seat_validation() {
    assert!(validate_replay_actor(SERVER_SEAT_ID, 4).is_ok());
    assert!(validate_replay_actor(3, 4).is_ok());
    assert!(validate_replay_actor(4, 4).is_err());
    assert!(validate_replay_actor(5, 6).is_ok());
    assert!(validate_replay_actor(6, 6).is_err());

    let seats: Vec<ReplaySeat> = (0..6u8)
        .map(|s| ReplaySeat {
            seat_id: s,
            display_name: format!("Emp {s}"),
            commander_name: None,
            team_id: Some(s / 3),
        })
        .collect();
    let seat_states: Vec<SeatState> = (0..6u8)
        .map(|s| SeatState {
            seat_id: s,
            life: 20,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec![],
            library: vec![],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec![],
            command_zone: vec![],
            eliminated: false,
        })
        .collect();
    let init = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "start".to_owned(),
        stack: vec![],
        seats: seat_states,
        music_state_hint: None,
        camera_shot: None,
        win_prob_bps: Vec::new(),
    };
    let mut builder =
        ReplayArchiveBuilder::new("emperor-6p", MultiplayerFormat::Emperor, 77, 2, seats, init)
            .expect("6p init");
    builder
        .push_delta(ReplayDelta {
            tick: 10,
            seq: 1,
            actor_seat: 5,
            ops: vec![ReplayDeltaKind::LifeChange {
                seat_id: 2,
                delta: -3,
            }],
        })
        .expect("seat 5 delta");
    let archive = builder.build().expect("6p archive");
    let bytes = archive.encode_binary().expect("6p encode");
    let decoded = ReplayArchiveV1::decode_binary(&bytes).expect("6p decode");
    assert_eq!(decoded.format, MultiplayerFormat::Emperor);
    assert_eq!(decoded.seats.len(), 6);
}

#[test]
fn playback_speed_modes_scale_scrub_durations_deterministically() {
    let archive = build_sample_archive(10, 5);
    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");
    scrubber.set_speed_mode(PlaybackSpeedMode::Normal1x);
    let normal = scrubber.scaled_scrub_duration_ms(0, 100, 50);
    scrubber.set_speed_mode(PlaybackSpeedMode::Turbo2x);
    let turbo = scrubber.scaled_scrub_duration_ms(0, 100, 50);
    scrubber.set_speed_mode(PlaybackSpeedMode::SkipInstant);
    let skip = scrubber.scaled_scrub_duration_ms(0, 100, 50);

    assert_eq!(normal, 5_000);
    assert_eq!(turbo, 2_500);
    assert_eq!(skip, 0);
}

#[test]
fn showcase_report_is_deterministic_and_json_round_trips() {
    let r1 = run_replay_theater_showcase();
    let r2 = run_replay_theater_showcase();
    assert_eq!(r1, r2);
    assert!(r1.round_trip_verified);
    assert!(r1.corruption_rejected);
    assert!(r1.forward_schema_rejected);
    assert!(r1.backward_schema_rejected);
    assert!(r1.seek_parity_verified);
    assert!(r1.spectator_redaction_verified);
    assert!(r1.seat_redaction_verified);
    assert!(r1.judge_audit_verified);
    assert_eq!(r1.broadcast_frames_bridged, 2);
    assert_eq!(r1.playback_skip_ms, 0);
    assert!(r1.playback_turbo_ms < r1.playback_normal_ms);

    let json = run_replay_theater_showcase_json();
    let mut parsed: ReplayTheaterReport = serde_json::from_str(&json).expect("parse showcase JSON");
    assert!(
        (parsed.avg_deltas_replayed_on_seek - r1.avg_deltas_replayed_on_seek).abs() < 1e-12,
        "float round-trip drift: {} vs {}",
        parsed.avg_deltas_replayed_on_seek,
        r1.avg_deltas_replayed_on_seek
    );
    parsed.avg_deltas_replayed_on_seek = r1.avg_deltas_replayed_on_seek;
    assert_eq!(parsed, r1);
}
