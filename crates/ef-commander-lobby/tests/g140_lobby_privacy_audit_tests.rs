#![forbid(unsafe_code)]

use ef_commander_lobby::{
    CommanderRoom, DEFAULT_SPECTATOR_DELAY_TICKS, DecklistPrivacyMode, LobbyAdminPrivacyConfig,
    LobbyBoundsError, LobbyError, LobbyLaunchGuardState, LobbyPrivacyError, MAX_SPECTATOR_FEED_CAP,
    PowerBracket, RoomPhase, Rule0Agreement, SeatZoneSnapshot, SpectatorFeed,
    can_viewer_inspect_decklist_pure, evaluate_lobby_privacy_mask_for_viewer, redact_for_viewer,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::PlayerId;

fn sample_zones() -> Vec<SeatZoneSnapshot> {
    vec![
        SeatZoneSnapshot {
            player_id: PlayerId(1),
            battlefield: vec!["Sol Ring".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Commander One".to_owned()],
            stack: vec![],
            hand: vec!["SecretP1Hand".to_owned()],
            library_order: vec!["SecretP1TopDeck".to_owned()],
            exile_face_down: vec!["SecretP1FaceDown".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(2),
            battlefield: vec!["Arcane Signet".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Commander Two".to_owned()],
            stack: vec![],
            hand: vec!["SecretP2Hand".to_owned()],
            library_order: vec!["SecretP2TopDeck".to_owned()],
            exile_face_down: vec!["SecretP2FaceDown".to_owned()],
        },
    ]
}

#[test]
fn open_vs_closed_visibility_and_host_authority_matrix() {
    assert_eq!(
        DecklistPrivacyMode::HostValidationOnly.to_decklist_visibility(),
        DecklistVisibility::Closed
    );
    assert_eq!(
        DecklistPrivacyMode::RevealCommandersOnly.to_decklist_visibility(),
        DecklistVisibility::Closed
    );
    assert_eq!(
        DecklistPrivacyMode::FullOpenDecklists.to_decklist_visibility(),
        DecklistVisibility::Open
    );

    // Exhaustive check across owners, viewers (opponents + spectators), and modes.
    for owner in 0u8..4 {
        for viewer in [None, Some(0), Some(1), Some(2), Some(3)] {
            let is_owner = viewer == Some(owner);

            // Closed blocks every non-owner, non-host-validator viewer.
            assert_eq!(
                can_viewer_inspect_decklist_pure(DecklistVisibility::Closed, viewer, owner, false),
                is_owner
            );
            // Host validator can validate legality even when Closed.
            assert!(can_viewer_inspect_decklist_pure(
                DecklistVisibility::Closed,
                viewer,
                owner,
                true
            ));
            // Open allows every viewer.
            assert!(can_viewer_inspect_decklist_pure(
                DecklistVisibility::Open,
                viewer,
                owner,
                false
            ));

            let host_only = evaluate_lobby_privacy_mask_for_viewer(
                DecklistPrivacyMode::HostValidationOnly,
                owner,
                viewer,
                false,
            );
            assert_eq!(host_only.exposes_decklist_cards(), is_owner);
            assert_eq!(host_only.exposes_commanders(), is_owner);
            assert_eq!(host_only.exposes_validation_messages(), is_owner);
            assert_eq!(host_only.is_redacted(), !is_owner);

            let cmd_only = evaluate_lobby_privacy_mask_for_viewer(
                DecklistPrivacyMode::RevealCommandersOnly,
                owner,
                viewer,
                false,
            );
            assert_eq!(cmd_only.exposes_decklist_cards(), is_owner);
            assert!(cmd_only.exposes_commanders());
            assert_eq!(cmd_only.exposes_validation_messages(), is_owner);
        }
    }

    // LobbyLaunchGuardState defaults to Closed, blocks non-host mutations, and locks cleanly.
    let mut guard = LobbyLaunchGuardState::new(4, 0).expect("4-seat guard");
    assert_eq!(guard.visibility, DecklistVisibility::Closed);
    let d_closed = guard.state_digest();

    assert_eq!(
        guard.set_visibility(1, DecklistVisibility::Open),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 1,
            host_seat: 0,
        })
    );
    guard
        .set_visibility(0, DecklistVisibility::Open)
        .expect("host opens");
    assert_ne!(guard.state_digest(), d_closed);
    guard
        .set_visibility(0, DecklistVisibility::Closed)
        .expect("host closes");
    assert_eq!(guard.state_digest(), d_closed);

    for s in 0u8..4 {
        guard.set_seat_ready(s, true).expect("ready");
        guard.mark_deck_validated(0, s).expect("validate closed");
    }
    assert_eq!(
        guard.verify_launch_ready(0),
        Err(LobbyBoundsError::MissingRule0Consensus)
    );
    guard.rule0_consensus = true;
    assert_eq!(
        guard.verify_launch_ready(0),
        Err(LobbyBoundsError::ReadyCheckNotLocked)
    );
    guard.lock_ready_check(0).expect("lock");
    assert_eq!(
        guard.set_visibility(0, DecklistVisibility::Open),
        Err(LobbyBoundsError::ReadyCheckLocked)
    );
    assert_eq!(
        guard.set_seat_ready(1, false),
        Err(LobbyBoundsError::ReadyCheckLocked)
    );
    assert_eq!(guard.verify_launch_ready(0), Ok(()));
    assert_eq!(
        guard.verify_launch_ready(2),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 2,
            host_seat: 0,
        })
    );
}

