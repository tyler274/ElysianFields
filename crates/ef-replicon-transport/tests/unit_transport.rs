//! Unit tests for `EFNT` envelope framing, `AuthTable`, `TransportStats`, and WS loopback adapter.

use bevy::ecs::entity::Entity;
use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, HEADER_LEN, PROTOCOL_VERSION, SERVER_SEAT_ID,
    compute_frame_checksum, decode_raw_frame, encode_raw_frame, fnv1a_64,
};
use ef_replicon_transport::{
    AuthError, AuthPolicy, AuthTable, ControlMessage, DATA_CHANNEL_PREFIX_LEN,
    DEFAULT_MAX_FRAME_BYTES, LoopbackWsServerTransport, MAX_FRAME_BYTES, MAX_TOKEN_BYTES,
    RepliconEnvelope, SessionToken, TcpClientConfig, TcpServerConfig, TransportError,
    TransportStats, WebSocketFrameTransport, WsInboundFrame, decode_envelope_frame,
    encode_control_frame, encode_data_frame, fnv1a_64_update, try_pop_envelope,
};

#[test]
fn control_frame_roundtrip_and_efnt_header_compat() {
    let msg = ControlMessage::AuthHello {
        token: "tok-alpha".to_owned(),
        requested_seat: Some(1),
        client_label: "Stelle".to_owned(),
    };
    let wire = encode_control_frame(SERVER_SEAT_ID, 7, 3, &msg, DEFAULT_MAX_FRAME_BYTES)
        .expect("encode control frame");
    assert_eq!(&wire[0..4], &FRAME_MAGIC);
    assert_eq!(u16::from_le_bytes([wire[4], wire[5]]), PROTOCOL_VERSION);
    assert!(wire.len() > HEADER_LEN);

    let (raw_hdr, _raw_payload) =
        decode_raw_frame(&wire, DEFAULT_MAX_FRAME_BYTES).expect("efnt raw decode");
    assert_eq!(raw_hdr.channel_id, CHANNEL_CONTROL);
    assert_eq!(raw_hdr.seat_id, SERVER_SEAT_ID);
    assert_eq!(raw_hdr.seq, 7);
    assert_eq!(raw_hdr.ack, 3);

    let decoded =
        decode_envelope_frame(&wire, DEFAULT_MAX_FRAME_BYTES, 8).expect("decode envelope");
    assert_eq!(decoded.header, raw_hdr);
    assert_eq!(decoded.envelope, RepliconEnvelope::Control(msg));
}

#[test]
fn data_frame_roundtrip_preserves_channel_and_bytes() {
    for ch in [0usize, 1, 2, 7, 15] {
        let payload: Vec<u8> = (0u8..37).map(|i| i.wrapping_add(ch as u8)).collect();
        let wire = encode_data_frame(2, 11 + ch as u64, 5, ch, &payload, DEFAULT_MAX_FRAME_BYTES)
            .expect("encode data frame");
        let (raw_hdr, raw_payload) =
            decode_raw_frame(&wire, DEFAULT_MAX_FRAME_BYTES).expect("efnt raw decode");
        assert_eq!(raw_hdr.channel_id, CHANNEL_SYNC);
        assert_eq!(raw_hdr.seat_id, 2);
        assert_eq!(raw_payload.len(), DATA_CHANNEL_PREFIX_LEN + payload.len());

        let decoded =
            decode_envelope_frame(&wire, DEFAULT_MAX_FRAME_BYTES, 16).expect("decode data");
        assert_eq!(
            decoded.envelope,
            RepliconEnvelope::Data {
                replicon_channel: ch,
                bytes: payload,
            }
        );
    }
}

