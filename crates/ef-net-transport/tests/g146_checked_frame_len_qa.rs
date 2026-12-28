//! Regression tests for checked `u32` packet/frame length handling and
//! truncation rejection in `ef-net-transport`.

#![forbid(unsafe_code)]

use ef_net_transport::{
    FRAME_MAGIC, FramedPacket, HEADER_LEN, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION, PacketHeader,
    TransportError, TransportPayload, decode_frame, decode_stream, encode_frame,
};

fn build_raw_header(payload_len: u32) -> [u8; HEADER_LEN] {
    let header = PacketHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id: 0,
        channel_id: 0,
        seq: 1,
        ack: 0,
        payload_len,
        checksum: 0,
    };
    let mut bytes = header.to_bytes();
    assert_eq!(&bytes[0..4], &FRAME_MAGIC);
    bytes[24..28].copy_from_slice(&payload_len.to_le_bytes());
    bytes
}

#[test]
fn codec_rejects_oversized_and_u32_max_frame_lengths() {
    let over_max = u32::try_from(MAX_PAYLOAD_BYTES + 1).expect("fits u32");
    for bad_len in [over_max, u32::MAX] {
        let raw = build_raw_header(bad_len);
        assert!(matches!(
            PacketHeader::from_bytes(&raw),
            Err(TransportError::PayloadTooLarge { max, .. }) if max == MAX_PAYLOAD_BYTES
        ));
        assert!(matches!(
            decode_frame(&raw),
            Err(TransportError::PayloadTooLarge { max, .. }) if max == MAX_PAYLOAD_BYTES
        ));
        assert!(matches!(
            decode_stream(&raw),
            Err(TransportError::PayloadTooLarge { max, .. }) if max == MAX_PAYLOAD_BYTES
        ));
    }
}

#[test]
fn codec_rejects_truncated_declared_length_and_round_trips_valid_frame() {
    let truncated = build_raw_header(128);
    assert!(matches!(
        decode_frame(&truncated),
        Err(TransportError::LengthMismatch { expected, actual })
            if expected == HEADER_LEN + 128 && actual == HEADER_LEN
    ));
    assert!(matches!(
        decode_stream(&truncated),
        Err(TransportError::LengthMismatch { expected, actual })
            if expected == HEADER_LEN + 128 && actual == HEADER_LEN
    ));

    let pkt = FramedPacket::new(
        0,
        7,
        3,
        TransportPayload::Ack {
            seat_index: 0,
            acked_seq: 42,
            state_digest: 99,
        },
    )
    .expect("build ack packet");
    let wire = encode_frame(&pkt).expect("encode ack frame");
    let expected_payload_len = u32::try_from(wire.len() - HEADER_LEN).expect("fits u32");
    let decoded = decode_frame(&wire).expect("decode ack frame");
    assert_eq!(decoded.header.payload_len, expected_payload_len);
    assert_eq!(decoded.payload, pkt.payload);
}
