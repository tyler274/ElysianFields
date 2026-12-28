//! Integration tests for `ef-inscryption-genre-bridge`.

use ef_inscryption_genre_bridge::{
    DEFAULT_BRIDGE_SEED, DormantCartridgeStatus, GenreBridgeError, GenreNode, GenreRouter,
    InscryptionGenreBridgeReport, RunContext, base_transition_latency_ms, is_transition_legal,
    legal_targets_from, run_inscryption_genre_bridge_showcase,
    run_inscryption_genre_bridge_showcase_json, transition_matrix,
};
use ef_interactive_duel::PlayMode;
use ef_playable_shell::{AudioDistributionMode, LaunchModeId};

#[test]
fn all_six_genre_nodes_expose_stable_slugs_labels_and_mappings() {
    assert_eq!(GenreNode::ALL.len(), 6);
    assert_eq!(GenreNode::LIVE.len(), 5);

    let slugs: Vec<&str> = GenreNode::ALL.iter().map(|n| n.slug()).collect();
    assert_eq!(
        slugs,
        vec![
            "tabletop_mtg_duel",
            "stage3d_acted_play",
            "roguelike_sts_map",
            "pvpve_betrayal_lobby",
            "tutorial_coach",
            "clinic_minigame",
        ]
    );

    assert_eq!(
        GenreNode::TabletopMtgDuel.launch_mode_id(),
        Some(LaunchModeId::CommanderPod)
    );
    assert_eq!(
        GenreNode::Stage3dActedPlay.play_mode(),
        Some(PlayMode::Stage3d)
    );
    assert_eq!(
        GenreNode::RoguelikeStsMap.play_mode(),
        Some(PlayMode::Roguelike)
    );
    assert_eq!(
        GenreNode::PvPvEBetrayalLobby.play_mode(),
        Some(PlayMode::PvPvE)
    );
    assert_eq!(
        GenreNode::TutorialCoach.play_mode(),
        Some(PlayMode::Tutorial)
    );
    assert!(GenreNode::ClinicMinigame.is_dormant());
    assert_eq!(GenreNode::ClinicMinigame.launch_mode_id(), None);
    assert_eq!(GenreNode::ClinicMinigame.play_mode(), None);
}

#[test]
fn transition_matrix_covers_all_36_directed_edges_and_disallows_self_loops() {
    let matrix = transition_matrix();
    assert_eq!(matrix.len(), 36);
    for node in GenreNode::ALL {
        assert!(!is_transition_legal(node, node));
        let entry = matrix
            .iter()
            .find(|r| r.from == node && r.to == node)
            .expect("self edge present");
        assert!(!entry.allowed);
        assert_eq!(entry.base_latency_ms, 0);
    }
    let legal_count = matrix.iter().filter(|r| r.allowed).count();
    assert_eq!(legal_count, 16);
}

#[test]
fn all_declared_legal_transitions_succeed_and_update_active_session() {
    for &from in &GenreNode::LIVE {
        for &to in legal_targets_from(from) {
            let mut router =
                GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, from).expect("valid start");
            let receipt = router.transition_to(to).expect("legal transition succeeds");
            assert_eq!(receipt.from, from);
            assert_eq!(receipt.to, to);
            assert_eq!(router.active_node(), to);
            assert_eq!(router.active_session().map(|s| s.mode()), to.play_mode());
            assert_eq!(router.history().len(), 1);
            assert_eq!(router.snapshots().len(), 1);
        }
    }
}

