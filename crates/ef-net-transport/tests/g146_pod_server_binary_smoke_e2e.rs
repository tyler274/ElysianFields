#![forbid(unsafe_code)]
//! G146.25 offline loopback transport smoke E2E for `ef-net-transport`:
//! - Streams real `EFNT` framed packets over a `127.0.0.1:0` loopback TCP socket
//! - Verifies checksum, magic, version, seat-id, payload-size, and length tampering fail closed
//! - Verifies `SeqReplayValidator` and `build_4seat_reconnect_bundle` hidden-zone redaction

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use ef_net_transport::{
    AuthoritativeSeatState, FramedPacket, HEADER_LEN, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION,
    PacketHeader, SeqRejectReason, SeqReplayValidator, TransportError, TransportPayload,
    build_4seat_reconnect_bundle, decode_frame, decode_stream, encode_frame, encode_stream,
};

fn seat_state(seat: u8) -> AuthoritativeSeatState {
    AuthoritativeSeatState {
        owner_seat: seat,
        life_total: 40,
        public_commanders: vec![format!("CMD_{seat}")],
        public_battlefield: vec![format!("BF_{seat}")],
        public_graveyard: Vec::new(),
        hand_cards: vec![format!("HAND_{seat}")],
        library_order: vec![format!("LIB_{seat}")],
        face_down_permanents: vec![format!("FD_{seat}")],
        private_decklist: vec![format!("DECK_{seat}")],
    }
}

#[test]
fn efnt_framed_stream_roundtrips_over_loopback_and_rejects_tampering() {
    let p1 = FramedPacket::new(
        0,
        1,
        0,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: 1,
            state_digest: 0xABCD_1234,
        },
    )
    .expect("p1");
    let p2 = FramedPacket::new(
        1,
        2,
        1,
        TransportPayload::ReconnectRequest {
            seat_index: 1,
            last_acked_seq: 1,
            resume_token: "0123456789abcdef".to_owned(),
        },
    )
    .expect("p2");
    let stream_bytes = encode_stream(&[p1.clone(), p2.clone()]).expect("encode stream");

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let handle = thread::spawn(move || {
        let (mut srv, _) = listener.accept().expect("accept");
        let mut received = Vec::new();
        srv.read_to_end(&mut received).expect("read stream");
        received
    });

    let mut cli = TcpStream::connect(addr).expect("connect loopback");
    // Write in two chunks to exercise stream boundary reassembly.
    let split = HEADER_LEN / 2;
    cli.write_all(&stream_bytes[..split]).expect("write part 1");
    cli.write_all(&stream_bytes[split..]).expect("write part 2");
    drop(cli);

    let got_bytes = handle.join().expect("server thread joined");
    let decoded = decode_stream(&got_bytes).expect("decode stream");
    assert_eq!(decoded, vec![p1.clone(), p2]);

    let frame = encode_frame(&p1).expect("encode single");
    assert!(matches!(
        decode_frame(&frame[..HEADER_LEN - 1]),
        Err(TransportError::FrameTooShort { .. })
    ));

    let mut bad_magic = frame.clone();
    bad_magic[0] ^= 0xFF;
    assert!(matches!(
        decode_frame(&bad_magic),
        Err(TransportError::BadMagic { .. })
    ));

    let mut bad_ver = frame.clone();
    bad_ver[4..6].copy_from_slice(&(PROTOCOL_VERSION + 1).to_le_bytes());
    assert!(matches!(
        decode_frame(&bad_ver),
        Err(TransportError::UnsupportedVersion { .. })
    ));

    let mut bad_seat = frame.clone();
    bad_seat[6] = 9;
    assert!(matches!(
        decode_frame(&bad_seat),
        Err(TransportError::InvalidSeatId { got: 9 })
    ));

    let mut bad_len = frame.clone();
    bad_len[24..28].copy_from_slice(&((MAX_PAYLOAD_BYTES + 1) as u32).to_le_bytes());
    assert!(matches!(
        PacketHeader::from_bytes(&bad_len),
        Err(TransportError::PayloadTooLarge { .. })
    ));

    let mut bad_checksum = frame;
    let last = bad_checksum.len() - 1;
    bad_checksum[last] ^= 0x01;
    assert!(matches!(
        decode_frame(&bad_checksum),
        Err(TransportError::ChecksumMismatch { .. })
    ));
}

#[test]
fn replay_validator_and_reconnect_bundle_enforce_strict_privacy() {
    let seats = [seat_state(0), seat_state(1), seat_state(2), seat_state(3)];
    let mut validator = SeqReplayValidator::new();

    assert_eq!(
        build_4seat_reconnect_bundle(&mut validator, 0, 1, 0, Some(1), false, &seats),
        Err(SeqRejectReason::ZeroSequence)
    );

    let bundle = build_4seat_reconnect_bundle(&mut validator, 5, 10, 2, Some(1), false, &seats)
        .expect("fresh reconnect bundle");
    assert_eq!(bundle.seats[1].visible_hand_cards, vec!["HAND_1"]);
    assert!(bundle.seats[1].visible_library_order.is_empty());
    for other in [0_usize, 2, 3] {
        assert!(bundle.seats[other].visible_hand_cards.is_empty());
        assert!(bundle.seats[other].visible_library_order.is_empty());
        assert!(bundle.seats[other].visible_face_down.is_empty());
        assert!(bundle.seats[other].visible_decklist.is_empty());
    }

    assert_eq!(
        build_4seat_reconnect_bundle(&mut validator, 5, 11, 0, Some(1), false, &seats),
        Err(SeqRejectReason::AlreadySeenReplay)
    );

    let spec = build_4seat_reconnect_bundle(&mut validator, 80, 12, 0, None, false, &seats)
        .expect("spectator bundle");
    for seat in &spec.seats {
        assert!(seat.visible_hand_cards.is_empty());
        assert!(seat.visible_library_order.is_empty());
        assert!(seat.visible_face_down.is_empty());
        assert!(seat.visible_decklist.is_empty());
    }

    assert_eq!(
        validator.check_and_record(10),
        Err(SeqRejectReason::TooOldStale)
    );
}
