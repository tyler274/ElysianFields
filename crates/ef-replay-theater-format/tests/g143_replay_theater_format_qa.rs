//! G143.43 QA suite for `ef-replay-theater-format`.
//!
//! Covers binary container header corruption (truncation, magic, reserved bytes,
//! schema bounds, keyframe interval, seat count, format tag, payload length, and
//! header/body seed mismatch), empty/max-size chunk CRC-32 bounds, and commentary
//! marker validation diagnostics.

#![forbid(unsafe_code)]

use ef_mtg_corpus::MultiplayerFormat;
use ef_replay_theater_format::{
    CommentaryMarker, CommentaryRole, CommentaryTrack, MAX_CHUNK_PAYLOAD_BYTES, MAX_REPLAY_SEATS,
    REPLAY_CHUNK_CURRENT_VERSION, REPLAY_HEADER_LEN, ReplayArchiveBuilder, ReplayArchiveV1,
    ReplayChunkError, ReplayChunkHeader, ReplayChunkSequenceTracker, ReplayDelta, ReplayDeltaKind,
    ReplaySeat, ReplayState, ReplayTheaterError, SeatState, build_replay_chunk_header_pure,
    compute_archive_digest, crc32_ieee_pure, validate_chunk_step_pure,
};

fn build_minimal_archive() -> ReplayArchiveV1 {
    let seats = vec![ReplaySeat {
        seat_id: 0,
        display_name: "Stelle".to_owned(),
        commander_name: Some("Trailblazer".to_owned()),
        team_id: None,
    }];
    let initial_state = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "start".to_owned(),
        stack: Vec::new(),
        seats: vec![SeatState {
            seat_id: 0,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec!["Sol Ring".to_owned()],
            library: vec!["Island".to_owned()],
            battlefield: Vec::new(),
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            exile_face_down: Vec::new(),
            command_zone: vec!["Trailblazer".to_owned()],
            eliminated: false,
        }],
        music_state_hint: None,
        camera_shot: None,
        win_prob_bps: Vec::new(),
    };
    let mut builder = ReplayArchiveBuilder::new(
        "g143-min-replay",
        MultiplayerFormat::FreeForAllCommander,
        77,
        2,
        seats,
        initial_state,
    )
    .expect("builder init");
    builder
        .push_delta(ReplayDelta {
            tick: 10,
            seq: 1,
            actor_seat: 0,
            ops: vec![ReplayDeltaKind::LifeChange {
                seat_id: 0,
                delta: -1,
            }],
        })
        .expect("push delta");
    builder.build().expect("build archive")
}

fn resign_header_digest(buf: &mut [u8]) {
    let mut prefix = [0u8; 32];
    prefix.copy_from_slice(&buf[0..32]);
    let digest = compute_archive_digest(&prefix, &buf[REPLAY_HEADER_LEN..]);
    buf[32..40].copy_from_slice(&digest.to_le_bytes());
}