#[test]
fn illegal_live_transitions_fail_closed_without_mutating_state() {
    let restricted_pairs = [
        (GenreNode::TutorialCoach, GenreNode::RoguelikeStsMap),
        (GenreNode::TutorialCoach, GenreNode::PvPvEBetrayalLobby),
        (GenreNode::RoguelikeStsMap, GenreNode::TutorialCoach),
        (GenreNode::PvPvEBetrayalLobby, GenreNode::TutorialCoach),
        (GenreNode::TabletopMtgDuel, GenreNode::TabletopMtgDuel),
    ];

    for (from, to) in restricted_pairs {
        let mut router =
            GenreRouter::new("march-7th", DEFAULT_BRIDGE_SEED, from).expect("valid router");
        let before = router.context().digest();
        let err = router
            .transition_to(to)
            .expect_err("illegal transition must fail");
        assert_eq!(err, GenreBridgeError::IllegalTransition { from, to });
        assert_eq!(router.active_node(), from);
        assert_eq!(router.context().digest(), before);
        assert!(router.history().is_empty());
        assert!(router.snapshots().is_empty());
    }
}

#[test]
fn dormant_clinic_minigame_cannot_be_used_as_starting_node() {
    let err = GenreRouter::new("dan-heng", DEFAULT_BRIDGE_SEED, GenreNode::ClinicMinigame)
        .expect_err("dormant start node must be blocked");
    assert_eq!(
        err,
        GenreBridgeError::DormantEntrypointBlocked {
            from: GenreNode::ClinicMinigame,
            target: GenreNode::ClinicMinigame,
        }
    );
}

#[test]
fn dormant_clinic_minigame_is_isolated_from_every_live_node() {
    let router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let audit = router.audit_dormant_clinic_isolation();
    assert_eq!(audit.cartridge_status, DormantCartridgeStatus::Unmounted);
    assert_eq!(audit.incoming_allowed_edges, 0);
    assert_eq!(audit.outgoing_allowed_edges, 0);
    assert!(audit.all_live_probes_blocked);
    assert!(audit.isolated);
}

#[test]
fn run_context_rejects_empty_player_id() {
    let err = RunContext::new("   ", 7).expect_err("empty player id must fail");
    assert!(matches!(
        err,
        GenreBridgeError::InvalidContextField {
            field: "player_id",
            ..
        }
    ));
}

#[test]
fn cross_genre_run_context_preserves_state_across_full_genre_tour() {
    let mut router =
        GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TutorialCoach).expect("router");
    router.context_mut().active_deck_id = "belobog-ramparts-v2".to_owned();
    router.context_mut().max_unlocked_book = 3;
    router.context_mut().audio_mode = AudioDistributionMode::NonCommercial;
    router.context_mut().roguelike_ascension = 2;
    let _ = router
        .context_mut()
        .curio_tags
        .insert("curio-lucky-mask".to_owned());

    let tutorial_report = router
        .execute_active_mode_script()
        .expect("tutorial script completes");
    assert!(tutorial_report.session_complete);

    let _ = router
        .transition_to(GenreNode::Stage3dActedPlay)
        .expect("to stage3d");
    let _ = router
        .transition_to(GenreNode::RoguelikeStsMap)
        .expect("to roguelike");
    let _ = router
        .transition_to(GenreNode::PvPvEBetrayalLobby)
        .expect("to pvpve");
    let _ = router
        .transition_to(GenreNode::TabletopMtgDuel)
        .expect("to duel");

    let ctx = router.context();
    assert_eq!(ctx.player_id, "stelle");
    assert_eq!(ctx.seed, DEFAULT_BRIDGE_SEED);
    assert_eq!(ctx.active_deck_id, "belobog-ramparts-v2");
    assert_eq!(ctx.max_unlocked_book, 3);
    assert_eq!(ctx.audio_mode, AudioDistributionMode::NonCommercial);
    assert_eq!(ctx.roguelike_ascension, 2);
    assert!(ctx.curio_tags.contains("curio-lucky-mask"));
    assert!(ctx.completed_lessons.contains("mana-and-casting"));
    assert!(ctx.last_stage3d_act_id.is_some());
    assert!(ctx.roguelike_boss_cleared);
    assert!(ctx.roguelike_nodes_cleared > 0);
    assert!(ctx.last_pvpve_phase.is_some());
    assert_eq!(ctx.transition_count, 4);
    assert_eq!(ctx.dormant_clinic_status, DormantCartridgeStatus::Unmounted);
    assert_ne!(ctx.save_checksum_fnv1a64, 0);
}

