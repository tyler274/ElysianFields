#![forbid(unsafe_code)]
//! Deep cross-layer integration test suite spanning rules, match controller,
//! Commander lobby, session sync, live client loop, Stage3D theater, and HUD telemetry.

use ef_arena_telemetry_hud::{
    ColorVisionProfile, DEFAULT_MAX_DRAW_CALL_BUDGET, WCAG_AA_MIN_CONTRAST_X100,
    WCAG_AAA_MIN_CONTRAST_X100, all_shape_glyphs_unique, build_arena_telemetry_hud,
};
use ef_commander_lobby::{
    CommanderRoom, EmoteId, EmoteWheel, PowerBracket, ResumeTokenStore, RoomEvent, RoomPhase,
    RopeTimerState, Rule0Agreement, SeatZoneSnapshot, SpectatorFeed, build_reconnect_catchup,
    redact_for_viewer, simulate_commander_lobby_session,
};
use ef_formal_proofs::{
    BoundedClientQueue, BoundedUiHistory, CheckedManaPool, CommanderDamageLedger,
    ContrastCheckModel, KANI_HARNESS_COUNT, LoopGuardModel, ProofZone, RedactionViewModel,
    SpoilerGateModel, SubgameDepthGuard, ZoneLedger, run_formal_proofs_showcase,
};
use ef_live_client_loop::{
    ActiveSessionKind, ClientError, ClientEvent, ClientScreen, ClientSessionState,
    run_live_client_loop_showcase,
};
use ef_match_controller::{ParityAxisKind, evaluate_arena_parity_matrix, fnv1a_64};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, ColorIdentity, CommanderTracker, FormatRules, GameAction,
    GameEngine, LETHAL_COMMANDER_DAMAGE, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId,
    ObjectMetadata, PlayerId, PlayerStatus, ZoneKind,
};
use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp, SeatZoneState,
    SyncEnvelopeKind, run_net_session_sync_showcase,
};
use ef_stage3d_theater_player::{
    DistributionProfile, PlaybackSpeedMode, Stage3dTheaterPlayer, run_stage3d_theater_showcase,
    volume_book_ordinal,
};

fn make_meta(id: u64, def: &str, name: &str, owner: PlayerId, kind: CardKind) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(def),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: ef_mtg_rules::SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: std::collections::BTreeSet::new(),
        commander_status: ef_mtg_rules::CommanderStatus::Standard,
        target_requirement: ef_mtg_rules::TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: ef_mtg_rules::SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_sync_pod() -> Vec<SeatZoneState> {
    let names = ["Stelle", "March 7th", "Dan Heng", "Himeko"];
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut seat = SeatZoneState::new(i, (*name).to_owned());
            seat.command_zone = vec![format!("{name}, Trailblazer")];
            seat.hand = vec![format!("HiddenHand_{i}"), format!("ArcaneSignet_{i}")];
            seat.library = vec![format!("HiddenLib_{i}"), format!("NextDraw_{i}")];
            seat.exile_face_down = vec![format!("HiddenExile_{i}")];
            seat
        })
        .collect()
}

