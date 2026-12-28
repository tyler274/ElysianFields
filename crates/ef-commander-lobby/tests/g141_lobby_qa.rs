//! G141.42 QA integration tests for `ef-commander-lobby`.
//!
//! Covers host/admin authorization, `Open`/`Closed` decklist visibility toggle
//! enforcement, ready-check launch guards and deterministic state digests,
//! 4-seat Ante consensus handshake digests, per-seat hidden-zone projection
//! isolation, and emote rate-limit/payload-length bounds.

#![forbid(unsafe_code)]

use ef_commander_lobby::{
    EmoteError, EmoteId, EmoteWheel, HandshakeBlockReason, LobbyBoundsError, LobbyHandshakePolicy,
    LobbyLaunchGuardState, MAX_CUSTOM_EMOTE_LEN, SeatHandshakeAttestation, SeatZoneSnapshot,
    SpectatorFeed, authorize_host_action_pure, can_inspect_lobby_decklist,
    can_viewer_inspect_decklist_pure, evaluate_handshake_readiness, redact_for_viewer,
    simulate_commander_lobby_session,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::PlayerId;

#[test]
fn host_authority_visibility_toggle_and_launch_guard_digest_are_deterministic() {
    assert_eq!(
        LobbyLaunchGuardState::new(1, 0),
        Err(LobbyBoundsError::InvalidSeatCount { seat_count: 1 })
    );
    assert_eq!(
        LobbyLaunchGuardState::new(5, 0),
        Err(LobbyBoundsError::InvalidSeatCount { seat_count: 5 })
    );
    assert_eq!(
        authorize_host_action_pure(1, 0, 4),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 1,
            host_seat: 0,
        })
    );

    let mut guard_a = LobbyLaunchGuardState::new(4, 0).expect("valid 4p guard");
    let mut guard_b = LobbyLaunchGuardState::new(4, 0).expect("repeat guard");
    assert_eq!(guard_a.visibility, DecklistVisibility::Closed);
    assert_eq!(guard_a.state_digest(), guard_b.state_digest());

    // Non-host cannot toggle visibility or lock ready check.
    assert_eq!(
        guard_a.set_visibility(1, DecklistVisibility::Open),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 1,
            host_seat: 0,
        })
    );
    guard_a
        .set_visibility(0, DecklistVisibility::Open)
        .expect("host opens visibility");
    assert_ne!(guard_a.state_digest(), guard_b.state_digest());
    guard_b
        .set_visibility(0, DecklistVisibility::Open)
        .expect("host opens visibility on b");
    assert_eq!(guard_a.state_digest(), guard_b.state_digest());

    // Host validates all decks and seats ready up before lock + launch.
    for seat in 0..4u8 {
        guard_a.set_seat_ready(seat, true).expect("ready");
        guard_a.mark_deck_validated(0, seat).expect("validate deck");
    }
    guard_a.rule0_consensus = true;
    assert_eq!(
        guard_a.verify_launch_ready(0),
        Err(LobbyBoundsError::ReadyCheckNotLocked)
    );
    guard_a.lock_ready_check(0).expect("lock ready check");
    assert_eq!(
        guard_a.set_visibility(0, DecklistVisibility::Closed),
        Err(LobbyBoundsError::ReadyCheckLocked)
    );
    assert_eq!(guard_a.verify_launch_ready(0), Ok(()));
    assert_eq!(
        guard_a.verify_launch_ready(2),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 2,
            host_seat: 0,
        })
    );

    // Visibility inspection rules hold identically across Closed and Open.
    assert!(!can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(1),
        0,
        false
    ));
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(0),
        0,
        false
    ));
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(1),
        0,
        true
    ));
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Open,
        None,
        0,
        false
    ));
    assert!(!can_inspect_lobby_decklist(
        DecklistVisibility::Closed,
        false,
        false
    ));
}