#[test]
fn zero_ms_skip_flag_eliminates_latency_across_all_transitions() {
    let mut router = GenreRouter::new("himeko", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    router.set_skip_transitions(true);

    let r1 = router
        .transition_to(GenreNode::Stage3dActedPlay)
        .expect("stage3d skip");
    let r2 = router
        .transition_to(GenreNode::RoguelikeStsMap)
        .expect("roguelike skip");
    let r3 = router
        .transition_to(GenreNode::PvPvEBetrayalLobby)
        .expect("pvpve skip");
    let r4 = router
        .transition_to(GenreNode::TabletopMtgDuel)
        .expect("duel skip");

    for receipt in [&r1, &r2, &r3, &r4] {
        assert!(receipt.instant_skip_used);
        assert_eq!(receipt.latency_ms, 0);
        assert!(
            receipt
                .emitted_cues
                .iter()
                .any(|c| c == "genre.transition.skip_0ms")
        );
    }
    assert_eq!(router.context().total_transition_latency_ms, 0);
}

#[test]
fn non_skip_transitions_accumulate_canonical_choreography_latency() {
    let mut router =
        GenreRouter::new("welt", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel).expect("router");
    assert!(!router.context().skip_transitions_instant);

    let expected_1 =
        base_transition_latency_ms(GenreNode::TabletopMtgDuel, GenreNode::Stage3dActedPlay);
    let expected_2 =
        base_transition_latency_ms(GenreNode::Stage3dActedPlay, GenreNode::RoguelikeStsMap);
    assert!(expected_1 > 0 && expected_2 > 0);

    let r1 = router
        .transition_to(GenreNode::Stage3dActedPlay)
        .expect("to stage3d");
    let r2 = router
        .transition_to(GenreNode::RoguelikeStsMap)
        .expect("to roguelike");

    assert!(!r1.instant_skip_used && !r2.instant_skip_used);
    assert_eq!(r1.latency_ms, expected_1);
    assert_eq!(r2.latency_ms, expected_2);
    assert_eq!(
        router.context().total_transition_latency_ms,
        expected_1 + expected_2
    );
}

#[test]
fn interrupted_transition_rolls_back_atomically_preserving_context_and_session() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let _ = router
        .context_mut()
        .curio_tags
        .insert("curio-gold-dice".to_owned());
    let before_digest = router.context().digest();
    let before_history = router.history().len();
    let before_mode = router.active_session().map(|s| s.mode());

    let err = router
        .transition_with_fault(GenreNode::Stage3dActedPlay, "audio_stem_handoff")
        .expect_err("injected fault must fail");
    assert_eq!(
        err,
        GenreBridgeError::TransitionInterrupted {
            from: GenreNode::TabletopMtgDuel,
            to: GenreNode::Stage3dActedPlay,
            stage: "audio_stem_handoff".to_owned(),
            rolled_back: true,
        }
    );

    assert_eq!(router.active_node(), GenreNode::TabletopMtgDuel);
    assert_eq!(router.context().digest(), before_digest);
    assert!(router.context().last_stage3d_act_id.is_none());
    assert_eq!(router.history().len(), before_history);
    assert_eq!(router.active_session().map(|s| s.mode()), before_mode);
    assert_eq!(router.rollback_count(), 1);
    assert!(router.last_error().is_some());
}

