#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` + `bevy_replicon 0.45.11` integration tests for
//! [`MultiplayerPodRepliconPlugin`].

use bevy_replicon::prelude::*;
use ef_multiplayer_pod_server::{
    MultiplayerPodRepliconState, PodConfig, PodLifecycleSnapshot, PodPrivateDealWhisper,
    PodPrivateSeatHand, PodPublicClockStatus, PodServerResumeToken, build_pod_server_replicon_app,
    pod_seat_filter_or_deny_all, spawn_pod_lifecycle_entities, spawn_pod_private_hand,
    spawn_pod_private_hand_deny_all,
};
use ef_replicon_commander_sync::{
    SeatVisibilityFilter, SecretCanary, ServerWireCapture, audit_wire_matrix,
    connect_and_authorize_seat, connect_and_authorize_spectator,
};
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3};

#[test]
fn pod_server_plugin_registers_lifecycle_and_ticks_cleanly() {
    let mut app = build_pod_server_replicon_app("pod-host-test");
    {
        let mut state = app
            .world_mut()
            .resource_mut::<MultiplayerPodRepliconState>();
        let cfg = PodConfig::new("pod-alpha", 4).expect("valid pod config");
        let pod = state.host.create_pod(cfg).expect("create pod");
        pod.join_seat(
            0,
            "Alice",
            "Control Deck",
            "Azorius Commander",
            ef_net_session_sync::SeatZoneState::new(0, "Alice"),
        )
        .expect("seat 0");
        pod.join_seat(
            1,
            "Bob",
            "Midrange Deck",
            "Golgari Commander",
            ef_net_session_sync::SeatZoneState::new(1, "Bob"),
        )
        .expect("seat 1");
    }

    let (snap_e, clock_e) =
        spawn_pod_lifecycle_entities(app.world_mut(), "pod-alpha").expect("spawn lifecycle");

    for _ in 0..5 {
        app.update();
    }

    let snap = app
        .world()
        .get::<PodLifecycleSnapshot>(snap_e)
        .expect("lifecycle snapshot");
    let clock = app
        .world()
        .get::<PodPublicClockStatus>(clock_e)
        .expect("clock status");
    assert_eq!(snap.pod_id, "pod-alpha");
    assert_eq!(snap.seated_count, 2);
    assert_eq!(clock.server_tick, 5);
}

