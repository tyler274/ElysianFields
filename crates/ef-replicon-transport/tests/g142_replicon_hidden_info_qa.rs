//! G142.15 security and QA regression tests for `ef-replicon-transport`.
//!
//! Covers streaming `try_pop_envelope` header/size/checksum guards,
//! deterministic `TransportStats` rolling digest sensitivity, and auth token
//! revocation / forged-sender rejection.

#![forbid(unsafe_code)]

use bevy::prelude::Entity;
use ef_replicon_transport::{
    AuthPolicy, AuthTable, MAX_FRAME_BYTES, RepliconEnvelope, SessionToken, TransportStats,
    encode_data_frame, try_pop_envelope,
};

#[test]
fn streaming_try_pop_envelope_validates_partial_order_and_corrupt_headers() {
    let f1 = encode_data_frame(0, 1, 0, 1, b"alpha", MAX_FRAME_BYTES).expect("frame 1");
    let f2 = encode_data_frame(1, 2, 0, 2, b"beta", MAX_FRAME_BYTES).expect("frame 2");

    // Partial frame returns Ok(None) without draining bytes.
    let mut partial = f1[..f1.len() - 2].to_vec();
    let orig_len = partial.len();
    assert!(
        try_pop_envelope(&mut partial, MAX_FRAME_BYTES, 8)
            .expect("partial is not an error")
            .is_none()
    );
    assert_eq!(partial.len(), orig_len);

    // Concatenated 2-frame stream drains strictly FIFO leaving buffer empty.
    let mut stream = Vec::with_capacity(f1.len() + f2.len());
    stream.extend_from_slice(&f1);
    stream.extend_from_slice(&f2);

    let p1 = try_pop_envelope(&mut stream, MAX_FRAME_BYTES, 8)
        .expect("pop 1")
        .expect("frame 1 present");
    assert!(matches!(
        p1.envelope,
        RepliconEnvelope::Data {
            replicon_channel: 1,
            ref bytes,
            ..
        } if bytes.as_slice() == b"alpha"
    ));

    let p2 = try_pop_envelope(&mut stream, MAX_FRAME_BYTES, 8)
        .expect("pop 2")
        .expect("frame 2 present");
    assert!(matches!(
        p2.envelope,
        RepliconEnvelope::Data {
            replicon_channel: 2,
            ref bytes,
            ..
        } if bytes.as_slice() == b"beta"
    ));
    assert!(stream.is_empty());

    // Bad magic fails closed.
    let mut bad_magic = f1.clone();
    bad_magic[0] ^= 0xFF;
    assert!(try_pop_envelope(&mut bad_magic, MAX_FRAME_BYTES, 8).is_err());

    // Unsupported protocol version fails closed.
    let mut bad_ver = f1.clone();
    bad_ver[4] = 0xFE;
    bad_ver[5] = 0x00;
    assert!(try_pop_envelope(&mut bad_ver, MAX_FRAME_BYTES, 8).is_err());

    // Oversized declared payload length fails closed before waiting for full body.
    let mut oversized = f1.clone();
    oversized[24..28].copy_from_slice(&((128_u32).to_le_bytes()));
    assert!(try_pop_envelope(&mut oversized, 64, 8).is_err());

    // Single-bit payload flip triggers checksum failure.
    let mut bad_ck = f1;
    let last = bad_ck.last_mut().expect("non-empty frame");
    *last ^= 0x01;
    assert!(try_pop_envelope(&mut bad_ck, MAX_FRAME_BYTES, 8).is_err());
}

#[test]
fn transport_stats_rolling_digest_is_deterministic_and_order_sensitive() {
    let mut s1 = TransportStats::new();
    let mut s2 = TransportStats::new();
    s1.record_frame_digest(0, 1, 2, 10, 64);
    s1.record_frame_digest(1, 2, 0, 11, 32);
    s2.record_frame_digest(0, 1, 2, 10, 64);
    s2.record_frame_digest(1, 2, 0, 11, 32);
    assert_eq!(s1.rolling_digest, s2.rolling_digest);
    assert_eq!(s1.digest(), s2.digest());

    // Order sensitivity.
    let mut rev = TransportStats::new();
    rev.record_frame_digest(1, 2, 0, 11, 32);
    rev.record_frame_digest(0, 1, 2, 10, 64);
    assert_ne!(s1.rolling_digest, rev.rolling_digest);

    // Every header field affects rolling_digest.
    let base = {
        let mut s = TransportStats::new();
        s.record_frame_digest(0, 1, 2, 10, 64);
        s.rolling_digest
    };
    for (d, seat, ch, seq, len) in [
        (1, 1, 2, 10, 64),
        (0, 2, 2, 10, 64),
        (0, 1, 3, 10, 64),
        (0, 1, 2, 11, 64),
        (0, 1, 2, 10, 65),
    ] {
        let mut s = TransportStats::new();
        s.record_frame_digest(d, seat, ch, seq, len);
        assert_ne!(s.rolling_digest, base);
    }
}

#[test]
fn auth_policy_and_revocation_reject_forged_and_empty_tokens() {
    assert!(SessionToken::parse("").is_err());
    assert!(SessionToken::parse("   ").is_err());
    // Empty pre_shared allowlist succeeds as fail-closed deny-all (rejects every token).
    let empty_policy = AuthPolicy::pre_shared([] as [&str; 0]).expect("empty allowlist is valid");
    let mut deny_all = AuthTable::new(4, empty_policy);
    let e0 = Entity::from_raw_u32(9).expect("entity 9");
    assert!(
        deny_all
            .bind_client("any-token", Some(0), "Guest".to_owned(), e0)
            .is_err()
    );

    // Duplicate tokens in pre_shared deduplicate into a single BTreeSet entry.
    let dup_policy = AuthPolicy::pre_shared(["dup-tok", "dup-tok"]).expect("dedup allowlist");
    assert_eq!(
        dup_policy,
        AuthPolicy::pre_shared(["dup-tok"]).expect("single")
    );

    let policy = AuthPolicy::pre_shared(["t0", "t1", "t2", "t3"]).expect("valid policy");
    let mut auth = AuthTable::new(4, policy);
    let e1 = Entity::from_raw_u32(10).expect("entity 10");
    let e2 = Entity::from_raw_u32(11).expect("entity 11");
    let bound = auth
        .bind_client("t1", Some(1), "SeatOne".to_owned(), e1)
        .expect("bind seat 1");
    assert_eq!(auth.verify_sender_seat(e1, 1), Some(1));
    assert_eq!(auth.verify_sender_seat(e1, 0), None);
    assert_eq!(auth.verify_sender_seat(e2, 1), None);

    // Revoking seat 1 invalidates both active verification and reconnect token.
    let _ = auth.revoke_seat(1);
    assert_eq!(auth.verify_sender_seat(e1, 1), None);
    assert!(
        auth.reconnect_client(bound.reconnect_token.as_str(), e2)
            .is_err()
    );
}