#[test]
fn rules_engine_conserves_objects_and_tracks_mana_and_commander_damage() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut engine = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3, p4])
        .expect("4p Commander GameEngine");
    let mut ledger: ZoneLedger<8> = ZoneLedger::new();

    for (obj_id, owner, kind) in [
        (101, p1, CardKind::Artifact),
        (102, p2, CardKind::Artifact),
        (103, p3, CardKind::Creature),
        (104, p4, CardKind::Land),
    ] {
        engine.register_card_in_zone(
            make_meta(obj_id, "test-card", "Relic", owner, kind),
            ZoneKind::Battlefield,
            None,
        );
        ledger
            .insert(obj_id, ProofZone::from_zone_kind(ZoneKind::Battlefield))
            .expect("track object");
    }
    assert!(ledger.is_conserved(4));

    // Exercise checked mana pool alongside real rules ManaPool.
    let mut real_pool = ManaPool::default();
    real_pool.add(ManaUnit::Colored(Color::Blue), 2);
    real_pool.add(ManaUnit::Colorless, 2);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
    ]);
    real_pool.spend_cost(&cost).expect("real pool spends cost");

    let mut model_pool = CheckedManaPool::from_amounts([0, 2, 0, 0, 0, 2]);
    model_pool
        .pay_cost([0, 1, 0, 0, 0, 0], 2)
        .expect("model pool spends matching cost");
    assert_eq!(model_pool.total(), Some(1));

    // Track Commander lethal damage identically across real tracker and formal model.
    let mut tracker = CommanderTracker::default();
    let mut damage_model: CommanderDamageLedger<4, 4> = CommanderDamageLedger::new();
    let cmd_id = ObjectId(901);
    let _ = tracker.record_commander_combat_damage(p3, cmd_id, 14);
    assert_eq!(damage_model.deal_combat_damage(2, 0, 14), Ok(14));
    assert!(tracker.lethal_commander_damage(p3).is_none());
    assert!(!damage_model.is_lethal(2, 0));

    let _ = tracker.record_commander_combat_damage(p3, cmd_id, 7);
    assert_eq!(
        damage_model.deal_combat_damage(2, 0, 7),
        Ok(LETHAL_COMMANDER_DAMAGE)
    );
    assert_eq!(
        tracker.lethal_commander_damage(p3),
        Some((cmd_id, LETHAL_COMMANDER_DAMAGE))
    );
    assert!(damage_model.is_lethal(2, 0));

    // CR 800.4a concession cleans departing seat's permanents.
    engine
        .apply_action(p2, GameAction::Concede)
        .expect("p2 concedes");
    assert!(!engine.state.game.permanents.contains_key(&ObjectId(102)));
    assert_ne!(engine.state.game.players[&p2].status, PlayerStatus::Active);
    assert_eq!(
        ledger.move_object(102, ProofZone::Exile),
        Ok(ProofZone::Battlefield)
    );
    assert!(ledger.is_conserved(4));
}

#[test]
fn match_controller_six_axis_parity_matrix_passes() {
    let matrix = evaluate_arena_parity_matrix();
    assert!(matrix.passed, "expected all 6 Arena parity axes to pass");
    assert_eq!(matrix.axes.len(), 6);
    assert!(
        matrix
            .axes
            .iter()
            .any(|axis| axis.axis == ParityAxisKind::RulesEngine && axis.passed)
    );
    assert!(
        matrix
            .axes
            .iter()
            .any(|axis| axis.axis == ParityAxisKind::ReplayDeterminism && axis.passed)
    );
    assert_eq!(fnv1a_64(b"ef-formal-proofs"), fnv1a_64(b"ef-formal-proofs"));
}