#[test]
fn rule0_preset_reproposal_veto_and_admin_privacy_switching() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let mut cfg = LobbyAdminPrivacyConfig::default();
    assert_eq!(
        cfg.set_privacy_mode_as_admin(p2, Some(p1), DecklistPrivacyMode::FullOpenDecklists),
        Err(LobbyPrivacyError::UnauthorizedAdmin {
            actor: p2,
            host: Some(p1),
        })
    );
    assert_eq!(
        cfg.set_privacy_mode_as_admin(p1, None, DecklistPrivacyMode::FullOpenDecklists),
        Err(LobbyPrivacyError::UnauthorizedAdmin {
            actor: p1,
            host: None,
        })
    );
    cfg.set_privacy_mode_as_admin(p1, Some(p1), DecklistPrivacyMode::RevealCommandersOnly)
        .expect("host sets mode");
    assert_eq!(cfg.privacy_mode, DecklistPrivacyMode::RevealCommandersOnly);

    let mut room = CommanderRoom::new("audit-pod", p1, "Host", "Deck A");
    room.join(p2, "Seat2", "Deck B").expect("p2 join");
    room.join(p3, "Seat3", "Deck C").expect("p3 join");

    // Zero timers are rejected fail-closed.
    let bad_timer = Rule0Agreement {
        turn_timer_secs: 0,
        ..Rule0Agreement::default()
    };
    assert!(matches!(
        room.propose_rule0(p1, bad_timer),
        Err(LobbyError::InvalidRule0Proposal(_))
    ));
    let bad_clock = Rule0Agreement {
        chess_clock_secs: 0,
        ..Rule0Agreement::default()
    };
    assert!(matches!(
        room.propose_rule0(p1, bad_clock),
        Err(LobbyError::InvalidRule0Proposal(_))
    ));

    // Reaching consensus then re-proposing a new bracket clears ready flags and consensus.
    let b2 = Rule0Agreement {
        power_bracket: PowerBracket::Core2,
        ..Rule0Agreement::default()
    };
    room.propose_rule0(p1, b2).expect("propose b2");
    assert_eq!(room.vote_rule0(p2, true), Ok(false));
    assert_eq!(room.vote_rule0(p3, true), Ok(true));
    room.advance_to_ready_check().expect("ready check");
    room.set_ready(p1, true).expect("p1 ready");
    assert_eq!(room.phase, RoomPhase::ReadyCheck);

    let b5 = Rule0Agreement {
        power_bracket: PowerBracket::Competitive5,
        ..Rule0Agreement::default()
    };
    room.propose_rule0(p1, b5).expect("re-propose b5");
    assert_eq!(room.phase, RoomPhase::Rule0Negotiation);
    assert!(room.seats.iter().all(|s| !s.ready));
    assert!(!room.seat(p2).expect("p2").rule0_vote_accepted);

    // Veto clears consensus and prevents advancing to ready check.
    assert_eq!(room.vote_rule0(p2, false), Ok(false));
    assert!(matches!(
        room.advance_to_ready_check(),
        Err(LobbyError::Rule0ConsensusRequired)
    ));
}