#[test]
fn binary_header_truncation_reserved_bytes_and_mismatch_fail_closed() {
    let archive = build_minimal_archive();
    let encoded = archive.encode_binary().expect("encode binary");

    assert!(matches!(
        ReplayArchiveV1::decode_binary(&encoded[..REPLAY_HEADER_LEN - 1]),
        Err(ReplayTheaterError::TruncatedArchive { .. })
    ));

    let mut bad_magic = encoded.clone();
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&bad_magic),
        Err(ReplayTheaterError::BadMagic { .. })
    ));

    let mut bad_reserved = encoded.clone();
    bad_reserved[22..24].copy_from_slice(&1u16.to_le_bytes());
    resign_header_digest(&mut bad_reserved);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&bad_reserved),
        Err(ReplayTheaterError::NonZeroReserved { got: 1 })
    ));

    let mut bad_kf = encoded.clone();
    bad_kf[16..20].copy_from_slice(&0u32.to_le_bytes());
    resign_header_digest(&mut bad_kf);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&bad_kf),
        Err(ReplayTheaterError::InvalidKeyframeInterval { interval: 0 })
    ));

    let mut zero_seats = encoded.clone();
    zero_seats[20] = 0;
    resign_header_digest(&mut zero_seats);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&zero_seats),
        Err(ReplayTheaterError::EmptySeats)
    ));

    let mut too_many_seats = encoded.clone();
    too_many_seats[20] = (MAX_REPLAY_SEATS as u8) + 1;
    resign_header_digest(&mut too_many_seats);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&too_many_seats),
        Err(ReplayTheaterError::TooManySeats { .. })
    ));

    let mut bad_fmt = encoded.clone();
    bad_fmt[21] = 250;
    resign_header_digest(&mut bad_fmt);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&bad_fmt),
        Err(ReplayTheaterError::HeaderBodyMismatch {
            field: "format_tag",
            ..
        })
    ));

    let mut seed_mismatch = encoded.clone();
    seed_mismatch[8..16].copy_from_slice(&999u64.to_le_bytes());
    resign_header_digest(&mut seed_mismatch);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&seed_mismatch),
        Err(ReplayTheaterError::HeaderBodyMismatch { field: "seed", .. })
    ));

    let mut extra_byte = encoded.clone();
    extra_byte.push(0);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&extra_byte),
        Err(ReplayTheaterError::PayloadLengthMismatch { .. })
    ));

    let short_payload = &encoded[..encoded.len() - 1];
    assert!(matches!(
        ReplayArchiveV1::decode_binary(short_payload),
        Err(ReplayTheaterError::PayloadLengthMismatch { .. })
    ));

    let mut old_ver = encoded.clone();
    old_ver[4..6].copy_from_slice(&0u16.to_le_bytes());
    resign_header_digest(&mut old_ver);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&old_ver),
        Err(ReplayTheaterError::SchemaTooOld { .. })
    ));

    let mut new_ver = encoded;
    new_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
    resign_header_digest(&mut new_ver);
    assert!(matches!(
        ReplayArchiveV1::decode_binary(&new_ver),
        Err(ReplayTheaterError::SchemaTooNew { .. })
    ));
}

#[test]
fn chunk_exact_bounds_empty_crc_and_commentary_validation_hold() {
    assert_eq!(crc32_ieee_pure(&[]), 0x0000_0000);

    let max_payload = vec![0x42u8; MAX_CHUNK_PAYLOAD_BYTES as usize];
    let max_hdr = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 0, &max_payload)
        .expect("exact max chunk allowed");
    let tracker =
        validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), max_hdr, &max_payload)
            .expect("accept exact max chunk");
    assert_eq!(tracker.chunks_accepted, 1);
    assert_eq!(
        tracker.total_payload_bytes,
        u64::from(MAX_CHUNK_PAYLOAD_BYTES)
    );

    let too_big = vec![0x42u8; (MAX_CHUNK_PAYLOAD_BYTES as usize) + 1];
    assert!(matches!(
        build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 1, &too_big),
        Err(ReplayChunkError::PayloadTooLarge { .. })
    ));

    let bad_ver_hdr = ReplayChunkHeader {
        version: 0,
        sequence: 1,
        payload_len: 0,
        crc32: 0,
        ..max_hdr
    };
    assert!(matches!(
        validate_chunk_step_pure(tracker, bad_ver_hdr, &[]),
        Err(ReplayChunkError::VersionOutOfBounds { .. })
    ));
    assert_eq!(tracker.chunks_accepted, 1);

    let mut track = CommentaryTrack::new("g143-track");
    let bad_range = CommentaryMarker {
        marker_id: "m1".to_owned(),
        tick_start: 20,
        tick_end: 10,
        role: CommentaryRole::Caster,
        speaker: "Booth".to_owned(),
        text: "Reversed ticks".to_owned(),
        moment_kind: None,
        camera_shot: None,
        featured_seats: vec![0],
        spoiler_safe: true,
    };
    let range_err = track.add_marker(bad_range.clone()).expect_err("bad range");
    assert!(matches!(
        range_err,
        ReplayTheaterError::InvalidMarkerRange { .. }
    ));
    assert!(range_err.to_string().is_ascii());

    let empty_text = CommentaryMarker {
        tick_start: 10,
        tick_end: 20,
        text: "   ".to_owned(),
        ..bad_range.clone()
    };
    let empty_err = track.add_marker(empty_text).expect_err("empty text");
    assert!(matches!(
        empty_err,
        ReplayTheaterError::EmptyMarkerText { .. }
    ));
    assert!(empty_err.to_string().is_ascii());

    let valid = CommentaryMarker {
        tick_start: 10,
        tick_end: 20,
        ..bad_range
    };
    track
        .add_marker(valid.clone())
        .expect("accept valid marker");
    let dup_err = track.add_marker(valid).expect_err("duplicate id");
    assert!(matches!(
        dup_err,
        ReplayTheaterError::DuplicateMarkerId { .. }
    ));
    assert!(dup_err.to_string().is_ascii());
}