#[test]
fn commander_lobby_and_redacted_net_sync_end_to_end_with_recovery() {
    let summary = simulate_commander_lobby_session();
    assert_eq!(summary.player_count, 4);
    assert!(summary.rule0_consensus);
    assert!(summary.redaction_verified);
    assert!(summary.spectator_delay.hidden_before_delay);
    assert!(summary.spectator_delay.visible_at_delay);
    assert_eq!(summary.final_phase, RoomPhase::InMatch);

    // Drive room + timer + emote + token reconnect + delayed spectator directly.
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let seats = [p1, p2, p3, p4];
    let mut room = CommanderRoom::new("formal-pod", p1, "Stelle", "Express Lead");
    room.join(p2, "March 7th", "Ice Control").expect("join p2");
    room.join(p3, "Dan Heng", "Hunt Tempo").expect("join p3");
    room.join(p4, "Himeko", "Orbital Burn").expect("join p4");

    let agreement = Rule0Agreement {
        power_bracket: PowerBracket::Upgraded3,
        free_first_mulligan: true,
        allow_proxies: false,
        banned_cards_override: Vec::new(),
        turn_timer_secs: 30,
        chess_clock_secs: 1800,
    };
    room.propose_rule0(p1, agreement).expect("propose rule 0");
    assert!(!room.vote_rule0(p2, true).expect("p2 vote"));
    assert!(!room.vote_rule0(p3, true).expect("p3 vote"));
    assert!(room.vote_rule0(p4, true).expect("p4 vote"));
    room.advance_to_ready_check().expect("ready check");
    for seat in seats {
        room.set_ready(seat, true).expect("ready");
    }
    room.start_match().expect("start match");

    let mut tokens = ResumeTokenStore::new(&room.room_id);
    let ticket = tokens.issue_ticket(&room, p2, 77).expect("issue ticket");
    let mut timers = RopeTimerState::new(&seats, 30, 1800, 1);
    let alert = timers.tick(p1, 20);
    let _ = room.record_event(RoomEvent::TimerAlert { event: alert });
    let mut emotes = EmoteWheel::default_for(seats);
    emotes.mute_sender(p4, p1);
    let deliveries = emotes
        .send_emote(p1, EmoteId::HelloTrailblazer, 500)
        .expect("send emote");
    assert_eq!(deliveries.len(), 2);

    let full_snapshots: Vec<SeatZoneSnapshot> = seats
        .iter()
        .enumerate()
        .map(|(idx, &pid)| SeatZoneSnapshot {
            player_id: pid,
            battlefield: vec![format!("Land_{idx}")],
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            command_zone: vec![format!("Commander_{idx}")],
            stack: Vec::new(),
            hand: vec![format!("SecretHand_{idx}")],
            library_order: vec![format!("SecretLib_{idx}")],
            exile_face_down: vec![format!("SecretExile_{idx}")],
        })
        .collect();

    let p1_view = redact_for_viewer(&full_snapshots, Some(p1));
    assert!(p1_view[0].exposes_card_name("SecretHand_0"));
    assert!(!p1_view[1].exposes_card_name("SecretHand_1"));
    assert!(!p1_view[0].exposes_card_name("SecretLib_0"));

    room.disconnect(p2).expect("disconnect p2");
    let catchup =
        build_reconnect_catchup(&mut room, &full_snapshots, &ticket, &tokens).expect("catchup");
    assert!(!catchup.missed_events.is_empty());

    let mut feed = SpectatorFeed::default();
    feed.push_frame(1, &full_snapshots);
    assert!(feed.latest_visible(30).is_none());
    assert!(feed.latest_visible(31).is_some());

    // Drive authoritative delta sync coordinator with disconnect/reconnect & desync recovery.
    let mut coord = AuthoritativeSyncCoordinator::new(
        "formal-sync-pod",
        make_sync_pod(),
        DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
        2,
    )
    .expect("valid sync coordinator");
    let mut queue: BoundedClientQueue<4> = BoundedClientQueue::new();

    let checkpoint_pkts = coord.emit_full_checkpoint().expect("checkpoint");
    for pkt in &checkpoint_pkts {
        coord.audit_packet(pkt).expect("redaction audit passes");
        let _ = queue.enqueue(pkt.envelope.seq);
    }
    assert_eq!(queue.len(), 4);
    assert!(!queue.enqueue(999));

    coord.disconnect_seat(3).expect("disconnect seat 3");
    let _ = coord
        .apply_delta(
            4,
            vec![
                DeltaOp::CastSpell {
                    seat: 0,
                    card: "ArcaneSignet_0".to_owned(),
                },
                DeltaOp::AdjustLife { seat: 3, delta: -4 },
            ],
        )
        .expect("delta while seat 3 offline");
    let reconnect_pkt = coord.reconnect_seat(3).expect("seat 3 reconnect");
    assert_eq!(
        reconnect_pkt.envelope.kind,
        SyncEnvelopeKind::ReconnectCatchUp
    );
    assert!(reconnect_pkt.exposes_card_name("HiddenHand_3"));
    assert!(!reconnect_pkt.exposes_card_name("HiddenHand_0"));
    assert_eq!(
        reconnect_pkt.envelope.state_checksum,
        coord.authoritative_checksum()
    );

    let auth_checksum = coord.authoritative_checksum();
    let recovery = coord
        .verify_client_checksum(1, auth_checksum ^ 0xDEAD_BEEF)
        .expect("desync check")
        .expect("recovery packet emitted");
    assert_eq!(recovery.envelope.kind, SyncEnvelopeKind::DesyncRecovery);
    assert_eq!(recovery.envelope.state_checksum, auth_checksum);
    assert!(!recovery.exposes_card_name("HiddenHand_0"));
    AuthoritativeSyncCoordinator::validate_monotonic_sequence(coord.emitted_envelopes())
        .expect("monotonic sequences across checkpoint, delta, reconnect, recovery");

    let showcase = run_net_session_sync_showcase();
    assert!(showcase.redaction.zero_opponent_leaks);
    assert!(showcase.recovery.desync_recovered);
    assert!(showcase.recovery.reconnect_converged);
}