#[test]
fn anti_snipe_spectator_delay_and_hidden_zone_redaction_hold() {
    let seats = sample_zones();

    // Direct redaction hides opponent hands and everyone's library/face-down exile.
    let p1_view = redact_for_viewer(&seats, Some(PlayerId(1)));
    assert!(p1_view[0].exposes_card_name("SecretP1Hand"));
    assert!(!p1_view[0].exposes_card_name("SecretP1TopDeck"));
    assert!(!p1_view[0].exposes_card_name("SecretP1FaceDown"));
    assert!(p1_view[1].own_hand.is_none());
    assert!(!p1_view[1].exposes_card_name("SecretP2Hand"));
    assert!(!p1_view[1].exposes_card_name("SecretP2TopDeck"));
    assert!(!p1_view[1].exposes_card_name("SecretP2FaceDown"));

    // SpectatorFeed enforces exact delay boundary, handles backwards ticks without underflow,
    // overwrites same-tick pushes, and bounds buffer length to delay_ticks + 2.
    let mut feed = SpectatorFeed::new(DEFAULT_SPECTATOR_DELAY_TICKS);
    assert_eq!(feed.delay_ticks(), 30);
    feed.push_frame(100, &seats);
    feed.push_frame(100, &seats);
    assert_eq!(feed.buffered_len(), 1);
    assert!(feed.latest_visible(0).is_none());
    assert!(feed.latest_visible(99).is_none());
    assert!(feed.latest_visible(129).is_none());
    let vis = feed.latest_visible(130).expect("visible at exact delay");
    assert_eq!(vis.tick, 100);
    for v in &vis.views {
        assert!(v.own_hand.is_none());
        assert!(!v.exposes_card_name("SecretP1Hand"));
        assert!(!v.exposes_card_name("SecretP2Hand"));
        assert!(!v.exposes_card_name("SecretP1TopDeck"));
        assert!(!v.exposes_card_name("SecretP1FaceDown"));
    }

    // Ring buffer stays strictly bounded at delay_ticks + 2.
    for tick in 101..200 {
        feed.push_frame(tick, &seats);
    }
    assert_eq!(
        feed.buffered_len(),
        DEFAULT_SPECTATOR_DELAY_TICKS as usize + 2
    );

    // Extreme delay_ticks (u32::MAX) does not overflow or pre-allocate unboundedly.
    let mut extreme = SpectatorFeed::new(u32::MAX);
    assert_eq!(extreme.delay_ticks(), u32::MAX);
    extreme.push_frame(u64::MAX, &seats);
    assert!(extreme.latest_visible(0).is_none());
    assert!(extreme.latest_visible(u64::MAX).is_none());

    // Delay boundary remains exact even when capacity is capped at MAX_SPECTATOR_FEED_CAP.
    let mut capped = SpectatorFeed::new(u32::MAX);
    capped.push_frame(0, &seats);
    assert!(capped.latest_visible(u64::from(u32::MAX) - 1).is_none());
    assert_eq!(
        capped.latest_visible(u64::from(u32::MAX)).map(|f| f.tick),
        Some(0)
    );
    for tick in 1..=(MAX_SPECTATOR_FEED_CAP as u64 + 10) {
        capped.push_frame(tick, &seats);
    }
    assert_eq!(capped.buffered_len(), MAX_SPECTATOR_FEED_CAP);
    assert!(capped.latest_visible(u64::from(u32::MAX) - 1).is_none());
}