#[test]
fn pod_server_enforces_deny_all_default_and_three_tier_zero_leak() {
    let mut app = build_pod_server_replicon_app("pod-host-sec");
    {
        let mut state = app
            .world_mut()
            .resource_mut::<MultiplayerPodRepliconState>();
        let cfg = PodConfig::new("pod-sec-01", 4).expect("valid config");
        let _pod = state.host.create_pod(cfg).expect("create pod");
    }
    let _ = spawn_pod_lifecycle_entities(app.world_mut(), "pod-sec-01").expect("spawn lifecycle");

    let seats = [
        connect_and_authorize_seat(&mut app, SEAT_0),
        connect_and_authorize_seat(&mut app, SEAT_1),
        connect_and_authorize_seat(&mut app, SEAT_2),
        connect_and_authorize_seat(&mut app, SEAT_3),
    ];
    let spectator = connect_and_authorize_spectator(&mut app);

    // Default #[require(SeatVisibilityFilter)] MUST deny all (mask 0).
    let default_hand = app
        .world_mut()
        .spawn((
            Replicated,
            PodPrivateSeatHand {
                pod_id: "pod-sec-01".to_owned(),
                owner_seat: 0,
                card_names: vec!["POD_DEFAULT_DENY_ALL_CANARY".to_owned()],
            },
        ))
        .id();
    assert_eq!(
        app.world()
            .get::<SeatVisibilityFilter>(default_hand)
            .expect("auto-required filter")
            .raw_mask(),
        0
    );

    // Explicit deny-all helper.
    let _ = spawn_pod_private_hand_deny_all(
        app.world_mut(),
        PodPrivateSeatHand {
            pod_id: "pod-sec-01".to_owned(),
            owner_seat: 1,
            card_names: vec!["POD_EXPLICIT_DENY_ALL_CANARY".to_owned()],
        },
    );

    // Per-seat private hands.
    for i in 0..4_u8 {
        let _ = spawn_pod_private_hand(
            app.world_mut(),
            PodPrivateSeatHand {
                pod_id: "pod-sec-01".to_owned(),
                owner_seat: i,
                card_names: vec![format!("POD_SEAT_{i}_HAND_CANARY")],
            },
        );
    }

    // Two-seat private deal whisper (seat 0 + seat 2 only).
    let deal_filter = SeatVisibilityFilter::whisper(SEAT_0, SEAT_2);
    app.world_mut().spawn((
        Replicated,
        deal_filter,
        PodPrivateDealWhisper {
            pod_id: "pod-sec-01".to_owned(),
            deal_id: 77,
            terms_text: "POD_DEAL_0_2_SECRET_CANARY".to_owned(),
        },
    ));

    // Tier-3 resume token accidentally marked `Replicated` MUST be stripped before send.
    let token_entity = app
        .world_mut()
        .spawn((
            Replicated,
            PodServerResumeToken {
                pod_id: "pod-sec-01".to_owned(),
                seat_index: 0,
                token_secret: "POD_TIER3_RESUME_TOKEN_CANARY".to_owned(),
            },
        ))
        .id();

    let mut capture = ServerWireCapture::new();
    for _ in 0..4 {
        app.update();
        let _ = capture.drain_server_messages(&mut app);
    }

    assert!(app.world().get::<Replicated>(token_entity).is_none());
    assert_eq!(
        app.world()
            .resource::<MultiplayerPodRepliconState>()
            .tier3_tokens_stripped,
        1
    );

    // Tier-2 and Tier-3 secret canaries (0 unauthorized bytes allowed).
    let mut canaries = vec![
        SecretCanary {
            label: "default_deny_all".to_owned(),
            bytes: b"POD_DEFAULT_DENY_ALL_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
        SecretCanary {
            label: "explicit_deny_all".to_owned(),
            bytes: b"POD_EXPLICIT_DENY_ALL_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
        SecretCanary {
            label: "deal_0_2".to_owned(),
            bytes: b"POD_DEAL_0_2_SECRET_CANARY".to_vec(),
            authorized_seat_mask: (1 << 0) | (1 << 2),
        },
        SecretCanary {
            label: "tier3_resume".to_owned(),
            bytes: b"POD_TIER3_RESUME_TOKEN_CANARY".to_vec(),
            authorized_seat_mask: 0,
        },
    ];
    for i in 0..4_u8 {
        canaries.push(SecretCanary {
            label: format!("seat_{i}_hand"),
            bytes: format!("POD_SEAT_{i}_HAND_CANARY").into_bytes(),
            authorized_seat_mask: 1 << i,
        });
    }

    let views = vec![
        ("seat-0".to_owned(), Some(0), capture.bytes_for(seats[0])),
        ("seat-1".to_owned(), Some(1), capture.bytes_for(seats[1])),
        ("seat-2".to_owned(), Some(2), capture.bytes_for(seats[2])),
        ("seat-3".to_owned(), Some(3), capture.bytes_for(seats[3])),
        ("spectator".to_owned(), None, capture.bytes_for(spectator)),
    ];

    let report = audit_wire_matrix(&views, &canaries, true).expect("zero byte leak");
    assert!(report.total_bytes_scanned > 0);
    assert_eq!(report.authorized_hits_verified, 6);
    assert!(report.unauthorized_pairs_checked > 0);

    // Explicitly verify Tier-1 public lifecycle snapshot reached all 4 seats AND spectator.
    for &entity in seats.iter().chain(std::iter::once(&spectator)) {
        assert!(
            capture
                .bytes_for(entity)
                .windows(b"pod-sec-01".len())
                .any(|w| w == b"pod-sec-01"),
            "Tier-1 public pod lifecycle snapshot must reach all seats and spectator"
        );
    }
}

#[test]
fn pod_server_seats_outside_four_seat_filter_fail_closed() {
    assert_eq!(pod_seat_filter_or_deny_all(0).raw_mask(), 0b0001);
    assert_eq!(pod_seat_filter_or_deny_all(3).raw_mask(), 0b1000);
    assert_eq!(pod_seat_filter_or_deny_all(4).raw_mask(), 0);
    assert_eq!(pod_seat_filter_or_deny_all(5).raw_mask(), 0);
}