#[test]
fn handshake_readiness_enforces_unanimous_ante_banlist_and_deterministic_digest() {
    let policy = LobbyHandshakePolicy {
        ante_enabled: true,
        expected_banlist_hash: 0xABCD_EF01_2345_6789,
        decklist_visibility: DecklistVisibility::Closed,
    };
    let seats: [SeatHandshakeAttestation; 4] = std::array::from_fn(|i| SeatHandshakeAttestation {
        seat_index: u8::try_from(i).expect("seat fits u8"),
        ante_opt_in: true,
        banlist_hash: policy.expected_banlist_hash,
        decklist_visibility: DecklistVisibility::Closed,
        starter_protection_confirmed: true,
    });

    let rep_a = evaluate_handshake_readiness(policy, seats);
    let rep_b = evaluate_handshake_readiness(policy, seats);
    assert!(rep_a.ready_to_launch);
    assert_eq!(rep_a.block_reason, None);
    assert_eq!(rep_a.handshake_digest_hex, rep_b.handshake_digest_hex);

    let mut missing_ante = seats;
    missing_ante[2].ante_opt_in = false;
    let blocked = evaluate_handshake_readiness(policy, missing_ante);
    assert!(!blocked.ready_to_launch);
    assert_eq!(
        blocked.block_reason,
        Some(HandshakeBlockReason::MissingAnteConsent { seat_index: 2 })
    );
}

#[test]
fn hidden_zone_projection_and_delayed_spectator_feed_isolate_all_secrets() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let full = vec![
        SeatZoneSnapshot {
            player_id: p1,
            battlefield: vec!["Sol Ring".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Commander One".to_owned()],
            stack: vec![],
            hand: vec!["P1_HAND_SECRET".to_owned()],
            library_order: vec!["P1_LIB_SECRET".to_owned()],
            exile_face_down: vec!["P1_FD_EXILE_SECRET".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: p2,
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Commander Two".to_owned()],
            stack: vec![],
            hand: vec!["P2_HAND_SECRET".to_owned()],
            library_order: vec!["P2_LIB_SECRET".to_owned()],
            exile_face_down: vec!["P2_FD_EXILE_SECRET".to_owned()],
        },
    ];

    let p1_views = redact_for_viewer(&full, Some(p1));
    assert!(p1_views[0].exposes_card_name("P1_HAND_SECRET"));
    assert!(!p1_views[0].exposes_card_name("P1_LIB_SECRET"));
    assert!(!p1_views[0].exposes_card_name("P1_FD_EXILE_SECRET"));
    assert!(!p1_views[1].exposes_card_name("P2_HAND_SECRET"));
    assert_eq!(p1_views[1].hand_count, 1);

    let spec_views = redact_for_viewer(&full, None);
    for view in &spec_views {
        assert!(view.own_hand.is_none());
        assert!(!view.exposes_card_name("P1_HAND_SECRET"));
        assert!(!view.exposes_card_name("P2_HAND_SECRET"));
        assert!(!view.exposes_card_name("P1_LIB_SECRET"));
        assert!(!view.exposes_card_name("P2_FD_EXILE_SECRET"));
    }

    let feed = SpectatorFeed::new(u32::MAX);
    assert_eq!(feed.delay_ticks(), u32::MAX);
}

#[test]
fn emote_rate_limit_payload_bounds_and_end_to_end_simulation_pass() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut wheel = EmoteWheel::default_for([p1, p2]);

    assert_eq!(
        wheel.send_emote(p1, EmoteId::Custom("   ".to_owned()), 100),
        Err(EmoteError::EmptyCustomEmote)
    );
    let too_long = "a".repeat(MAX_CUSTOM_EMOTE_LEN + 1);
    assert_eq!(
        wheel.send_emote(p1, EmoteId::Custom(too_long), 100),
        Err(EmoteError::CustomEmoteTooLong {
            len: MAX_CUSTOM_EMOTE_LEN + 1,
            max: MAX_CUSTOM_EMOTE_LEN,
        })
    );

    let first = wheel
        .send_emote(p1, EmoteId::HelloTrailblazer, 1_000)
        .expect("first emote");
    assert_eq!(first.len(), 1);
    assert!(matches!(
        wheel.send_emote(p1, EmoteId::GoodGame, 1_500),
        Err(EmoteError::CooldownActive { sender, .. }) if sender == p1
    ));

    let sim_a = simulate_commander_lobby_session();
    let sim_b = simulate_commander_lobby_session();
    assert_eq!(sim_a, sim_b);
    assert!(sim_a.rule0_consensus);
    assert!(sim_a.redaction_verified);
    assert!(sim_a.spectator_delay.hidden_before_delay);
    assert!(sim_a.spectator_delay.visible_at_delay);
}