#[test]
fn interrupted_transition_never_leaves_partial_snapshot_in_history() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let _ = router
        .transition_to(GenreNode::RoguelikeStsMap)
        .expect("step 1");
    let _ = router
        .transition_with_fault(GenreNode::PvPvEBetrayalLobby, "lobby_handshake")
        .expect_err("fault rolls back");
    assert_eq!(router.history().len(), 1);
    assert_eq!(router.snapshots().len(), 1);
    assert_eq!(router.active_node(), GenreNode::RoguelikeStsMap);

    // Subsequent clean transition succeeds seamlessly.
    let ok = router
        .transition_to(GenreNode::PvPvEBetrayalLobby)
        .expect("retry succeeds");
    assert_eq!(ok.to, GenreNode::PvPvEBetrayalLobby);
    assert_eq!(router.history().len(), 2);
    assert_eq!(router.rollback_count(), 1);
    assert!(router.last_error().is_none());
}

#[test]
fn snapshot_restore_verifies_digest_and_resyncs_active_session() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let snap = router.capture_snapshot();
    assert!(snap.verify_digest());

    let _ = router
        .transition_to(GenreNode::RoguelikeStsMap)
        .expect("advance");
    assert_eq!(router.active_node(), GenreNode::RoguelikeStsMap);

    router.restore_snapshot(&snap).expect("restore clean");
    assert_eq!(router.active_node(), GenreNode::TabletopMtgDuel);
    assert_eq!(router.context().digest(), snap.context.digest());
    assert!(router.history().is_empty());
    assert_eq!(
        router.active_session().map(|s| s.mode()),
        Some(PlayMode::Commander)
    );
}

#[test]
fn tampered_snapshot_fails_closed_with_digest_mismatch() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let mut snap = router.capture_snapshot();
    snap.context.roguelike_shards = 999_999;
    assert!(!snap.verify_digest());

    let err = router
        .restore_snapshot(&snap)
        .expect_err("tampered snapshot must fail");
    assert!(matches!(
        err,
        GenreBridgeError::SnapshotDigestMismatch { .. }
    ));
}

#[test]
fn snapshot_with_dormant_node_fails_closed_even_if_re_signed() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel)
        .expect("router");
    let mut snap = router.capture_snapshot();
    snap.active_node = GenreNode::ClinicMinigame;
    snap.digest = ef_inscryption_genre_bridge::GenreSnapshot::compute_digest(
        snap.snapshot_id,
        snap.active_node,
        &snap.context,
        snap.history_len,
    );

    let err = router
        .restore_snapshot(&snap)
        .expect_err("dormant snapshot must fail");
    assert!(matches!(
        err,
        GenreBridgeError::DormantEntrypointBlocked {
            target: GenreNode::ClinicMinigame,
            ..
        }
    ));
}

#[test]
fn router_sequence_is_bit_for_bit_deterministic() {
    let run = || {
        let mut router =
            GenreRouter::new("stelle", 77_777, GenreNode::TutorialCoach).expect("router");
        router.set_skip_transitions(true);
        let _ = router
            .execute_active_mode_script()
            .expect("tutorial script");
        let _ = router
            .transition_to(GenreNode::TabletopMtgDuel)
            .expect("duel");
        let _ = router
            .transition_to(GenreNode::Stage3dActedPlay)
            .expect("stage3d");
        let _ = router
            .transition_to(GenreNode::RoguelikeStsMap)
            .expect("roguelike");
        let _ = router
            .transition_to(GenreNode::PvPvEBetrayalLobby)
            .expect("pvpve");
        (router.history().to_vec(), router.context().digest())
    };

    let (h1, d1) = run();
    let (h2, d2) = run();
    assert_eq!(h1, h2);
    assert_eq!(d1, d2);
}

#[test]
fn execute_active_mode_script_works_on_stage3d_and_updates_cleared_volumes() {
    let mut router = GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::Stage3dActedPlay)
        .expect("router");
    let report = router
        .execute_active_mode_script()
        .expect("stage3d script completes");
    assert!(report.session_complete);
    assert!(router.context().cleared_volumes.contains(&0));
}

