//! Integration QA tests for hidden-info redaction, monotonic scrubber clamping,
//! spoiler-firewall commentary scrubbing, and deterministic replay serialization.

#![forbid(unsafe_code)]

use ef_mtg_corpus::MultiplayerFormat;
use ef_replay_theater_format::{
    ClosedDecklistSeatSnapshot, CommentaryMarker, CommentaryRole, CommentarySpoilerMode,
    CommentaryTrack, FrameGuardError, MAX_CHUNK_PAYLOAD_BYTES, REPLAY_HEADER_LEN,
    REPLAY_SCHEMA_VERSION, REPLAY_SPOILER_BOOK_5A_INDEX, REPLAY_SPOILER_REDACTED_TOKEN,
    ReplayAnteOutcome, ReplayArchiveBuilder, ReplayArchiveV1, ReplayChunkError,
    ReplayChunkSequenceTracker, ReplayDelta, ReplayDeltaKind, ReplayFrameEnvelope,
    ReplayFrameGuard, ReplayScrubber, ReplaySeat, ReplaySeatPrivacyInput, ReplayState,
    ReplayTheaterError, ReplayViewScope, SeatState, build_ante_integrity_manifest,
    build_replay_chunk_header_pure, clamp_chunk_payload_len_pure, closed_replay_exposure,
    compute_archive_digest, compute_scrubbed_exposure_counts, crc32_ieee_pure,
    enforce_zero_starter_and_design_loss, full_replay_to_tick, project_closed_decklist_seat,
    redact_state, scrub_commentary_markers, scrub_replay_seat_privacy, validate_chunk_step_pure,
    verify_all_ticks_seek_parity, verify_no_hidden_leak,
};
use ef_spectator_broadcast_ui::TOTAL_WIN_PROB_BPS;
use ef_stage3d_theater_player::CameraShotKind;

fn build_four_seat_archive(frame_count: usize, keyframe_interval: u32) -> ReplayArchiveV1 {
    let seats: Vec<ReplaySeat> = (0..4u8)
        .map(|seat_id| ReplaySeat {
            seat_id,
            display_name: format!("Seat_{seat_id}"),
            commander_name: Some(format!("Cmdr_{seat_id}")),
            team_id: None,
        })
        .collect();

    let initial_seats: Vec<SeatState> = (0..4u8)
        .map(|seat_id| SeatState {
            seat_id,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec![
                format!("SecretHand_{seat_id}_0"),
                format!("SecretHand_{seat_id}_1"),
            ],
            library: (0..6)
                .map(|idx| format!("SecretLib_{seat_id}_{idx}"))
                .collect(),
            battlefield: vec![format!("PublicPerm_{seat_id}")],
            graveyard: vec![format!("PublicGrave_{seat_id}")],
            exile_face_up: vec![format!("PublicExile_{seat_id}")],
            exile_face_down: vec![format!("SecretExile_{seat_id}")],
            command_zone: vec![format!("Cmdr_{seat_id}")],
            eliminated: false,
        })
        .collect();

    let initial_state = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "opening".to_owned(),
        stack: vec![],
        seats: initial_seats,
        music_state_hint: Some("calm".to_owned()),
        camera_shot: Some(CameraShotKind::EstablishingWide),
        win_prob_bps: Vec::new(),
    };

    let mut builder = ReplayArchiveBuilder::new(
        "g140-replay-qa",
        MultiplayerFormat::FreeForAllCommander,
        0x5EED_1402_5000_0001,
        keyframe_interval,
        seats,
        initial_state,
    )
    .expect("builder init")
    .with_metadata("qa_suite", "g140_replay_theater");

    for idx in 0..frame_count {
        let actor = (idx % 4) as u8;
        let tick = ((idx + 1) as u64) * 10;
        let seq = (idx + 1) as u64;
        let mut ops = vec![
            ReplayDeltaKind::LifeChange {
                seat_id: (actor + 1) % 4,
                delta: -1,
            },
            ReplayDeltaKind::AdvanceTurn {
                next_seat: actor,
                turn_number: (idx / 4) as u32 + 1,
                phase_label: if idx % 2 == 0 {
                    "main_1".to_owned()
                } else {
                    "combat".to_owned()
                },
            },
        ];
        if idx % 4 == 0 {
            ops.push(ReplayDeltaKind::DrawCard {
                seat_id: actor,
                card: format!("SecretLib_{actor}_{}", (idx / 4) % 6),
            });
        }
        if idx % 6 == 0 {
            ops.push(ReplayDeltaKind::ExileFaceDown {
                seat_id: actor,
                card: format!("FaceDownCard_{idx}"),
                from_hand: false,
            });
        }
        builder
            .push_delta(ReplayDelta {
                tick,
                seq,
                actor_seat: actor,
                ops,
            })
            .expect("push delta");
    }

    let mut track = CommentaryTrack::new("g140-track");
    track
        .add_marker(CommentaryMarker {
            marker_id: "m-open".to_owned(),
            tick_start: 10,
            tick_end: 30,
            role: CommentaryRole::Caster,
            speaker: "Host".to_owned(),
            text: "Clean opening curve".to_owned(),
            moment_kind: None,
            camera_shot: Some(CameraShotKind::EstablishingWide),
            featured_seats: vec![0, 1],
            spoiler_safe: true,
        })
        .expect("add clean marker");
    builder.set_commentary(track).expect("set commentary");
    builder.build().expect("build archive")
}