#[test]
fn streaming_try_pop_envelope_handles_fragmented_and_coalesced_reads() {
    let f1 = encode_control_frame(
        0,
        1,
        0,
        &ControlMessage::Ping { nonce: 10 },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("f1");
    let f2 = encode_data_frame(0, 2, 1, 1, &[9, 8, 7, 6], DEFAULT_MAX_FRAME_BYTES).expect("f2");
    let f3 = encode_control_frame(
        0,
        3,
        2,
        &ControlMessage::Pong { nonce: 10 },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("f3");

    let mut stream = Vec::new();
    stream.extend_from_slice(&f1);
    stream.extend_from_slice(&f2);
    stream.extend_from_slice(&f3);

    let mut buf = Vec::new();
    let mut popped = Vec::new();
    for byte in stream {
        buf.push(byte);
        while let Some(frame) =
            try_pop_envelope(&mut buf, DEFAULT_MAX_FRAME_BYTES, 4).expect("valid trickle")
        {
            popped.push(frame);
        }
    }
    assert!(buf.is_empty());
    assert_eq!(popped.len(), 3);
    assert!(matches!(
        popped[0].envelope,
        RepliconEnvelope::Control(ControlMessage::Ping { nonce: 10 })
    ));
    assert!(matches!(
        &popped[1].envelope,
        RepliconEnvelope::Data {
            replicon_channel: 1,
            bytes
        } if bytes == &[9, 8, 7, 6]
    ));
    assert!(matches!(
        popped[2].envelope,
        RepliconEnvelope::Control(ControlMessage::Pong { nonce: 10 })
    ));
}

#[test]
fn rejects_bad_magic_version_seat_and_efnt_channel() {
    let base = encode_control_frame(
        0,
        1,
        0,
        &ControlMessage::Ping { nonce: 1 },
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("base");

    let mut bad_magic = base.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        try_pop_envelope(&mut bad_magic, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Efnt(_))
    ));

    let mut bad_ver = base.clone();
    bad_ver[4..6].copy_from_slice(&99u16.to_le_bytes());
    assert!(matches!(
        try_pop_envelope(&mut bad_ver, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Efnt(_))
    ));

    let mut bad_seat = base.clone();
    bad_seat[6] = 42;
    assert!(matches!(
        try_pop_envelope(&mut bad_seat, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Efnt(_))
    ));

    let mut bad_chan = base;
    bad_chan[7] = 2;
    assert!(matches!(
        try_pop_envelope(&mut bad_chan, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Efnt(_))
    ));
}

#[test]
fn rejects_checksum_corruption_and_truncated_data_prefix() {
    let mut wire =
        encode_data_frame(0, 1, 0, 0, &[1, 2, 3, 4], DEFAULT_MAX_FRAME_BYTES).expect("wire");
    let last = wire.len() - 1;
    wire[last] ^= 0x01;
    assert!(matches!(
        try_pop_envelope(&mut wire, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Efnt(_))
    ));

    // Valid checksum wrapping a 1-byte CHANNEL_SYNC payload (missing u16 channel ID).
    let short_sync =
        encode_raw_frame(0, CHANNEL_SYNC, 1, 0, &[0xAA], DEFAULT_MAX_FRAME_BYTES).expect("short");
    assert!(matches!(
        decode_envelope_frame(&short_sync, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::DataEnvelopeTooShort { actual: 1, min: 2 })
    ));
}

#[test]
fn rejects_oversized_frame_on_encode_and_streaming_header() {
    let cap = 64;
    let big = vec![0x5Au8; cap];
    assert!(matches!(
        encode_data_frame(0, 1, 0, 0, &big, cap),
        Err(TransportError::FrameTooLarge { .. })
    ));

    // Streaming header declares payload_len = cap + 1 before body arrives.
    let mut fake_hdr = vec![0u8; 28];
    fake_hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    fake_hdr[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    fake_hdr[6] = 0;
    fake_hdr[7] = CHANNEL_SYNC;
    fake_hdr[24..28].copy_from_slice(&((cap + 1) as u32).to_le_bytes());
    assert!(matches!(
        try_pop_envelope(&mut fake_hdr, cap, 4),
        Err(TransportError::FrameTooLarge { actual, max }) if actual == cap + 1 && max == cap
    ));

    // Hard ceiling check against MAX_FRAME_BYTES.
    let mut huge_hdr = vec![0u8; 28];
    huge_hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    huge_hdr[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    huge_hdr[6] = 0;
    huge_hdr[7] = CHANNEL_SYNC;
    huge_hdr[24..28].copy_from_slice(&((MAX_FRAME_BYTES + 10) as u32).to_le_bytes());
    assert!(matches!(
        try_pop_envelope(&mut huge_hdr, MAX_FRAME_BYTES + 100, 4),
        Err(TransportError::FrameTooLarge { .. })
    ));
}

#[test]
fn rejects_out_of_bounds_replicon_channel() {
    let wire = encode_data_frame(1, 1, 0, 4, &[1, 2, 3], DEFAULT_MAX_FRAME_BYTES).expect("wire");
    assert!(matches!(
        decode_envelope_frame(&wire, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::ChannelOutOfBounds {
            channel: 4,
            max_channels: 4
        })
    ));

    let max_ch_wire = encode_data_frame(
        1,
        2,
        0,
        usize::from(u16::MAX),
        &[0],
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("u16 max");
    assert!(matches!(
        decode_envelope_frame(&max_ch_wire, DEFAULT_MAX_FRAME_BYTES, 8),
        Err(TransportError::ChannelOutOfBounds {
            channel: 65535,
            max_channels: 8
        })
    ));
}

#[test]
fn rejects_malformed_control_json_and_never_panics() {
    let garbage = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        0,
        b"{not valid json!!!",
        DEFAULT_MAX_FRAME_BYTES,
    )
    .expect("garbage frame");
    assert!(matches!(
        decode_envelope_frame(&garbage, DEFAULT_MAX_FRAME_BYTES, 4),
        Err(TransportError::Json(_))
    ));

    let mut invalid_hdr = vec![0xFFu8; HEADER_LEN];
    invalid_hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    invalid_hdr[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    invalid_hdr[6] = 0;
    invalid_hdr[7] = CHANNEL_CONTROL;
    invalid_hdr[24..28].copy_from_slice(&4u32.to_le_bytes());
    let header = ef_commander_tcp_net::FrameHeader::from_bytes(&invalid_hdr, 64).expect("hdr");
    let checksum = compute_frame_checksum(&header, b"\xff\xfe\xfd\xfc");
    invalid_hdr[28..36].copy_from_slice(&checksum.to_le_bytes());
    invalid_hdr.extend_from_slice(b"\xff\xfe\xfd\xfc");
    assert!(try_pop_envelope(&mut invalid_hdr, 64, 4).is_err());
}

#[test]
fn auth_table_open_unique_assigns_seats_and_rejects_duplicates() {
    let mut table = AuthTable::new(4, AuthPolicy::OpenUnique);
    let mut entities = Vec::new();
    for seat in 0u8..4 {
        let e = Entity::from_raw_u32(10 + u32::from(seat)).expect("entity");
        entities.push(e);
        let b = table
            .bind_client(&format!("tok-{seat}"), None, format!("P{seat}"), e)
            .expect("bind");
        assert_eq!(b.seat, seat);
        assert!(b.connected);
    }
    assert_eq!(table.active_count(), 4);

    // Duplicate token rejected.
    let dup = Entity::from_raw_u32(99).expect("dup");
    assert!(matches!(
        table.bind_client("tok-1", None, "Evil".to_owned(), dup),
        Err(AuthError::DuplicateActiveToken { seat: 1 })
    ));

    // Pod full on 5th unique token.
    assert!(matches!(
        table.bind_client("tok-4", None, "Fifth".to_owned(), dup),
        Err(AuthError::PodFull { max_seats: 4 })
    ));

    // Disconnected seat's original auth token still blocked on fresh bind.
    let _dc = table.disconnect_entity(entities[2]);
    assert!(matches!(
        table.bind_client("tok-2", None, "Steal".to_owned(), dup),
        Err(AuthError::DuplicateActiveToken { seat: 2 })
    ));
}

#[test]
fn auth_table_preshared_rejects_unknown_and_invalid_tokens() {
    let policy = AuthPolicy::pre_shared(["alpha", "beta"]).expect("policy");
    let mut table = AuthTable::new(2, policy);
    let e0 = Entity::from_raw_u32(1).expect("e0");

    assert!(matches!(
        table.bind_client("", None, "Empty".to_owned(), e0),
        Err(AuthError::InvalidTokenFormat { .. })
    ));
    assert!(matches!(
        table.bind_client("has space", None, "Space".to_owned(), e0),
        Err(AuthError::InvalidTokenFormat { .. })
    ));
    let long = "a".repeat(MAX_TOKEN_BYTES + 1);
    assert!(matches!(
        table.bind_client(&long, None, "Long".to_owned(), e0),
        Err(AuthError::InvalidTokenFormat { .. })
    ));
    assert!(matches!(
        table.bind_client("gamma", None, "Unknown".to_owned(), e0),
        Err(AuthError::UnknownToken)
    ));
    let b = table
        .bind_client("alpha", Some(1), "Alpha".to_owned(), e0)
        .expect("allow");
    assert_eq!(b.seat, 1);

    // Constant-time equality sanity.
    let t1 = SessionToken::parse("alpha").expect("t1");
    let t2 = SessionToken::parse("alpha").expect("t2");
    let t3 = SessionToken::parse("alphb").expect("t3");
    assert!(t1.ct_eq(&t2));
    assert!(!t1.ct_eq(&t3));
}

#[test]
fn auth_table_requested_seat_bounds_and_occupation() {
    let mut table = AuthTable::new(2, AuthPolicy::OpenUnique);
    let e0 = Entity::from_raw_u32(1).expect("e0");
    let e1 = Entity::from_raw_u32(2).expect("e1");
    assert!(matches!(
        table.bind_client("a", Some(2), "OOB".to_owned(), e0),
        Err(AuthError::InvalidSeat {
            seat: 2,
            max_seats: 2
        })
    ));
    let _b = table
        .bind_client("a", Some(0), "A".to_owned(), e0)
        .expect("bind");
    assert!(matches!(
        table.bind_client("b", Some(0), "B".to_owned(), e1),
        Err(AuthError::SeatOccupied { seat: 0 })
    ));
}

#[test]
fn auth_table_disconnect_reconnect_and_revoke_no_leaks() {
    let mut table = AuthTable::new(4, AuthPolicy::OpenUnique);
    let e_old = Entity::from_raw_u32(5).expect("old");
    let e_new = Entity::from_raw_u32(6).expect("new");
    let e_hijack = Entity::from_raw_u32(7).expect("hijack");

    let initial = table
        .bind_client("secret-1", None, "March".to_owned(), e_old)
        .expect("bind");
    assert_eq!(table.active_count(), 1);
    assert_eq!(
        table.verify_sender_seat(e_old, initial.seat),
        Some(initial.seat)
    );
    assert_eq!(table.verify_sender_seat(e_old, initial.seat + 1), None);

    // Hijack while connected fails.
    assert!(matches!(
        table.reconnect_client(initial.reconnect_token.as_str(), e_hijack),
        Err(AuthError::SeatStillConnected { seat: 0 })
    ));

    // Disconnect clears live entity mapping without dropping reconnect record.
    let dc = table.disconnect_entity(e_old).expect("dc");
    assert!(!dc.connected);
    assert!(dc.client_entity.is_none());
    assert_eq!(table.active_count(), 0);
    assert!(table.binding_by_entity(e_old).is_none());

    // Wrong reconnect token fails.
    assert!(matches!(
        table.reconnect_client("rt_wrong_token", e_new),
        Err(AuthError::UnknownReconnectToken)
    ));

    // Reconnect restores exact seat and NetworkId.
    let reclaimed = table
        .reconnect_client(initial.reconnect_token.as_str(), e_new)
        .expect("reconnect");
    assert_eq!(reclaimed.seat, initial.seat);
    assert_eq!(reclaimed.network_id, initial.network_id);
    assert_eq!(reclaimed.client_entity, Some(e_new));
    assert!(table.binding_by_entity(e_old).is_none());
    assert_eq!(table.active_count(), 1);

    // Revoke clears every table cleanly.
    let revoked = table.revoke_seat(initial.seat).expect("revoke");
    assert_eq!(revoked.network_id, initial.network_id);
    assert_eq!(table.active_count(), 0);
    assert!(table.binding_by_seat(initial.seat).is_none());
    assert!(table.binding_by_entity(e_new).is_none());
    assert!(table.binding_by_network_id(initial.network_id).is_none());
    assert!(matches!(
        table.reconnect_client(initial.reconnect_token.as_str(), e_hijack),
        Err(AuthError::UnknownReconnectToken)
    ));
}

#[test]
fn transport_stats_fnv1a_digest_is_deterministic_and_sensitive() {
    let mut a = TransportStats::new();
    let mut b = TransportStats::new();
    assert_eq!(a.digest(), b.digest());

    a.record_frame_digest(1, SERVER_SEAT_ID, CHANNEL_SYNC, 1, 24);
    b.record_frame_digest(1, SERVER_SEAT_ID, CHANNEL_SYNC, 1, 24);
    assert_eq!(a.rolling_digest, b.rolling_digest);
    assert_eq!(a.digest(), b.digest());

    b.frames_sent += 1;
    assert_ne!(a.digest(), b.digest());

    // Incremental FNV-1a matches one-shot ef_commander_tcp_net::fnv1a_64.
    let h0 = TransportStats::new().rolling_digest;
    let h_inc = fnv1a_64_update(fnv1a_64_update(h0, b"EFNT"), b"-TEST");
    assert_eq!(h_inc, fnv1a_64(b"EFNT-TEST"));
}

#[test]
fn ws_loopback_adapter_roundtrip_and_close_semantics() {
    let mut server_ws = LoopbackWsServerTransport::new();
    let peer = server_ws.connect_peer();
    assert!(server_ws.is_open(peer.conn_id()));

    let events = server_ws.poll_inbound().expect("poll connected");
    assert_eq!(
        events,
        vec![WsInboundFrame::Connected {
            conn_id: peer.conn_id()
        }]
    );

    peer.send_binary(vec![1, 2, 3, 4]).expect("client send");
    let rx = server_ws.poll_inbound().expect("poll binary");
    assert_eq!(
        rx,
        vec![WsInboundFrame::Binary {
            conn_id: peer.conn_id(),
            payload: vec![1, 2, 3, 4]
        }]
    );

    server_ws
        .send_frame(peer.conn_id(), vec![9, 8, 7])
        .expect("server send");
    assert_eq!(peer.drain_inbound(), vec![vec![9, 8, 7]]);

    server_ws
        .close_conn(peer.conn_id(), "policy violation")
        .expect("close");
    assert!(!server_ws.is_open(peer.conn_id()));
    assert_eq!(peer.drain_close_reasons(), vec!["policy violation"]);
    assert!(matches!(
        server_ws.send_frame(peer.conn_id(), vec![0]),
        Err(TransportError::WsConnectionUnavailable { .. })
    ));
}

#[test]
fn config_validation_rejects_invalid_bounds() {
    let addr = "127.0.0.1:0".parse().expect("addr");

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_seats = 0;
    assert!(cfg.validate().is_err());

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_seats = 5;
    assert!(cfg.validate().is_err());

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_frame_bytes = 1;
    assert!(cfg.validate().is_err());

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_frame_bytes = MAX_FRAME_BYTES + 1;
    assert!(cfg.validate().is_err());

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_connections = 0;
    assert!(cfg.validate().is_err());

    let mut cfg = TcpServerConfig::new(addr);
    cfg.max_inbound_buffer_bytes = cfg.max_frame_bytes - 1;
    assert!(cfg.validate().is_err());

    let mut ccfg = TcpClientConfig::new(addr);
    ccfg.max_frame_bytes = 0;
    assert!(ccfg.validate().is_err());

    let mut ccfg = TcpClientConfig::new(addr);
    ccfg.max_inbound_buffer_bytes = ccfg.max_frame_bytes - 1;
    assert!(ccfg.validate().is_err());
}