#[test]
fn showcase_and_showcase_json_verify_all_subsystems_and_round_trip() {
    let r1 = run_inscryption_genre_bridge_showcase().expect("showcase 1");
    let r2 = run_inscryption_genre_bridge_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
    assert!(r1.all_checks_passed);
    assert_eq!(r1.total_genre_nodes, 6);
    assert_eq!(r1.live_genre_nodes, 5);
    assert_eq!(r1.legal_transition_edges, 16);
    assert_eq!(r1.blocked_transition_edges, 20);
    assert!(r1.zero_ms_skip_verified);
    assert!(r1.context_preserved_verified);
    assert!(r1.rollback_verified);
    assert!(r1.snapshot_restore_verified);
    assert!(r1.dormant_clinic_audit.isolated);
    assert_eq!(r1.shell_modes_launched, 6);
    assert!(r1.roguelike_boss_defeated);
    assert!(r1.pvpve_economy_conserved);
    assert_eq!(r1.pvpve_player_count, 4);
    assert_eq!(r1.stage3d_skip_blocking_ms, 0);
    assert_eq!(r1.duel_modes_verified, 6);

    let json = run_inscryption_genre_bridge_showcase_json().expect("showcase json");
    let parsed: InscryptionGenreBridgeReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(parsed, r1);
}

#[test]
fn genre_nodes_matrix_errors_and_showcase_json_are_ascii_only() {
    for node in GenreNode::ALL {
        assert!(node.slug().is_ascii());
        assert!(node.label().is_ascii());
    }

    let matrix_json = serde_json::to_string_pretty(&transition_matrix()).expect("matrix json");
    assert!(matrix_json.is_ascii());

    let errors = [
        GenreBridgeError::IllegalTransition {
            from: GenreNode::TutorialCoach,
            to: GenreNode::RoguelikeStsMap,
        },
        GenreBridgeError::DormantEntrypointBlocked {
            from: GenreNode::TabletopMtgDuel,
            target: GenreNode::ClinicMinigame,
        },
        GenreBridgeError::TransitionInterrupted {
            from: GenreNode::TabletopMtgDuel,
            to: GenreNode::Stage3dActedPlay,
            stage: "audio_stem_handoff".to_owned(),
            rolled_back: true,
        },
    ];
    for err in errors {
        let msg = err.to_string();
        assert!(msg.is_ascii(), "error display must be ASCII-only: {msg}");
    }

    let showcase_json = run_inscryption_genre_bridge_showcase_json().expect("showcase json");
    assert!(showcase_json.is_ascii());
}

#[test]
fn showcase_and_router_snapshots_are_byte_identical_and_deterministic() {
    let json_1 = run_inscryption_genre_bridge_showcase_json().expect("showcase json 1");
    let json_2 = run_inscryption_genre_bridge_showcase_json().expect("showcase json 2");
    assert_eq!(json_1, json_2);
    assert!(json_1.is_ascii());

    let parsed: InscryptionGenreBridgeReport =
        serde_json::from_str(&json_1).expect("deserialize showcase");
    let json_3 = serde_json::to_string_pretty(&parsed).expect("re-serialize showcase");
    assert_eq!(json_3, json_1);

    let mut router =
        GenreRouter::new("stelle", DEFAULT_BRIDGE_SEED, GenreNode::TutorialCoach).expect("router");
    let _ = router
        .execute_active_mode_script()
        .expect("tutorial script");
    let _ = router
        .transition_to(GenreNode::TabletopMtgDuel)
        .expect("to duel");
    let snap = router.capture_snapshot();
    let snap_json_1 = serde_json::to_string_pretty(&snap).expect("serialize snapshot");
    assert!(snap_json_1.is_ascii());
    let snap_rt: ef_inscryption_genre_bridge::GenreSnapshot =
        serde_json::from_str(&snap_json_1).expect("deserialize snapshot");
    let snap_json_2 = serde_json::to_string_pretty(&snap_rt).expect("re-serialize snapshot");
    assert_eq!(snap_json_1, snap_json_2);
    assert!(snap_rt.verify_digest());
}