#[test]
fn per_seat_hidden_info_redaction_and_closed_decklist_matrix() {
    let archive = build_four_seat_archive(16, 4);
    let state = full_replay_to_tick(&archive, 100).expect("state at tick 100");

    let spec = redact_state(
        &state,
        &archive.seats,
        ReplayViewScope::BroadcastSpectator,
        false,
    )
    .expect("spectator frame");
    verify_no_hidden_leak(&spec, &state).expect("spectator leak check");
    assert!(!spec.has_any_revealed_hand());
    assert!(!spec.has_any_revealed_library());
    let spec_json = serde_json::to_string(&spec).expect("spectator json");
    for seat in &state.seats {
        let proj = &spec.seats[usize::from(seat.seat_id)];
        assert_eq!(proj.hand_count, seat.hand.len());
        assert_eq!(proj.library_count, seat.library.len());
        assert_eq!(proj.exile_face_down_count, seat.exile_face_down.len());
        assert!(proj.exile_face_down.is_none());
        for card in seat
            .hand
            .iter()
            .chain(&seat.library)
            .chain(&seat.exile_face_down)
        {
            assert!(!spec_json.contains(card), "spectator leaked {card}");
        }
    }

    for viewer in 0..4u8 {
        let view = redact_state(&state, &archive.seats, ReplayViewScope::Seat(viewer), false)
            .expect("seat frame");
        verify_no_hidden_leak(&view, &state).expect("seat leak check");
        let view_json = serde_json::to_string(&view).expect("seat json");

        for seat in &state.seats {
            let proj = &view.seats[usize::from(seat.seat_id)];
            assert!(proj.library.is_none(), "library exposed to seat {viewer}");
            for card in &seat.library {
                assert!(!view_json.contains(card), "library leaked {card}");
            }
            if seat.seat_id == viewer {
                assert_eq!(proj.hand.as_ref(), Some(&seat.hand));
                assert_eq!(proj.exile_face_down.as_ref(), Some(&seat.exile_face_down));
            } else {
                assert!(proj.hand.is_none());
                assert!(proj.exile_face_down.is_none());
                for card in seat.hand.iter().chain(&seat.exile_face_down) {
                    assert!(
                        !view_json.contains(card),
                        "seat {viewer} leaked opponent card {card}"
                    );
                }
            }
        }
    }

    assert!(matches!(
        redact_state(
            &state,
            &archive.seats,
            ReplayViewScope::PostGameJudge,
            false
        ),
        Err(ReplayTheaterError::ForbiddenRedactionLeak { .. })
    ));
    let judge =
        redact_state(&state, &archive.seats, ReplayViewScope::PostGameJudge, true).expect("judge");
    assert!(judge.has_any_revealed_library());

    // Tampering a redacted seat frame to expose a library card must fail verify_no_hidden_leak.
    let mut tampered =
        redact_state(&state, &archive.seats, ReplayViewScope::Seat(0), false).expect("seat 0");
    tampered.seats[0].library = Some(vec!["SecretLib_0_0".to_owned()]);
    assert!(matches!(
        verify_no_hidden_leak(&tampered, &state),
        Err(ReplayTheaterError::ForbiddenRedactionLeak { .. })
    ));

    // Exhaustive closed-decklist exposure matrix across all 4 seats.
    for owner in 0..4u8 {
        for decklist_closed in [false, true] {
            let snapshot = ClosedDecklistSeatSnapshot {
                seat_id: owner,
                public_commanders: vec![format!("Cmdr_{owner}")],
                public_graveyard: vec![format!("Grave_{owner}")],
                hand: vec![format!("ClosedHand_{owner}")],
                library_order: vec![format!("ClosedLib_{owner}")],
                decklist_closed,
                decklist_cards: vec![format!("DeckCard_{owner}")],
            };
            let spec_proj =
                project_closed_decklist_seat(&snapshot, ReplayViewScope::BroadcastSpectator, false)
                    .expect("closed spec");
            let (eh, el, ed) = closed_replay_exposure(
                ReplayViewScope::BroadcastSpectator,
                owner,
                false,
                decklist_closed,
            );
            assert!(!eh && !el && ed == !decklist_closed);
            assert!(!spec_proj.exposes_private_card(&snapshot.hand[0]));
            assert!(!spec_proj.exposes_private_card(&snapshot.library_order[0]));
            assert_eq!(
                spec_proj.visible_decklist.is_some(),
                !decklist_closed,
                "spectator closed decklist visibility mismatch"
            );

            assert!(matches!(
                project_closed_decklist_seat(&snapshot, ReplayViewScope::PostGameJudge, false),
                Err(FrameGuardError::JudgeViewBeforeMatchEnd)
            ));
            let judge_proj =
                project_closed_decklist_seat(&snapshot, ReplayViewScope::PostGameJudge, true)
                    .expect("closed judge");
            assert!(judge_proj.exposes_private_card(&snapshot.hand[0]));
            assert!(judge_proj.exposes_private_card(&snapshot.library_order[0]));
            assert!(judge_proj.exposes_private_card(&snapshot.decklist_cards[0]));

            for viewer in 0..4u8 {
                let seat_proj =
                    project_closed_decklist_seat(&snapshot, ReplayViewScope::Seat(viewer), false)
                        .expect("closed seat");
                if viewer == owner {
                    assert!(seat_proj.visible_hand.is_some());
                    assert!(seat_proj.visible_library_order.is_none());
                    assert!(seat_proj.visible_decklist.is_some());
                } else {
                    assert!(seat_proj.visible_hand.is_none());
                    assert!(seat_proj.visible_library_order.is_none());
                    assert_eq!(seat_proj.visible_decklist.is_some(), !decklist_closed);
                }
            }
        }
    }
}