#[test]
fn live_client_fsm_lifecycle_and_bounded_history_stay_synchronized() {
    let mut client = ClientSessionState::new(2026);
    let mut model: BoundedUiHistory<4> = BoundedUiHistory::new();

    client
        .apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::CommanderLobby,
            target_screen: ClientScreen::CommanderLobby,
        })
        .expect("enter lobby");
    model.push_screen(1).expect("record lobby");

    client
        .apply(ClientEvent::NavigateTo {
            screen: ClientScreen::MatchTable,
        })
        .expect("enter match table");
    model.push_screen(2).expect("record match");

    client
        .apply(ClientEvent::NavigateTo {
            screen: ClientScreen::Stage3dTheater,
        })
        .expect("enter theater");
    model.push_screen(3).expect("record theater");

    client
        .apply(ClientEvent::StepFrame { delta_ticks: 16 })
        .expect("step active");
    assert_eq!(model.step_frame(16), Ok(16));

    client.apply(ClientEvent::Pause).expect("pause client");
    model.pause().expect("pause model");
    assert!(matches!(
        client.apply(ClientEvent::StepFrame { delta_ticks: 16 }),
        Err(ClientError::StepWhilePaused { .. })
    ));
    assert!(model.step_frame(16).is_err());

    client
        .apply(ClientEvent::ResumeFromPause)
        .expect("resume client");
    model.resume().expect("resume model");

    client
        .apply(ClientEvent::Disconnect {
            reason: "network_flap".to_owned(),
        })
        .expect("disconnect client");
    model.disconnect().expect("disconnect model");
    assert!(matches!(
        client.apply(ClientEvent::StepFrame { delta_ticks: 16 }),
        Err(ClientError::StepWhileDisconnected { .. })
    ));
    assert!(model.step_frame(16).is_err());

    client
        .apply(ClientEvent::Reconnect)
        .expect("reconnect client");
    model.reconnect().expect("reconnect model");
    client
        .apply(ClientEvent::StepFrame { delta_ticks: 16 })
        .expect("step after reconnect");
    assert_eq!(model.step_frame(16), Ok(32));
    assert!(model.len() <= 4);

    client
        .apply(ClientEvent::ExitToTitle)
        .expect("exit cleanly to title");
    assert_eq!(client.current_screen(), ClientScreen::Title);
    assert_eq!(client.active_session(), ActiveSessionKind::None);

    let report = run_live_client_loop_showcase();
    assert!(report.lifecycle.all_modes_verified);
    assert!(report.lifecycle.pause_resume_verified);
    assert!(report.lifecycle.disconnect_reconnect_verified);
}

