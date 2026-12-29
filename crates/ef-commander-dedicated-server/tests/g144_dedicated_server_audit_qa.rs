#![forbid(unsafe_code)]

use ef_commander_dedicated_server::{
    ADMISSION_POD_SEATS, AdmissionSeatSubmission, AdmissionViewerRole, AntiReplaySeqWindow,
    CloudPodLifecycleConfig, CloudPodLifecycleManager, DecklistVisibility, PodLifecycleError,
    PodLifecyclePhase, SeqRejectReason, can_expose_admission_decklist,
    compute_admission_banlist_hash, resolve_ante_consensus, validate_pod_admission,
};

fn sample_submissions(banlist_hash: u64) -> [AdmissionSeatSubmission; ADMISSION_POD_SEATS] {
    [
        AdmissionSeatSubmission {
            seat: 0,
            player_id: "seat-0".to_owned(),
            banlist_hash,
            ante_opt_in: Some(true),
            starter_deck_protected: true,
            decklist_cards: vec!["CANARY_ALPHA_0".to_owned(), "Sol Ring".to_owned()],
        },
        AdmissionSeatSubmission {
            seat: 1,
            player_id: "seat-1".to_owned(),
            banlist_hash,
            ante_opt_in: Some(true),
            starter_deck_protected: true,
            decklist_cards: vec!["CANARY_BETA_1".to_owned(), "Command Tower".to_owned()],
        },
        AdmissionSeatSubmission {
            seat: 2,
            player_id: "seat-2".to_owned(),
            banlist_hash,
            ante_opt_in: Some(true),
            starter_deck_protected: true,
            decklist_cards: vec!["CANARY_GAMMA_2".to_owned(), "Arcane Signet".to_owned()],
        },
        AdmissionSeatSubmission {
            seat: 3,
            player_id: "seat-3".to_owned(),
            banlist_hash,
            ante_opt_in: Some(false),
            starter_deck_protected: true,
            decklist_cards: vec!["CANARY_DELTA_3".to_owned(), "Mind Stone".to_owned()],
        },
    ]
}

#[test]
fn banlist_hash_ignores_invisible_bidi_and_control_chars() {
    let canonical =
        compute_admission_banlist_hash(&["Sol Ring", "Mana Crypt"], &["Coalition Victory"]);
    let obfuscated = compute_admission_banlist_hash(
        &[
            "Mana\u{200B} Crypt\u{202E}",
            "Sol\u{00AD}\u{FEFF}\u{061C}\u{180E} Ring\u{2060}\x07",
            "\u{200B}\u{202E}\u{FEFF}",
        ],
        &["Coalition\u{2066} Victory\u{2069}\n"],
    );
    assert_eq!(canonical, obfuscated);
}

#[test]
fn closed_admission_snapshot_redacts_all_opponent_and_spectator_canaries() {
    let hash = compute_admission_banlist_hash(&["Mana Crypt"], &[]);
    let subs = sample_submissions(hash);
    let canaries = [
        "CANARY_ALPHA_0",
        "CANARY_BETA_1",
        "CANARY_GAMMA_2",
        "CANARY_DELTA_3",
    ];

    let spec_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &subs,
    )
    .expect("valid pod admission");
    assert!(!spec_snap.ante_consensus.ante_active);
    assert_eq!(spec_snap.ante_consensus.starter_decks_at_risk, 0);
    assert_eq!(spec_snap.ante_consensus.learned_designs_at_risk, 0);
    for seat in &spec_snap.seats {
        assert!(seat.decklist_redacted);
        assert!(seat.visible_decklist_cards.is_empty());
        assert!(!seat.leaks_any_canary(&canaries));
    }

    let p1_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Seat(1),
        true,
        &subs,
    )
    .expect("valid p1 projection");
    assert!(!p1_snap.seats[1].decklist_redacted);
    assert!(p1_snap.seats[1].leaks_any_canary(&["CANARY_BETA_1"]));
    for idx in [0, 2, 3] {
        assert!(p1_snap.seats[idx].decklist_redacted);
        assert!(!p1_snap.seats[idx].leaks_any_canary(&canaries));
    }

    let host_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &subs,
    )
    .expect("valid host projection");
    for seat in &host_snap.seats {
        assert!(!seat.decklist_redacted);
        assert!(!seat.visible_decklist_cards.is_empty());
    }
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        0,
        AdmissionViewerRole::Seat(2)
    ));
}

#[test]
fn ante_consensus_and_anti_replay_window_fail_closed() {
    let overlapping = resolve_ante_consensus(true, 0b1111, 0b0001);
    assert!(!overlapping.ante_active);
    assert_eq!(overlapping.starter_decks_at_risk, 0);
    assert_eq!(overlapping.learned_designs_at_risk, 0);

    let unanimous = resolve_ante_consensus(true, 0b1111, 0b0000);
    assert!(unanimous.ante_active);

    let mut win = AntiReplaySeqWindow::new();
    assert_eq!(win.accept(0), Err(SeqRejectReason::ZeroSequence));
    assert!(win.accept(1).is_ok());
    assert_eq!(
        win.accept(1),
        Err(SeqRejectReason::DuplicateReplay { incoming: 1 })
    );
    assert_eq!(
        win.accept(66),
        Err(SeqRejectReason::OutOfWindowJump {
            highest: 1,
            incoming: 66
        })
    );
    assert!(win.accept(65).is_ok());
    assert_eq!(
        win.accept(1),
        Err(SeqRejectReason::StaleTooOld {
            highest: 65,
            incoming: 1
        })
    );
}

#[test]
fn cloud_pod_lifecycle_blocks_admission_after_drain_and_enforces_grace() {
    let cfg = CloudPodLifecycleConfig {
        max_pod_slots: 2,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 20,
        drain_deadline_ticks: 15,
    };
    let mut mgr = CloudPodLifecycleManager::new(cfg).expect("valid config");
    assert!(mgr.admit_pod(100, 0b0011, 1).is_ok());
    assert!(mgr.mark_seat_disconnected(100, 1, 5).is_ok());
    assert!(mgr.try_reconnect_seat(100, 1, 15).is_ok());
    assert!(mgr.mark_seat_disconnected(100, 1, 20).is_ok());
    assert!(matches!(
        mgr.try_reconnect_seat(100, 1, 31),
        Err(PodLifecycleError::ReconnectGraceExpired { .. })
    ));

    assert!(mgr.begin_sigterm_drain(32).is_ok());
    assert_eq!(mgr.phase(), PodLifecyclePhase::Draining);
    assert!(matches!(
        mgr.admit_pod(101, 0b0001, 33),
        Err(PodLifecycleError::AdmissionRejectedDraining {
            phase: PodLifecyclePhase::Draining
        })
    ));
    let manifest_a = mgr.build_handoff_manifest();
    let manifest_b = mgr.build_handoff_manifest();
    assert_eq!(manifest_a.handoff_digest_hex, manifest_b.handoff_digest_hex);
}