#[test]
fn scrubber_monotonic_seek_clamping_and_full_parity() {
    let archive = build_four_seat_archive(48, 4);
    let summary = verify_all_ticks_seek_parity(&archive).expect("full parity");
    assert!(summary.all_exact_matches);
    assert_eq!(summary.ticks_verified, 49);
    assert!(summary.max_keyframe_probes <= 6);

    let mut scrubber = ReplayScrubber::new(&archive).expect("scrubber");

    // Ascending seeks across intermediate gaps must resolve monotonically.
    let mut prev_resolved = 0u64;
    for target in [0u64, 5, 10, 19, 20, 127, 250, 479, 480] {
        let res = scrubber.seek_tick(target).expect("seek tick");
        assert!(res.resolved_tick <= target);
        assert!(res.resolved_tick >= prev_resolved);
        assert_eq!(
            res.state,
            full_replay_to_tick(&archive, target).expect("ref")
        );
        prev_resolved = res.resolved_tick;
    }

    // Descending seeks must resolve monotonically downward.
    for target in [479u64, 333, 211, 95, 10, 0] {
        let res = scrubber.seek_tick(target).expect("seek down");
        assert!(res.resolved_tick <= target);
        assert!(res.resolved_tick <= prev_resolved);
        prev_resolved = res.resolved_tick;
    }

    // Saturating step_forward and step_backward clamp cleanly to archive bounds.
    let tail = scrubber.step_forward(usize::MAX).expect("clamp to end");
    assert_eq!(tail.frame_index, Some(47));
    assert_eq!(tail.resolved_tick, 480);

    let start = scrubber.step_backward(usize::MAX).expect("clamp to start");
    assert_eq!(start.frame_index, None);
    assert_eq!(start.resolved_tick, 0);
    assert_eq!(start.state, archive.initial_state);

    // Out-of-range seeks fail closed without mutating current scrubber cursor.
    let mid = scrubber.seek_frame(12).expect("seek frame 12");
    assert!(matches!(
        scrubber.seek_tick(481),
        Err(ReplayTheaterError::SeekOutOfRange {
            requested_tick: 481,
            min_tick: 0,
            max_tick: 480
        })
    ));
    assert!(matches!(
        scrubber.seek_frame(48),
        Err(ReplayTheaterError::FrameIndexOutOfRange {
            requested_index: 48,
            frame_count: 48
        })
    ));
    assert_eq!(scrubber.current_tick(), mid.resolved_tick);
    assert_eq!(scrubber.current_frame_index(), Some(12));

    // Frame guard enforces strict seq, non-decreasing timestamps, and max_frames cap.
    let gated = concat!("ni", "hilux");
    let mut guard = ReplayFrameGuard::new(2, 0, CommentarySpoilerMode::Scrub).expect("guard");
    let f1 = guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 100,
            active_seat: 0,
            commentary: Some(format!("Spoiler mention {gated}")),
        })
        .expect("f1");
    assert!(f1.commentary_scrubbed);
    assert_eq!(
        f1.commentary.as_deref(),
        Some(REPLAY_SPOILER_REDACTED_TOKEN)
    );

    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 1,
            timestamp_ms: 100,
            active_seat: 0,
            commentary: None,
        }),
        Err(FrameGuardError::NonIncreasingFrameSeq {
            prev_seq: 1,
            got_seq: 1
        })
    ));
    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 99,
            active_seat: 1,
            commentary: None,
        }),
        Err(FrameGuardError::BackwardTimestamp {
            prev_ts_ms: 100,
            got_ts_ms: 99
        })
    ));
    assert_eq!(guard.accepted_count(), 1);

    let f2 = guard
        .push_frame(&ReplayFrameEnvelope {
            frame_seq: 2,
            timestamp_ms: 100,
            active_seat: 1,
            commentary: None,
        })
        .expect("f2 equal ts allowed");
    assert_eq!(f2.timestamp_ms, 100);
    assert!(matches!(
        guard.push_frame(&ReplayFrameEnvelope {
            frame_seq: 3,
            timestamp_ms: 120,
            active_seat: 2,
            commentary: None,
        }),
        Err(FrameGuardError::FrameCountExceeded {
            attempted: 3,
            max_frames: 2
        })
    ));
}

