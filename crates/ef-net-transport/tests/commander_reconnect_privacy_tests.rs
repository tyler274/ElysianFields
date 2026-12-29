#![forbid(unsafe_code)]
//! Integration tests for 4-player Commander reconnect catch-up, per-seat
//! privacy redaction, and monotonic sequence / replay-window validation.

use ef_net_transport::{
    AuthoritativeSeatState, NET_RECONNECT_PRIVACY_KANI_HARNESS_COUNT, SeqRejectReason,
    SeqReplayValidator, build_4seat_reconnect_bundle,
};

fn sample_pod() -> [AuthoritativeSeatState; 4] {
    std::array::from_fn(|idx| AuthoritativeSeatState {
        owner_seat: u8::try_from(idx).unwrap(),
        life_total: 40 - i32::try_from(idx).unwrap(),
        public_commanders: vec![format!("Cmdr {idx}")],
        public_battlefield: vec![format!("Sol Ring {idx}")],
        public_graveyard: vec![format!("Fetch {idx}")],
        hand_cards: vec![format!("Secret Hand {idx}")],
        library_order: vec![format!("Secret Top {idx}"), format!("Land {idx}")],
        face_down_permanents: vec![format!("Morph {idx}")],
        private_decklist: vec![format!("Private 99 Card {idx}"); 99],
    })
}

#[test]
fn seq_replay_validator_blocks_zero_stale_and_replayed_sequences() {
    assert_eq!(NET_RECONNECT_PRIVACY_KANI_HARNESS_COUNT, 2);
    let mut v = SeqReplayValidator::new();
    assert_eq!(v.check_and_record(0), Err(SeqRejectReason::ZeroSequence));
    assert_eq!(v.check_and_record(10), Ok(()));
    assert_eq!(
        v.check_and_record(10),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    // Out-of-order fresh packet inside window is accepted once.
    assert_eq!(v.check_and_record(8), Ok(()));
    assert_eq!(
        v.check_and_record(8),
        Err(SeqRejectReason::AlreadySeenReplay)
    );
    // Jump ahead past replay window; old seq 8 becomes stale.
    assert_eq!(v.check_and_record(100), Ok(()));
    assert_eq!(v.check_and_record(8), Err(SeqRejectReason::TooOldStale));
    assert_eq!(v.accepted_count, 3);
    assert_eq!(v.rejected_count, 4);
}

#[test]
fn reconnect_bundle_redacts_non_owner_hidden_zones_and_private_decklists() {
    let pod = sample_pod();
    let mut v1 = SeqReplayValidator::new();
    let b_hidden = build_4seat_reconnect_bundle(&mut v1, 1, 55, 3, Some(1), false, &pod).unwrap();
    assert_eq!(b_hidden.bundle_digest_hex.len(), 16);

    for seat in &b_hidden.seats {
        assert!(seat.visible_library_order.is_empty());
        assert_eq!(seat.library_count, 2);
        assert_eq!(seat.decklist_size, 99);
        if seat.owner_seat == 1 {
            assert_eq!(seat.visible_hand_cards.len(), 1);
            assert_eq!(seat.visible_face_down.len(), 1);
            assert_eq!(seat.visible_decklist.len(), 99);
        } else {
            assert!(seat.visible_hand_cards.is_empty());
            assert!(seat.visible_face_down.is_empty());
            assert!(seat.visible_decklist.is_empty());
        }
    }

    // Replayed sequence number must fail closed.
    assert_eq!(
        build_4seat_reconnect_bundle(&mut v1, 1, 55, 3, Some(1), false, &pod),
        Err(SeqRejectReason::AlreadySeenReplay)
    );

    // Spectator with open decklists sees decklists only, never hands/libraries/face-down.
    let mut v2 = SeqReplayValidator::new();
    let b_spec = build_4seat_reconnect_bundle(&mut v2, 1, 55, 3, None, true, &pod).unwrap();
    for seat in &b_spec.seats {
        assert!(seat.visible_hand_cards.is_empty());
        assert!(seat.visible_library_order.is_empty());
        assert!(seat.visible_face_down.is_empty());
        assert_eq!(seat.visible_decklist.len(), 99);
    }

    // Identical inputs on fresh validator produce bit-exact digest parity.
    let mut v3 = SeqReplayValidator::new();
    let b_hidden_dup =
        build_4seat_reconnect_bundle(&mut v3, 1, 55, 3, Some(1), false, &pod).unwrap();
    assert_eq!(b_hidden.bundle_digest_hex, b_hidden_dup.bundle_digest_hex);
}
