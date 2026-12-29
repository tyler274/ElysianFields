//! Integration QA contracts for `ef-commander-dedicated-server`:
//! lifecycle config validation, pod slot capacity & drain safety, Rule-0
//! banlist hash parity & Closed visibility redaction, anti-replay sequence
//! window enforcement, and deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_commander_dedicated_server::{
    ALL_FOUR_SEATS_MASK, AdmissionGateError, AdmissionSeatSubmission, AdmissionViewerRole,
    AntiReplaySeqWindow, CloudPodLifecycleConfig, CloudPodLifecycleManager, DecklistVisibility,
    DedicatedServerShowcaseReport, MAX_POD_SLOTS, MAX_SEQ_WINDOW, PodLifecycleError,
    PodLifecyclePhase, SeqRejectReason, can_expose_admission_decklist,
    compute_admission_banlist_hash, resolve_ante_consensus, showcase_dedicated_server,
    showcase_dedicated_server_json, validate_pod_admission,
};

#[test]
fn cloud_pod_lifecycle_config_capacity_grace_and_handoff_digest() {
    let bad_zero = CloudPodLifecycleConfig {
        max_pod_slots: 0,
        ..CloudPodLifecycleConfig::default()
    };
    assert!(matches!(
        CloudPodLifecycleManager::new(bad_zero),
        Err(PodLifecycleError::InvalidConfig { .. })
    ));

    let bad_over = CloudPodLifecycleConfig {
        max_pod_slots: MAX_POD_SLOTS + 1,
        ..CloudPodLifecycleConfig::default()
    };
    assert!(matches!(
        bad_over.validate(),
        Err(PodLifecycleError::InvalidConfig { .. })
    ));

    let bad_grace = CloudPodLifecycleConfig {
        reconnect_grace_ticks: 0,
        ..CloudPodLifecycleConfig::default()
    };
    assert!(matches!(
        bad_grace.validate(),
        Err(PodLifecycleError::InvalidConfig { .. })
    ));

    let cfg = CloudPodLifecycleConfig {
        max_pod_slots: 2,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 20,
        drain_deadline_ticks: 5,
    };
    let mut mgr = CloudPodLifecycleManager::new(cfg).expect("valid config constructs");
    mgr.admit_pod(20, 0b0011, 1).expect("pod 20 admitted");
    assert!(matches!(
        mgr.admit_pod(20, 0b0001, 1),
        Err(PodLifecycleError::DuplicatePodId { pod_id: 20 })
    ));
    mgr.admit_pod(10, 0b0000, 2).expect("pod 10 admitted");
    assert!(matches!(
        mgr.admit_pod(30, 0b0001, 2),
        Err(PodLifecycleError::PodCapacityExceeded {
            active: 2,
            max_slots: 2,
        })
    ));
    assert!(matches!(
        mgr.touch_pod_activity(10, 1, 1),
        Err(PodLifecycleError::NonMonotonicTick { .. })
    ));

    mgr.mark_seat_disconnected(20, 0, 5)
        .expect("seat 0 disconnects");
    assert!(matches!(
        mgr.try_reconnect_seat(20, 4, 6),
        Err(PodLifecycleError::InvalidSeat { seat: 4 })
    ));
    assert!(matches!(
        mgr.try_reconnect_seat(20, 1, 6),
        Err(PodLifecycleError::SeatNotDisconnected {
            pod_id: 20,
            seat: 1
        })
    ));
    mgr.try_reconnect_seat(20, 0, 15)
        .expect("inclusive boundary reconnect succeeds");
    mgr.mark_seat_disconnected(20, 1, 16)
        .expect("seat 1 disconnects");
    assert!(matches!(
        mgr.try_reconnect_seat(20, 1, 27),
        Err(PodLifecycleError::ReconnectGraceExpired { .. })
    ));

    let evicted = mgr.evict_idle_pods(30).expect("idle eviction runs");
    assert_eq!(evicted, vec![10]);
    assert_eq!(mgr.pod_count(), 1);

    mgr.begin_sigterm_drain(31).expect("drain begins");
    assert!(matches!(
        mgr.admit_pod(99, 0b0001, 31),
        Err(PodLifecycleError::AdmissionRejectedDraining {
            phase: PodLifecyclePhase::Draining
        })
    ));
    assert_eq!(
        mgr.advance_drain(36).expect("deadline advances"),
        PodLifecyclePhase::HandoffReady
    );
    let m1 = mgr.build_handoff_manifest();
    let m2 = mgr.build_handoff_manifest();
    assert_eq!(m1, m2);
    assert_eq!(m1.handoff_digest_hex.len(), 16);

    mgr.mark_terminated(37).expect("termination succeeds");
    assert!(matches!(
        mgr.begin_sigterm_drain(38),
        Err(PodLifecycleError::InvalidPhaseTransition { .. })
    ));
}