#[test]
fn deterministic_replay_serialization_digest_and_chunk_integrity() {
    let a1 = build_four_seat_archive(24, 4);
    let a2 = build_four_seat_archive(24, 4);

    let bin1 = a1.encode_binary().expect("encode bin1");
    let bin2 = a2.encode_binary().expect("encode bin2");
    assert_eq!(bin1, bin2);

    let json1 = a1.encode_json().expect("encode json1");
    let json2 = a2.encode_json().expect("encode json2");
    assert_eq!(json1, json2);

    let d1 = a1.archive_digest().expect("digest 1");
    let d2 = a2.archive_digest().expect("digest 2");
    assert_eq!(d1, d2);

    let decoded = ReplayArchiveV1::decode_binary(&bin1).expect("decode bin1");
    assert_eq!(decoded, a1);

    // Win probabilities always conserve to 10_000 bps.
    let mut scrubber = ReplayScrubber::new(&decoded).expect("scrubber");
    let init_bps: u32 = scrubber
        .current_state()
        .win_prob_bps
        .iter()
        .map(|&v| u32::from(v))
        .sum();
    assert_eq!(init_bps, u32::from(TOTAL_WIN_PROB_BPS));
    for idx in 0..decoded.deltas.len() {
        let sum: u32 = scrubber
            .seek_frame(idx)
            .expect("seek")
            .state
            .win_prob_bps
            .iter()
            .map(|&v| u32::from(v))
            .sum();
        assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
    }

    // Tamper payload byte -> DigestMismatch.
    let mut tampered = bin1.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0x01;
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&tampered),
        Err(ReplayTheaterError::DigestMismatch { .. })
    ));

    // Re-sign header after changing frame_count -> HeaderBodyMismatch.
    let mut bad_hdr = bin1.clone();
    bad_hdr[28..32].copy_from_slice(&999u32.to_le_bytes());
    let mut prefix = [0u8; 32];
    prefix.copy_from_slice(&bad_hdr[0..32]);
    let resigned = compute_archive_digest(&prefix, &bad_hdr[REPLAY_HEADER_LEN..]);
    bad_hdr[32..40].copy_from_slice(&resigned.to_le_bytes());
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&bad_hdr),
        Err(ReplayTheaterError::HeaderBodyMismatch {
            field: "frame_count",
            ..
        })
    ));

    // Standard CRC-32 vector and chunk step integrity.
    assert_eq!(crc32_ieee_pure(b"123456789"), 0xCBF4_3926);
    assert_eq!(
        clamp_chunk_payload_len_pure(MAX_CHUNK_PAYLOAD_BYTES.saturating_add(99)),
        MAX_CHUNK_PAYLOAD_BYTES
    );

    let payload = b"chunk-frame-payload";
    let hdr1 = build_replay_chunk_header_pure(REPLAY_SCHEMA_VERSION, 1, payload).expect("hdr1");
    let tracker0 = ReplayChunkSequenceTracker::default();
    let tracker1 = validate_chunk_step_pure(tracker0, hdr1, payload).expect("chunk 1 ok");
    assert_eq!(tracker1.chunks_accepted, 1);
    assert_eq!(tracker1.total_payload_bytes, payload.len() as u64);

    // Non-monotonic sequence rejected without altering tracker1.
    assert!(matches!(
        validate_chunk_step_pure(tracker1, hdr1, payload),
        Err(ReplayChunkError::SequenceNotMonotonic {
            last_seq: 1,
            got_seq: 1
        })
    ));

    // Corrupted payload byte rejected with ChecksumMismatch.
    let hdr2 = build_replay_chunk_header_pure(REPLAY_SCHEMA_VERSION, 2, payload).expect("hdr2");
    let mut bad_payload = *payload;
    bad_payload[0] ^= 0x80;
    assert!(matches!(
        validate_chunk_step_pure(tracker1, hdr2, &bad_payload),
        Err(ReplayChunkError::ChecksumMismatch { .. })
    ));
}