#[test]
fn stage3d_theater_playback_enforces_spoiler_firewall_and_commercial_gate() {
    let report = run_stage3d_theater_showcase();
    assert!(report.all_frames_spoiler_safe);
    assert!(report.commercial_gate_passed);
    assert_eq!(report.skip_duration_ms, 0);
    assert!(report.normal_duration_ms > report.turbo_duration_ms);
    assert_eq!(report.camera_shots_used.len(), 5);

    let gate = SpoilerGateModel::new(2);
    let book1 = u8::try_from(volume_book_ordinal("book-01")).ok();
    let book3 = u8::try_from(volume_book_ordinal("book-03")).ok();
    let unknown = u8::try_from(volume_book_ordinal("unlisted-volume")).ok();
    assert!(gate.can_access(book1));
    assert!(!gate.can_access(book3));
    assert!(!gate.can_access(unknown));

    let player = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Turbo2x,
        DistributionProfile::Commercial,
        2,
    );
    assert_eq!(player.speed_mode(), PlaybackSpeedMode::Turbo2x);
}

#[test]
fn arena_hud_thousand_tokens_passes_wcag_glyph_and_draw_call_budgets() {
    for profile in ColorVisionProfile::ALL {
        let report = build_arena_telemetry_hud(profile, 1_000, 18).expect("1000-token HUD report");
        let min_required = if profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        assert!(report.min_contrast_ratio_x100 >= min_required);
        assert!(ContrastCheckModel::passes_aa(
            report.min_contrast_ratio_x100
        ));
        assert!(all_shape_glyphs_unique(&report.mana_tokens));
        assert!(report.hud_lod_telemetry.budget_ok);
        assert!(report.hud_lod_telemetry.estimated_draw_calls <= DEFAULT_MAX_DRAW_CALL_BUDGET);
        assert_eq!(report.hud_lod_telemetry.token_count, 1_000);
        assert!(!report.narration_events.is_empty());

        for pair in report.narration_events.windows(2) {
            assert!(
                pair[0].priority > pair[1].priority
                    || (pair[0].priority == pair[1].priority && pair[0].seq < pair[1].seq)
            );
        }
    }
}

#[test]
fn formal_proofs_showcase_and_bounded_guards_align_with_full_stack() {
    let suite = run_formal_proofs_showcase();
    assert!(suite.all_models_verified);
    assert_eq!(suite.passed_count, 10);
    assert_eq!(suite.total_count, 10);
    assert_eq!(suite.kani_harness_count, KANI_HARNESS_COUNT);

    let mut loop_guard = LoopGuardModel::new(4);
    for expected in 1..=4 {
        assert_eq!(loop_guard.step(), Ok(expected));
    }
    assert!(loop_guard.step().is_err());
    assert!(loop_guard.draw_declared());

    let mut subgame_guard = SubgameDepthGuard::new(2);
    assert_eq!(subgame_guard.enter_subgame(), Ok(1));
    assert_eq!(subgame_guard.enter_subgame(), Ok(2));
    assert!(subgame_guard.enter_subgame().is_err());
    assert_eq!(subgame_guard.exit_subgame(), 1);

    let redaction = RedactionViewModel {
        public_life: [40, 36, 40, 32],
        battlefield_count: [4, 3, 2, 5],
        hand_count: [6, 5, 7, 4],
        library_count: [88, 89, 87, 90],
        own_hand_ids: [[111, 222], [333, 444], [555, 666], [777, 888]],
        library_ids: [[1, 2], [3, 4], [5, 6], [7, 8]],
    };
    let mut hidden_changed = redaction;
    hidden_changed.own_hand_ids[1] = [9, 10];
    hidden_changed.library_ids = [[99, 100]; 4];
    assert_eq!(
        redaction.project_bytes_for_viewer(Some(0)),
        hidden_changed.project_bytes_for_viewer(Some(0))
    );
}