#[test]
fn admission_gate_banlist_parity_visibility_redaction_and_ante_consensus() {
    let h1 = compute_admission_banlist_hash(&["Card B", " card a "], &["Unban X"]);
    let h2 = compute_admission_banlist_hash(&["CARD A", "card b", ""], &[" unban x "]);
    assert_eq!(h1, h2);

    assert!(can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Seat(1)
    ));
    assert!(can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::HostValidator
    ));
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Seat(2)
    ));
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Spectator
    ));

    let partial = resolve_ante_consensus(true, 0b0111, 0b1000);
    assert!(!partial.ante_active);
    assert_eq!(partial.starter_decks_at_risk, 0);
    assert_eq!(partial.learned_designs_at_risk, 0);

    let full = resolve_ante_consensus(true, ALL_FOUR_SEATS_MASK, 0);
    assert!(full.ante_active);
    assert_eq!(full.starter_decks_at_risk, 0);
    assert_eq!(full.learned_designs_at_risk, 0);

    let canary = "SECRET_CANARY_CARD_99";
    let make_sub = |seat: u8, hash: u64, opt_in: Option<bool>| AdmissionSeatSubmission {
        seat,
        player_id: format!("p{seat}"),
        banlist_hash: hash,
        ante_opt_in: opt_in,
        starter_deck_protected: true,
        decklist_cards: vec![format!("Land {seat}"), canary.to_owned()],
    };
    let subs = [
        make_sub(0, h1, Some(true)),
        make_sub(1, h1, Some(true)),
        make_sub(2, h1, Some(true)),
        make_sub(3, h1, Some(false)),
    ];

    let spec_a = validate_pod_admission(
        h1,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &subs,
    )
    .expect("valid admission resolves");
    let spec_b = validate_pod_admission(
        h1,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &subs,
    )
    .expect("repeat admission resolves");
    assert_eq!(spec_a, spec_b);
    assert!(!spec_a.ante_consensus.ante_active);
    for seat in &spec_a.seats {
        assert!(seat.decklist_redacted);
        assert!(!seat.leaks_any_canary(&[canary]));
    }

    let mut bad_hash = subs.clone();
    bad_hash[2].banlist_hash = h1 ^ 1;
    assert!(matches!(
        validate_pod_admission(
            h1,
            DecklistVisibility::Closed,
            AdmissionViewerRole::HostValidator,
            false,
            &bad_hash,
        ),
        Err(AdmissionGateError::BanlistHashMismatch { seat: 2, .. })
    ));

    let mut dup_seat = subs.clone();
    dup_seat[1].seat = 0;
    assert!(matches!(
        validate_pod_admission(
            h1,
            DecklistVisibility::Closed,
            AdmissionViewerRole::HostValidator,
            false,
            &dup_seat,
        ),
        Err(AdmissionGateError::DuplicateSeat { seat: 0 })
    ));

    let mut oob_seat = subs;
    oob_seat[3].seat = 9;
    assert!(matches!(
        validate_pod_admission(
            h1,
            DecklistVisibility::Closed,
            AdmissionViewerRole::HostValidator,
            false,
            &oob_seat,
        ),
        Err(AdmissionGateError::SeatOutOfRange { seat: 9 })
    ));
}

#[test]
fn anti_replay_seq_window_and_dedicated_server_showcase_determinism() {
    let mut win = AntiReplaySeqWindow::new();
    assert_eq!(win.accept(0), Err(SeqRejectReason::ZeroSequence));
    win.accept(10).expect("initial packet accepted");
    assert_eq!(win.highest_seq(), 10);
    assert_eq!(
        win.accept(10),
        Err(SeqRejectReason::DuplicateReplay { incoming: 10 })
    );
    win.accept(8).expect("in-window out-of-order accepted");
    assert_eq!(
        win.accept(8),
        Err(SeqRejectReason::DuplicateReplay { incoming: 8 })
    );
    assert!(matches!(
        win.accept(10 + MAX_SEQ_WINDOW + 1),
        Err(SeqRejectReason::OutOfWindowJump { .. })
    ));
    win.accept(10 + MAX_SEQ_WINDOW)
        .expect("exact upper jump accepted");
    assert!(matches!(
        win.accept(1),
        Err(SeqRejectReason::StaleTooOld { .. })
    ));

    let report_a = showcase_dedicated_server().expect("showcase succeeds");
    let report_b = showcase_dedicated_server().expect("repeat showcase succeeds");
    assert_eq!(report_a, report_b);

    let json = showcase_dedicated_server_json().expect("showcase JSON renders");
    let decoded: DedicatedServerShowcaseReport =
        serde_json::from_str(&json).expect("showcase JSON deserializes");
    assert_eq!(decoded, report_a);
}