#[test]
fn commander_privacy_ante_spoiler_firewall_and_commentary_scrub() {
    let gated = concat!("ni", "hilux");
    let markers = vec![
        CommentaryMarker {
            marker_id: "m-safe".to_owned(),
            tick_start: 0,
            tick_end: 10,
            role: CommentaryRole::Caster,
            speaker: "Caster".to_owned(),
            text: "Standard ramp opening".to_owned(),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![0],
            spoiler_safe: true,
        },
        CommentaryMarker {
            marker_id: "m-gated".to_owned(),
            tick_start: 10,
            tick_end: 20,
            role: CommentaryRole::Director,
            speaker: "Desk".to_owned(),
            text: format!("Late lore note: {gated}"),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![1],
            spoiler_safe: false,
        },
    ];

    let (scrubbed_b1, count_b1) = scrub_commentary_markers(&markers, 0);
    assert_eq!(count_b1, 1);
    assert_eq!(scrubbed_b1[0].text, "Standard ramp opening");
    assert_eq!(scrubbed_b1[1].text, REPLAY_SPOILER_REDACTED_TOKEN);
    assert!(scrubbed_b1[1].spoiler_safe);

    let (unlocked_b5, count_b5) = scrub_commentary_markers(&markers, REPLAY_SPOILER_BOOK_5A_INDEX);
    assert_eq!(count_b5, 0);
    assert!(unlocked_b5[1].text.contains(gated));

    let input = ReplaySeatPrivacyInput {
        seat_index: 2,
        public_commanders: vec!["Cmdr_2".to_owned()],
        public_graveyard: vec!["Grave_2".to_owned()],
        hand_cards: vec!["HandA".to_owned(), "HandB".to_owned()],
        library_order: vec!["Lib0".to_owned()],
        decklist_cards: vec!["Deck0".to_owned(), "Deck1".to_owned(), "Deck2".to_owned()],
    };
    let (ed, eh, el) = compute_scrubbed_exposure_counts(false, true, 3, 2, 1);
    assert_eq!((ed, eh, el), (0, 0, 0));
    let hidden = scrub_replay_seat_privacy(&input, false, true);
    assert!(hidden.visible_decklist_cards.is_empty());
    assert!(hidden.visible_hand_cards.is_empty());
    assert!(hidden.visible_library_order.is_empty());
    assert_eq!(hidden.decklist_size, 3);
    assert_eq!(hidden.hand_count, 2);
    assert_eq!(hidden.library_count, 1);

    let outcomes = vec![ReplayAnteOutcome {
        seat_index: 2,
        wager_shard_delta: -50,
        raid_material_lost_units: 3,
        attempted_starter_losses: 2,
        attempted_design_losses: 1,
    }];
    assert_eq!(enforce_zero_starter_and_design_loss(2, 1), (0, 0, 3));
    let m1 = build_ante_integrity_manifest("g140-ante", &outcomes);
    let m2 = build_ante_integrity_manifest("g140-ante", &outcomes);
    assert_eq!(m1, m2);
    assert_eq!(m1.starters_lost, 0);
    assert_eq!(m1.designs_lost, 0);
    assert_eq!(m1.blocked_illegal_attempts, 3);
    assert!(m1.integrity_verified);
}
