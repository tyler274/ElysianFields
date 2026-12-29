//! Integration tests for WebSocket multiplayer gateway closed-decklist redaction,
//! anti-replay sequence windowing, constant-time token compare, and commercial voice fallback.

use ef_ws_multiplayer_gateway::{
    DEFAULT_MAX_FORWARD_SEQ_JUMP, DecklistVisibility, GATEWAY_FALLBACK_NARRATOR_UUID,
    GATEWAY_REPLAY_WINDOW_SIZE, GatewayDecklistFrame, GatewayDialogueVoiceMeta,
    GatewayVoiceProfile, SeatReplayWindow, SeatSeqDecision, ct_eq_bytes,
    gateway_privacy_digest_hex, is_valid_uuid_syntax, redact_gateway_decklist_frame,
    sanitize_relayed_voice_meta,
};

#[test]
fn closed_decklist_redaction_strips_opponents_and_preserves_host_validator() {
    let frame = GatewayDecklistFrame {
        owner_seat: 1,
        deck_card_count: 100,
        commanders: vec!["Thrasios".to_owned()],
        decklist_cards: vec!["Sol Ring".to_owned(), "Force of Will".to_owned()],
        hand_cards: vec!["Counterspell".to_owned()],
        library_order: vec!["Island".to_owned()],
    };

    // Strict Closed strips both decklist_cards AND commanders from non-owner, non-host.
    let opp =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, Some(0), false, false);
    assert!(opp.decklist_redacted);
    assert!(opp.hidden_zones_redacted);
    assert!(opp.decklist_cards.is_empty());
    assert!(opp.commanders.is_empty());
    assert!(opp.hand_cards.is_empty());
    assert!(opp.library_order.is_empty());

    // CommandersOnly toggle exposes commanders while still stripping decklist_cards.
    let opp_cmd =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, Some(0), false, true);
    assert!(opp_cmd.decklist_redacted);
    assert!(opp_cmd.decklist_cards.is_empty());
    assert_eq!(opp_cmd.commanders, vec!["Thrasios".to_owned()]);

    let host =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, Some(0), true, false);
    assert!(!host.decklist_redacted);
    assert!(host.hidden_zones_redacted);
    assert_eq!(host.decklist_cards.len(), 2);
    assert_eq!(host.commanders, vec!["Thrasios".to_owned()]);
    assert!(host.hand_cards.is_empty());

    let owner =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, Some(1), false, false);
    assert!(!owner.decklist_redacted);
    assert!(!owner.hidden_zones_redacted);
    assert_eq!(owner.hand_cards, vec!["Counterspell".to_owned()]);
    assert_eq!(owner.library_order, vec!["Island".to_owned()]);
}

#[test]
fn anti_replay_window_rejects_zero_duplicates_stale_and_large_jumps() {
    assert_eq!(DEFAULT_MAX_FORWARD_SEQ_JUMP, GATEWAY_REPLAY_WINDOW_SIZE);
    let mut win = SeatReplayWindow::default();
    assert_eq!(win.check_and_advance(0), SeatSeqDecision::RejectedZero);
    assert_eq!(win.check_and_advance(10), SeatSeqDecision::Accepted);
    assert_eq!(
        win.check_and_advance(10),
        SeatSeqDecision::RejectedDuplicateReplay
    );
    assert_eq!(win.check_and_advance(8), SeatSeqDecision::Accepted);
    assert_eq!(
        win.check_and_advance(8),
        SeatSeqDecision::RejectedDuplicateReplay
    );
    assert_eq!(
        win.check_and_advance(10 + GATEWAY_REPLAY_WINDOW_SIZE + 1),
        SeatSeqDecision::RejectedFutureJump
    );
    assert_eq!(
        win.check_and_advance(10 + GATEWAY_REPLAY_WINDOW_SIZE),
        SeatSeqDecision::Accepted
    );
    assert_eq!(
        win.check_and_advance(10),
        SeatSeqDecision::RejectedTooOldStale
    );
}

#[test]
fn constant_time_compare_and_commercial_voice_fallback() {
    assert!(ct_eq_bytes(b"sess_tok_abc123", b"sess_tok_abc123"));
    assert!(!ct_eq_bytes(b"sess_tok_abc123", b"sess_tok_abc124"));
    assert!(!ct_eq_bytes(b"short", b"longer"));
    assert!(is_valid_uuid_syntax(GATEWAY_FALLBACK_NARRATOR_UUID));
    assert!(!is_valid_uuid_syntax("not-a-uuid"));

    // Malformed non-UUID string fails closed to canonical narrator UUID under Commercial.
    let malformed = GatewayDialogueVoiceMeta {
        speaker_id: "kafka".to_owned(),
        voice_uuid: "wiki-clone-ogg".to_owned(),
        non_commercial_only: false,
        fallback_voice_uuid: "bad-fallback".to_owned(),
        used_fallback: false,
    };
    let comm = sanitize_relayed_voice_meta(&malformed, GatewayVoiceProfile::Commercial);
    assert!(comm.used_fallback);
    assert!(!comm.non_commercial_only);
    assert_eq!(comm.voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);
    assert_eq!(comm.fallback_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);

    // Digest sensitivity over full card contents (PT-G126-08).
    let f1 = GatewayDecklistFrame {
        owner_seat: 0,
        deck_card_count: 100,
        commanders: vec!["Stelle".to_owned()],
        decklist_cards: vec!["Arcane Signet".to_owned()],
        hand_cards: vec![],
        library_order: vec![],
    };
    let f2 = GatewayDecklistFrame {
        decklist_cards: vec!["Sol Ring".to_owned()],
        ..f1.clone()
    };
    let r1 = redact_gateway_decklist_frame(&f1, DecklistVisibility::Open, Some(2), false, false);
    let r2 = redact_gateway_decklist_frame(&f2, DecklistVisibility::Open, Some(2), false, false);
    let d1 = gateway_privacy_digest_hex(&r1, &comm, 80);
    let d2 = gateway_privacy_digest_hex(&r2, &comm, 80);
    assert_ne!(d1, d2);
    assert_eq!(d1.len(), 16);
}
