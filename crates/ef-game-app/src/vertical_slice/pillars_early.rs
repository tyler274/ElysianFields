use super::*;

pub(super) fn run_pillar_9_beyond_arena_and_interactive_match()
-> Result<BeyondArenaAndMatchReport, VerticalSliceError> {
    let err = |msg: String| VerticalSliceError::CampaignAndProductionOps(msg);

    // 1. Deckbuilder parse/export round-trip, legality, CR 103.5 London Mulligan & CR 100.4a sideboard swap.
    let raw_deck = "\
Deck
40 Mountain
20 Plains

Sideboard
15 Plains
";
    let parsed_deck = parse_decklist(raw_deck).map_err(|e| err(format!("deck parse: {e}")))?;
    let exported = export_decklist(&parsed_deck);
    let reparsed = parse_decklist(&exported).map_err(|e| err(format!("deck reparse: {e}")))?;
    let deck_round_trip_lossless = reparsed == parsed_deck;

    let catalog = pillar9_catalog();
    let legality = validate_deck_legality(&parsed_deck, DeckFormat::Standard60, &catalog);
    let standard_legality_passed = legality.is_legal;

    let mut lib_cards = Vec::with_capacity(60);
    for entry in &parsed_deck.deck {
        for _ in 0..entry.quantity {
            lib_cards.push(entry.name.clone());
        }
    }
    let mut mull = LondonMulliganState::new(lib_cards, 2026, true);
    let _ = mull
        .draw_opening_hand()
        .map_err(|e| err(format!("mulligan draw: {e}")))?;
    let _ = mull
        .mulligan()
        .map_err(|e| err(format!("mulligan redraw: {e}")))?;
    let mulligan_free_first_required_bottom = mull.required_bottom_count();
    let _ = mull
        .keep(&[])
        .map_err(|e| err(format!("mulligan keep: {e}")))?;

    let swapped = apply_sideboard_swap(
        &parsed_deck,
        &SideboardSwap {
            out_main: vec!["Mountain".to_owned()],
            in_sideboard: vec!["Plains".to_owned()],
        },
        60,
        15,
    )
    .map_err(|e| err(format!("sideboard swap: {e}")))?;
    let sideboard_pool_conserved =
        swapped.mainboard_count() == 60 && swapped.sideboard_count() == 15;

    // 2. Beyond-Arena 3D model budget + 1,024 token swarm + 40 stacked combo triggers + clarity toggle.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let budget = Board3dBudget::default();
    let mut snapshots = Vec::with_capacity(1028);
    let mut next_oid = 1u64;
    for seat_idx in 0..4u32 {
        let owner = PlayerId(seat_idx + 1);
        snapshots.push(PermanentVisualSnapshot {
            object_id: ObjectId(next_oid),
            owner,
            controller: owner,
            card_def_id: CardDefId::new(format!("cmd-{}", owner.0)),
            name: format!("Commander {}", owner.0),
            is_token: false,
            is_commander: true,
            is_mythic: true,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(4),
            base_toughness: Some(4),
            effective_power: Some(4),
            effective_toughness: Some(4),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::from(["Flying".to_owned()]),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("harmony".to_owned()),
        });
        next_oid += 1;
    }
    let token_count = 1024usize;
    for idx in 0..token_count {
        let mut counters = BTreeMap::new();
        if idx == token_count - 1 {
            let _ = counters.insert("+1/+1".to_owned(), 1);
        }
        snapshots.push(PermanentVisualSnapshot {
            object_id: ObjectId(next_oid),
            owner: p1,
            controller: p1,
            card_def_id: CardDefId::new("scute-token"),
            name: "Scute Insect".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(if counters.is_empty() { 1 } else { 2 }),
            effective_toughness: Some(if counters.is_empty() { 1 } else { 2 }),
            marked_damage: 0,
            counters,
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: None,
        });
        next_oid += 1;
    }

    let clusters = cluster_permanents(&snapshots, &budget, TacticalClarityMode::Cinematic3d);
    let hero_3d_count = clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_hero_3d())
        .count();
    let total_3d_entities = clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_3d_entity())
        .count();
    let budget_3d_respected = hero_3d_count <= budget.max_hero_3d_models
        && total_3d_entities <= budget.max_total_3d_entities;
    let stress_permanent_count: u64 = clusters.iter().map(|c| c.count).sum();
    let stress_cluster_count = clusters.len();

    let swarm_cluster_id = clusters
        .iter()
        .find(|c| c.count > 100)
        .map(|c| c.cluster_id)
        .ok_or_else(|| err("missing swarm token cluster".to_owned()))?;
    let split_clusters = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: swarm_cluster_id,
            split_count: 12,
            new_role: CombatRole::AttackingPlayer(p2),
        },
    )
    .map_err(|e| err(format!("cluster split: {e}")))?;
    let cluster_split_conserved =
        split_clusters.iter().map(|c| c.count).sum::<u64>() == stress_permanent_count;

    let stack_entries: Vec<StackVisualEntry> = (0..40u64)
        .map(|idx| StackVisualEntry {
            stack_id: idx + 1,
            source_card_def: CardDefId::new("impact-tremors"),
            controller: p1,
            ability_id: Some(AbilityId(1)),
            target_signature: "all_opponents".to_owned(),
            label: "Impact Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#3B82F6".to_owned(),
        })
        .collect();
    let stack_overlay = build_stack_overlay(&stack_entries);
    let raw_arrows: Vec<TableArrow> = (0..8u64)
        .map(|idx| TableArrow {
            arrow_id: idx + 1,
            kind: ArrowKind::AttackRed,
            source_cluster_id: Some(swarm_cluster_id),
            source_object_id: ObjectId(idx + 1),
            target_player_id: Some(p2),
            target_object_id: None,
            count: 12,
            total_damage: 12,
            is_lethal: idx == 0,
            label: format_arrow_label(12, "Seat 2", 12, idx == 0),
            is_highlighted: idx == 0,
        })
        .collect();
    let arrows = build_arrow_set(
        &raw_arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        Some(1),
    );
    let arrow_auto_filtered = arrows.effective_filter_mode == ArrowFilterMode::HoveredOrActiveOnly
        && arrows.hidden_count > 0;

    let seats: Vec<SeatSnapshotInput> = [p1, p2, p3, p4]
        .iter()
        .enumerate()
        .map(|(idx, &pid)| SeatSnapshotInput {
            player_id: pid,
            display_name: format!("Seat {}", pid.0),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 5,
            library_count: 50,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: if idx == 1 {
                vec![StaticAbilityBadge::Tax]
            } else {
                Vec::new()
            },
            seat_color_hex: "#3B82F6".to_owned(),
            is_active_turn: pid == p1,
            has_priority: pid == p1,
        })
        .collect();
    let mut frame = ArenaTableLayoutFrame {
        clarity_mode: TacticalClarityMode::Cinematic3d,
        budget,
        clusters,
        stack_overlay,
        battlefield: build_battlefield_layout(
            p1,
            &seats,
            &split_clusters,
            CameraFocusTarget::Overview,
        ),
        hand_fan: build_hand_fan(&[HandCardInput {
            object_id: ObjectId(9001),
            card_def_id: CardDefId::new("guide"),
            title: "Astral Guide".to_owned(),
            mana_cost_label: "{2}{W}".to_owned(),
            glow: CastabilityGlow::CastableNowBlue,
            is_hovered: true,
        }]),
        peripheral_dock: ef_arena_table_ux::PeripheralCastDock::default(),
        phase_strip: build_phase_strip(
            StepOrPhase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
            p1,
            &[],
            FullControlMode::Off,
            Vec::new(),
            Vec::new(),
        ),
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    };
    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    let tactical_flat_ghost_ok = frame.clarity_mode == TacticalClarityMode::TacticalFlatOverlay
        && frame.clusters.iter().all(|c| {
            c.champion_3d_model.lod_tier == ModelLodTier::GhostSilhouette
                && c.champion_3d_model.mesh_opacity <= 0.25
                && c.champion_3d_model.elevation_scale == 0.0
        });
    let clarity_whoosh_emitted = frame.active_sfx_cues.contains(&SfxCue::ClarityToggleWhoosh);

    // 3. Interactive MatchController + CR 800.4a Concede + bit-for-bit replay digest + 6-axis parity matrix.
    let mut bo3_decks = BTreeMap::new();
    let _ = bo3_decks.insert(p1, parsed_deck.clone());
    let _ = bo3_decks.insert(p2, parsed_deck);
    let mut ctrl = MatchController::new(
        777,
        MatchFormatConfig {
            format: DeckFormat::Standard60,
            best_of: 3,
            free_first_mulligan: false,
            seat_order: vec![p1, p2],
            human_seats: vec![p1],
            budget_3d: budget,
        },
        bo3_decks,
        catalog,
    )
    .map_err(|e| err(format!("match controller init: {e}")))?;

    let _ = ctrl
        .submit_player_command(MatchCommand::ValidateDecks)
        .map_err(|e| err(format!("validate decks: {e}")))?;
    let flip_winner = ctrl.coin_flip_winner().unwrap_or(p1);
    let _ = ctrl
        .submit_player_command(MatchCommand::ChoosePlayOrDraw {
            player: flip_winner,
            go_first: true,
        })
        .map_err(|e| err(format!("choose play/draw: {e}")))?;
    for pid in [p1, p2] {
        let _ = ctrl
            .submit_player_command(MatchCommand::MulliganDraw { player: pid })
            .map_err(|e| err(format!("mulligan draw: {e}")))?;
        let _ = ctrl
            .submit_player_command(MatchCommand::KeepHand {
                player: pid,
                bottom_indices: Vec::new(),
            })
            .map_err(|e| err(format!("keep hand: {e}")))?;
    }
    let _ = ctrl
        .submit_player_command(MatchCommand::SetTacticalClarityMode {
            player: p1,
            mode: TacticalClarityMode::TacticalFlatOverlay,
        })
        .map_err(|e| err(format!("set clarity: {e}")))?;
    let _ = ctrl
        .submit_player_command(MatchCommand::ConcedeMatch { player: p2 })
        .map_err(|e| err(format!("concede match: {e}")))?;
    let concede_cleanup_verified = ctrl.phase() == MatchPhase::MatchComplete
        && ctrl
            .engine_mut()
            .and_then(|e| e.state.game.players.get(&p2))
            .is_some_and(|p| p.status != PlayerStatus::Active);
    let live_state_digest = ctrl
        .state_digest()
        .map_err(|e| err(format!("state digest: {e}")))?;
    let live_frame_digest = ctrl
        .frame_digest(p1)
        .map_err(|e| err(format!("frame digest: {e}")))?;
    let replay = replay_transcript(&ctrl.transcript())
        .map_err(|e| err(format!("replay transcript: {e}")))?;
    let replay_digest_match =
        live_state_digest == replay.state_digest && live_frame_digest == replay.frame_digest;

    let matrix = evaluate_arena_parity_matrix();
    let parity_axes_passed = matrix.axes.iter().filter(|a| a.passed).count();
    let parity_axes_total = matrix.axes.len();

    let passed = deck_round_trip_lossless
        && standard_legality_passed
        && mulligan_free_first_required_bottom == 0
        && sideboard_pool_conserved
        && budget_3d_respected
        && stress_permanent_count == 1028
        && cluster_split_conserved
        && frame.stack_overlay.total_raw_entries == 40
        && frame.stack_overlay.clusters.len() == 1
        && !frame.stack_overlay.loop_banners.is_empty()
        && arrow_auto_filtered
        && tactical_flat_ghost_ok
        && clarity_whoosh_emitted
        && concede_cleanup_verified
        && replay_digest_match
        && matrix.passed;

    let pillar_digest = fnv1a_64(
        format!(
            "{stress_permanent_count}|{stress_cluster_count}|{live_state_digest}|{live_frame_digest}|{parity_axes_passed}"
        )
        .as_bytes(),
    );

    Ok(BeyondArenaAndMatchReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        deck_round_trip_lossless,
        standard_legality_passed,
        mulligan_free_first_required_bottom,
        sideboard_pool_conserved,
        hero_3d_count,
        total_3d_entities,
        budget_3d_respected,
        stress_permanent_count,
        stress_cluster_count,
        cluster_split_conserved,
        stack_raw_triggers: frame.stack_overlay.total_raw_entries,
        stack_cluster_count: frame.stack_overlay.clusters.len(),
        combo_loop_banner_count: frame.stack_overlay.loop_banners.len(),
        arrow_auto_filtered,
        tactical_flat_ghost_ok,
        clarity_whoosh_emitted,
        concede_cleanup_verified,
        replay_digest_match,
        parity_axes_passed,
        parity_axes_total,
        parity_overall_score_pct: matrix.overall_score_pct,
        pillar_digest,
    })
}

pub(super) fn build_pillar10_frame(
    seats: &[SeatSnapshotInput],
    snaps: &[PermanentVisualSnapshot],
    budget: Board3dBudget,
    clarity_mode: TacticalClarityMode,
    camera_focus: CameraFocusTarget,
) -> ArenaTableLayoutFrame {
    let clusters = cluster_permanents(snaps, &budget, clarity_mode);
    let battlefield = build_battlefield_layout(PlayerId(0), seats, &clusters, camera_focus);
    let phase_strip = build_phase_strip(
        StepOrPhase::PrecombatMain,
        PlayerId(0),
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    let arrows = build_arrow_set(
        &[],
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay: ef_arena_table_ux::StackOverlayLayout::default(),
        battlefield,
        hand_fan: ef_arena_table_ux::HandFanLayout::default(),
        peripheral_dock: ef_arena_table_ux::PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    }
}

pub(super) fn run_pillar_10_bevy_3d_mechanics_lobby_story()
-> Result<Bevy3dMechanicsLobbyStoryReport, VerticalSliceError> {
    // 1. Headless Bevy 0.20.1 Tabletop3dRuntimePlugin: 1,000+ tokens, 150ms clarity convergence, 4p camera pan.
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget {
        max_hero_3d_models: 8,
        max_total_3d_entities: 20,
    };
    let seats: Vec<SeatSnapshotInput> = (0..4_u32)
        .map(|seat_id| SeatSnapshotInput {
            player_id: PlayerId(seat_id),
            display_name: format!("Seat {seat_id}"),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#4488ff".to_owned(),
            is_active_turn: seat_id == 0,
            has_priority: seat_id == 0,
        })
        .collect();
    let mut snaps = Vec::with_capacity(1_048);
    for idx in 0..4_usize {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(1 + idx as u64),
            owner: PlayerId(idx as u32),
            controller: PlayerId(idx as u32),
            card_def_id: CardDefId::new(format!("cmd_{idx}")),
            name: format!("Commander {idx}"),
            is_token: false,
            is_commander: true,
            is_mythic: true,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(4),
            base_toughness: Some(4),
            effective_power: Some(4),
            effective_toughness: Some(4),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("harmony".to_owned()),
        });
    }
    for idx in 0..20_usize {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(100 + idx as u64),
            owner: PlayerId((idx % 4) as u32),
            controller: PlayerId((idx % 4) as u32),
            card_def_id: CardDefId::new(format!("hero_{idx}")),
            name: format!("Hero {idx}"),
            is_token: false,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(2),
            base_toughness: Some(2),
            effective_power: Some(2),
            effective_toughness: Some(2),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("hunt".to_owned()),
        });
    }
    for idx in 0..1_024_usize {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(1_000 + idx as u64),
            owner: PlayerId(0),
            controller: PlayerId(0),
            card_def_id: CardDefId::new("tok_goblin"),
            name: "Goblin".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(1),
            effective_toughness: Some(1),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("destruction".to_owned()),
        });
    }

    let mut frame = build_pillar10_frame(
        &seats,
        &snaps,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update();

    let telemetry = app.world().resource::<BudgetTelemetryResource>().clone();
    let bevy_3d_budget_ok = telemetry.budget_ok
        && telemetry.hero_3d_count <= budget.max_hero_3d_models
        && telemetry.total_3d_count <= budget.max_total_3d_entities
        && telemetry.total_tokens_represented == 1_048;

    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.05;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();
    let mid_progress = app.world().resource::<ClarityTransitionState>().progress;
    app.update();
    app.update();
    let clarity_done = app.world().resource::<ClarityTransitionState>().clone();
    let mut tf_query = app.world_mut().query::<&SwarmClusterTransform>();
    let all_flat = tf_query
        .iter(app.world())
        .all(|tf| tf.current_elevation == 0.0 && tf.is_flat_tactical(TACTICAL_GHOST_MAX_OPACITY));
    let clarity_event_ok = app
        .world()
        .resource::<VfxTriggerQueue>()
        .events
        .iter()
        .any(|ev| {
            matches!(
                ev,
                TabletopSyncEvent::ClarityModeChanged {
                    previous: TacticalClarityMode::Cinematic3d,
                    next: TacticalClarityMode::TacticalFlatOverlay,
                    ..
                }
            )
        });
    let bevy_3d_clarity_converged_150ms = clarity_done.active_mode
        == TacticalClarityMode::TacticalFlatOverlay
        && (clarity_done.transition_duration_secs - DEFAULT_CLARITY_TRANSITION_SECS).abs()
            <= 1.0e-6
        && mid_progress < 1.0
        && (clarity_done.progress - 1.0).abs() <= 1.0e-6
        && all_flat
        && clarity_event_ok;

    let targets = [
        CameraFocusTarget::Overview,
        CameraFocusTarget::ActiveSeat(PlayerId(2)),
        CameraFocusTarget::CombatLane,
        CameraFocusTarget::StackCenter,
    ];
    let mut settled = 0_usize;
    for target in targets {
        let cam_frame = build_pillar10_frame(
            &seats,
            &snaps,
            budget,
            TacticalClarityMode::TacticalFlatOverlay,
            target,
        );
        app.world_mut()
            .resource_mut::<PendingTableFrame>()
            .set(cam_frame);
        for _ in 0..30 {
            app.update();
        }
        let rig = app.world().resource::<CommanderCameraRig>();
        if rig.focus_target == target
            && rig.eye_distance_to_target() < 0.01
            && rig.look_at_distance_to_target() < 0.01
        {
            settled += 1;
        }
    }
    let bevy_3d_camera_pan_ok = settled == targets.len();

    // 2. Extended MTG mechanics parity suite (7/7 CR modules).
    let mechanics = run_mechanics_parity_suite();
    if !mechanics.all_passed || mechanics.total != 7 {
        return Err(VerticalSliceError::Bevy3dMechanicsLobbyStory(format!(
            "mechanics parity failed: {}/{}",
            mechanics.passed, mechanics.total
        )));
    }

    // 3. 4-player Commander lobby simulation.
    let lobby = simulate_commander_lobby_session();
    let lobby_spectator_delay_ok =
        lobby.spectator_delay.hidden_before_delay && lobby.spectator_delay.visible_at_delay;
    if lobby.player_count != 4
        || lobby.final_phase != RoomPhase::InMatch
        || !lobby.rule0_consensus
        || !lobby.redaction_verified
        || !lobby_spectator_delay_ok
    {
        return Err(VerticalSliceError::Bevy3dMechanicsLobbyStory(format!(
            "commander lobby failed: players={}, phase={:?}, rule0={}, redacted={}, delay={lobby_spectator_delay_ok}",
            lobby.player_count, lobby.final_phase, lobby.rule0_consensus, lobby.redaction_verified
        )));
    }

    // 4. 5-world HSR story campaign showcase across all 356 full-descriptor cards.
    let exp_stats = planar_expansion_stats();
    let story = run_story_campaign_showcase();
    if exp_stats.total_cards != ALL_HSR_RECORDS_SIZE
        || exp_stats.total_cards != 356
        || story.encounters_completed != 5
        || story.worlds_covered.len() != 5
        || story.boss_phase2_triggers != 5
    {
        return Err(VerticalSliceError::Bevy3dMechanicsLobbyStory(format!(
            "story campaign failed: cards={}, encounters={}, worlds={}, phase2={}",
            exp_stats.total_cards,
            story.encounters_completed,
            story.worlds_covered.len(),
            story.boss_phase2_triggers
        )));
    }

    let passed = bevy_3d_budget_ok
        && bevy_3d_clarity_converged_150ms
        && bevy_3d_camera_pan_ok
        && mechanics.all_passed
        && lobby.rule0_consensus
        && lobby.redaction_verified
        && lobby_spectator_delay_ok
        && lobby.emote_deliveries == 2
        && lobby.reconnect_missed_events >= 1
        && story.encounters_completed == 5
        && story.boss_phase2_triggers == 5
        && exp_stats.total_cards == 356;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            telemetry.active_entities,
            telemetry.total_tokens_represented,
            mechanics.passed,
            lobby.player_count,
            lobby.reconnect_missed_events,
            story.encounters_completed,
            story.total_xp_awarded,
            exp_stats.total_cards
        )
        .as_bytes(),
    );

    Ok(Bevy3dMechanicsLobbyStoryReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        bevy_3d_active_entities: telemetry.active_entities,
        bevy_3d_hero_count: telemetry.hero_3d_count,
        bevy_3d_total_tokens_represented: telemetry.total_tokens_represented,
        bevy_3d_budget_ok,
        bevy_3d_clarity_converged_150ms,
        bevy_3d_camera_pan_ok,
        mechanics_checks_total: mechanics.total,
        mechanics_checks_passed: mechanics.passed,
        lobby_player_count: lobby.player_count,
        lobby_rule0_consensus: lobby.rule0_consensus,
        lobby_redaction_verified: lobby.redaction_verified,
        lobby_emote_deliveries: lobby.emote_deliveries,
        lobby_reconnect_missed_events: lobby.reconnect_missed_events,
        lobby_spectator_delay_ok,
        story_encounters_completed: story.encounters_completed,
        story_worlds_covered: story.worlds_covered.len(),
        story_boss_phase2_triggers: story.boss_phase2_triggers,
        story_hsr_catalog_cards: exp_stats.total_cards,
        story_total_xp_awarded: story.total_xp_awarded,
        story_total_cards_unlocked: story.total_cards_unlocked,
        pillar_digest,
    })
}

pub(super) fn run_pillar_11_audio_voice_vfx_choreography()
-> Result<AudioVoiceVfxChoreographyReport, VerticalSliceError> {
    // 1. Adaptive HOYO-MiX audio director, -6.0 dB ducking, and commercial licensing gate.
    let audio = step_audio_director_showcase();
    let boss_phase_stinger_emitted = audio
        .emitted_cue_events
        .iter()
        .any(|ev| matches!(ev, MusicCueEvent::FireStinger { .. }));
    let duck_ok = (audio.ducked_music_gain_db - DEFAULT_DUCK_ATTENUATION_DB).abs() < 1e-4;
    let recovered_ok = audio.recovered_music_gain_db.abs() < 1e-4;
    let commercial_blocked_fail_closed = !audio.commercial_blocked_report.passed
        && audio.commercial_blocked_report.blocked_assets.len() == 1;
    let commercial_resolved_passed = audio.commercial_resolved_report.passed
        && audio.commercial_resolved_report.substituted_count == 1;
    let non_commercial_attribution_ok = audio.non_commercial_report.passed
        && audio.non_commercial_report.attribution_required_count >= 1;

    if !boss_phase_stinger_emitted
        || !duck_ok
        || !recovered_ok
        || !commercial_blocked_fail_closed
        || !commercial_resolved_passed
        || !non_commercial_attribution_ok
    {
        return Err(VerticalSliceError::AudioVoiceVfxChoreography(format!(
            "audio director failed: stinger={boss_phase_stinger_emitted}, duck={}, recovered={}, blocked={commercial_blocked_fail_closed}, resolved={commercial_resolved_passed}, non_comm={non_commercial_attribution_ok}",
            audio.ducked_music_gain_db, audio.recovered_music_gain_db
        )));
    }

    // 2. Offline voice cast bridge (9 speakers, tags, lexicon overrides, monotonic subtitles).
    let voice = resolve_voice_cast_cue_showcase();
    let fallback_ids_match = DEFAULT_FALLBACK_NARRATOR_ID == CANONICAL_NARRATOR_FALLBACK_ID;
    let all_tagged_have_lexicon = voice
        .tagged_lines
        .iter()
        .all(|line| !line.lexicon_substitutions.is_empty());
    let has_non_verbal_tags = voice.tagged_lines.iter().any(|line| !line.tags.is_empty());
    if !fallback_ids_match
        || voice.canonical_profile_count != 9
        || voice.commercial_fallback_count < 1
        || voice.lexicon_term_count < 7
        || !all_tagged_have_lexicon
        || !has_non_verbal_tags
        || !voice.timeline_monotonic
        || voice.timeline_end_ms == 0
    {
        return Err(VerticalSliceError::AudioVoiceVfxChoreography(format!(
            "voice bridge failed: profiles={}, fallbacks={}, lexicon={}, monotonic={}, end_ms={}",
            voice.canonical_profile_count,
            voice.commercial_fallback_count,
            voice.lexicon_term_count,
            voice.timeline_monotonic,
            voice.timeline_end_ms
        )));
    }

    // 3. Synchronized VFX choreography (5 kinds x 3 pace modes, 0ms blocking skip).
    let vfx = compile_vfx_choreography_showcase();
    let mut vfx_turbo_faster_than_cinematic = true;
    let mut vfx_skip_zero_blocking_ms = true;
    for &kind in &ChoreographyKind::ALL {
        let cin = compile_choreography(kind, 1_001, AnimationPaceMode::Cinematic);
        let turbo = compile_choreography(kind, 1_001, AnimationPaceMode::FastTurbo);
        let skip = compile_choreography(kind, 1_001, AnimationPaceMode::InstantTacticalSkip);
        if validate_choreography(&cin).is_err()
            || validate_choreography(&turbo).is_err()
            || validate_choreography(&skip).is_err()
        {
            vfx_turbo_faster_than_cinematic = false;
        }
        if turbo.total_duration_ms >= cin.total_duration_ms {
            vfx_turbo_faster_than_cinematic = false;
        }
        if skip.blocking_duration_ms != 0 || skip.total_duration_ms != 0 {
            vfx_skip_zero_blocking_ms = false;
        }
    }
    if vfx.total_entries != 15
        || !vfx.all_sorted_chronologically
        || !vfx.all_skip_modes_non_blocking
        || !vfx_turbo_faster_than_cinematic
        || !vfx_skip_zero_blocking_ms
    {
        return Err(VerticalSliceError::AudioVoiceVfxChoreography(format!(
            "vfx choreography failed: entries={}, sorted={}, skip_non_blocking={}, turbo_faster={vfx_turbo_faster_than_cinematic}, skip_zero={vfx_skip_zero_blocking_ms}",
            vfx.total_entries, vfx.all_sorted_chronologically, vfx.all_skip_modes_non_blocking
        )));
    }

    let passed = boss_phase_stinger_emitted
        && duck_ok
        && recovered_ok
        && commercial_blocked_fail_closed
        && commercial_resolved_passed
        && non_commercial_attribution_ok
        && fallback_ids_match
        && voice.canonical_profile_count == 9
        && voice.timeline_monotonic
        && vfx.total_entries == 15
        && vfx.all_sorted_chronologically
        && vfx.all_skip_modes_non_blocking
        && vfx_turbo_faster_than_cinematic
        && vfx_skip_zero_blocking_ms;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            audio.world_key,
            audio.emitted_cue_events.len(),
            audio.ducked_music_gain_db,
            voice.canonical_profile_count,
            voice.timeline_end_ms,
            vfx.total_entries,
            vfx.total_keyframes,
            vfx.suite_digest
        )
        .as_bytes(),
    );

    Ok(AudioVoiceVfxChoreographyReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        world_key: audio.world_key,
        emitted_cue_count: audio.emitted_cue_events.len(),
        boss_phase_stinger_emitted,
        ducked_music_gain_db: audio.ducked_music_gain_db,
        recovered_music_gain_db: audio.recovered_music_gain_db,
        commercial_blocked_fail_closed,
        commercial_resolved_passed,
        non_commercial_attribution_ok,
        voice_canonical_profile_count: voice.canonical_profile_count,
        voice_commercial_fallback_count: voice.commercial_fallback_count,
        voice_lexicon_term_count: voice.lexicon_term_count,
        voice_subtitle_span_count: voice.subtitle_timeline.len(),
        voice_timeline_monotonic: voice.timeline_monotonic,
        voice_timeline_end_ms: voice.timeline_end_ms,
        vfx_total_entries: vfx.total_entries,
        vfx_total_keyframes: vfx.total_keyframes,
        vfx_all_sorted_chronologically: vfx.all_sorted_chronologically,
        vfx_all_skip_modes_non_blocking: vfx.all_skip_modes_non_blocking,
        vfx_turbo_faster_than_cinematic,
        vfx_skip_zero_blocking_ms,
        vfx_suite_digest: vfx.suite_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_12_roguelike_pvpve_and_meta_progression()
-> Result<RoguelikePvpveAndMetaReport, VerticalSliceError> {
    // 1. Branching roguelike run engine & deterministic daily challenge seed check.
    let run_a = simulate_roguelike_run(VERTICAL_SLICE_RUN_SEED);
    let run_b = simulate_roguelike_run(VERTICAL_SLICE_RUN_SEED);
    let roguelike_deterministic = run_a == run_b;
    let daily_actions = [
        ChallengeAction::EnterNode { node_id: 0 },
        ChallengeAction::ClearNode {
            node_id: 0,
            turns_taken: 5,
            life_remaining: 36,
        },
        ChallengeAction::PickDraft {
            offer_id: 1,
            choice_index: Some(0),
        },
        ChallengeAction::UpgradeCard {
            card_def_id: "hss-001".to_owned(),
        },
    ];
    let daily_ok = verify_daily_challenge_seed("daily:2026-12-25", &daily_actions);
    let daily_empty = verify_daily_challenge_seed("   ", &[]);
    let daily_bad_order = verify_daily_challenge_seed(
        "daily:2026-12-25",
        &[ChallengeAction::ClearNode {
            node_id: 4,
            turns_taken: 2,
            life_remaining: 25,
        }],
    );
    let daily_rejects_bad_logs = !daily_empty.verified && !daily_bad_order.verified;
    if !roguelike_deterministic
        || !run_a.boss_defeated
        || run_a.total_layers != DEFAULT_SIMULATION_LAYERS
        || run_a.nodes_cleared != DEFAULT_SIMULATION_LAYERS
        || !daily_ok.verified
        || !daily_rejects_bad_logs
    {
        return Err(VerticalSliceError::RoguelikePvpveAndMetaProgression(
            format!(
                "roguelike engine failed: det={roguelike_deterministic}, boss={}, layers={}, cleared={}, daily={}, rejects={daily_rejects_bad_logs}",
                run_a.boss_defeated, run_a.total_layers, run_a.nodes_cleared, daily_ok.verified
            ),
        ));
    }

    // 2. PvPvE Trashy Raccoon betrayal across all 3 outcomes with strict economy conservation.
    let raid_0 = simulate_pvpve_raccoon_betrayal(0);
    let raid_1 = simulate_pvpve_raccoon_betrayal(256);
    let raid_2 = simulate_pvpve_raccoon_betrayal(512);
    let raid_0_dup = simulate_pvpve_raccoon_betrayal(0);
    let pvpve_deterministic = raid_0 == raid_0_dup;
    let pvpve_branches_verified = usize::from(raid_0.final_phase == RaidPhase::SurvivorsWin)
        + usize::from(raid_1.final_phase == RaidPhase::ArchRaccoonWins)
        + usize::from(raid_2.final_phase == RaidPhase::BossWins);
    let pvpve_economy_conserved_all =
        raid_0.economy_conserved && raid_1.economy_conserved && raid_2.economy_conserved;
    if !pvpve_deterministic || pvpve_branches_verified != 3 || !pvpve_economy_conserved_all {
        return Err(VerticalSliceError::RoguelikePvpveAndMetaProgression(
            format!(
                "pvpve betrayal failed: det={pvpve_deterministic}, branches={pvpve_branches_verified}/3, conserved={pvpve_economy_conserved_all}"
            ),
        ));
    }

    // 3. Meta-progression ranked ladder, Ascension, cosmetics, wildcards & v2 save round-trip.
    let meta_a = evaluate_meta_progression_showcase();
    let meta_b = evaluate_meta_progression_showcase();
    let meta_deterministic = meta_a == meta_b;
    if !meta_deterministic
        || meta_a.final_ladder.tier != RankTier::Mythic
        || meta_a.mythic_percent.is_none()
        || meta_a.max_ascension_unlocked != 3
        || meta_a.unlocked_cosmetics_count != 1
        || meta_a.wildcard_total == 0
        || meta_a.save_schema_version != SAVE_SCHEMA_VERSION_V2
        || !meta_a.save_roundtrip_verified
    {
        return Err(VerticalSliceError::RoguelikePvpveAndMetaProgression(
            format!(
                "meta-progression failed: det={meta_deterministic}, tier={:?}, asc={}, cosmetics={}, wildcards={}, save_v={}, roundtrip={}",
                meta_a.final_ladder.tier,
                meta_a.max_ascension_unlocked,
                meta_a.unlocked_cosmetics_count,
                meta_a.wildcard_total,
                meta_a.save_schema_version,
                meta_a.save_roundtrip_verified
            ),
        ));
    }

    let passed = roguelike_deterministic
        && run_a.boss_defeated
        && daily_ok.verified
        && daily_rejects_bad_logs
        && pvpve_deterministic
        && pvpve_branches_verified == 3
        && pvpve_economy_conserved_all
        && meta_deterministic
        && meta_a.save_roundtrip_verified;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            run_a.replay_digest,
            run_a.score,
            daily_ok.replay_digest,
            pvpve_branches_verified,
            meta_a.save_digest,
            meta_a.max_ascension_unlocked,
            meta_a.wildcard_total
        )
        .as_bytes(),
    );

    Ok(RoguelikePvpveAndMetaReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        roguelike_seed: run_a.seed,
        roguelike_total_layers: run_a.total_layers,
        roguelike_nodes_cleared: run_a.nodes_cleared,
        roguelike_boss_defeated: run_a.boss_defeated,
        roguelike_score: run_a.score,
        roguelike_replay_digest: run_a.replay_digest,
        roguelike_deterministic,
        daily_seed_verified: daily_ok.verified,
        daily_rejects_bad_logs,
        pvpve_branches_verified,
        pvpve_economy_conserved_all,
        pvpve_deterministic,
        meta_final_tier: meta_a.final_ladder.tier,
        meta_mythic_percent: meta_a.mythic_percent,
        meta_max_ascension_unlocked: meta_a.max_ascension_unlocked,
        meta_unlocked_cosmetics_count: meta_a.unlocked_cosmetics_count,
        meta_wildcard_total: meta_a.wildcard_total,
        meta_save_schema_version: meta_a.save_schema_version,
        meta_save_digest: meta_a.save_digest,
        meta_save_roundtrip_verified: meta_a.save_roundtrip_verified,
        meta_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_13_card_factory_render_and_extended_qa()
-> Result<CardFactoryRenderAndExtendedQaReport, VerticalSliceError> {
    // 1. Universal card factory across all 12 mechanic binding families.
    let factory_a = compile_universal_card_batch_showcase();
    let factory_b = compile_universal_card_batch_showcase();
    let card_factory_deterministic =
        factory_a == factory_b && factory_a.report_hash == factory_b.report_hash;
    let outlier_tasks = prioritize_outliers(&factory_a);
    let engine_health = check_engine_binding_health();
    let card_factory_engine_health_ok =
        engine_health.mechanics_all_passed && engine_health.subgame_bridge_ready;
    if !card_factory_deterministic
        || factory_a.covered_mechanic_families.len() != MechanicBindingKind::ALL.len()
        || !card_factory_engine_health_ok
    {
        return Err(VerticalSliceError::CardFactoryRenderAndExtendedQa(format!(
            "card factory failed: det={card_factory_deterministic}, families={}/{}, health={card_factory_engine_health_ok}",
            factory_a.covered_mechanic_families.len(),
            MechanicBindingKind::ALL.len()
        )));
    }

    // 2. Multi-platform render viewport graph plan + hosiery pass validation.
    let render_a = plan_all_platform_viewports_showcase();
    let render_b = plan_all_platform_viewports_showcase();
    let render_deterministic =
        render_a == render_b && render_a.plans_digest == render_b.plans_digest;
    let dags_ok = validate_pass_dag(&render_a.desktop.passes).is_ok()
        && validate_pass_dag(&render_a.mobile.passes).is_ok()
        && validate_pass_dag(&render_a.webgpu.passes).is_ok();
    let hosiery_specs_ok = HosieryWeaveKind::ALL.iter().all(|weave| {
        let spec = weave.default_spec();
        PlatformRenderTarget::ALL.iter().all(|tgt| {
            let adapted = adapt_hosiery_spec_for_target(&spec, *tgt, 2);
            validate_hosiery_spec(&adapted.effective_spec, *tgt).is_ok()
                && adapted.fallback_mode == tgt.hosiery_fallback_mode()
        })
    });
    if !render_deterministic
        || !render_a.all_budgets_ok
        || !render_a.hosiery_shader_valid
        || !dags_ok
        || !hosiery_specs_ok
        || !render_a.desktop.hosiery_anisotropic_pass_active
        || render_a.mobile.hosiery_anisotropic_pass_active
        || render_a.webgpu.hosiery_anisotropic_pass_active
    {
        return Err(VerticalSliceError::CardFactoryRenderAndExtendedQa(format!(
            "render viewport plan failed: det={render_deterministic}, budgets={}, shader={}, dags={dags_ok}, hosiery_specs={hosiery_specs_ok}, desktop_aniso={}",
            render_a.all_budgets_ok,
            render_a.hosiery_shader_valid,
            render_a.desktop.hosiery_anisotropic_pass_active
        )));
    }

    // 3. 11-axis extended QA soak & fail-closed release readiness scorecard.
    let soak = run_extended_qa_soak(VERTICAL_SLICE_RUN_SEED);
    let scorecard = compute_release_readiness_scorecard(&soak);
    if !soak.all_passed
        || soak.total_axes != SoakAxisKind::ALL.len()
        || soak.passed_axes != soak.total_axes
        || soak.total_violations != 0
        || !scorecard.ready_for_playtest
        || !scorecard.blocking_issues.is_empty()
    {
        return Err(VerticalSliceError::CardFactoryRenderAndExtendedQa(format!(
            "extended qa soak failed: axes={}/{}, violations={}, ready={}, blocking={}",
            soak.passed_axes,
            soak.total_axes,
            soak.total_violations,
            scorecard.ready_for_playtest,
            scorecard.blocking_issues.len()
        )));
    }

    let passed = card_factory_deterministic
        && card_factory_engine_health_ok
        && render_deterministic
        && render_a.all_budgets_ok
        && render_a.hosiery_shader_valid
        && soak.all_passed
        && scorecard.ready_for_playtest;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{}|{}|{}",
            factory_a.report_hash,
            outlier_tasks.len(),
            render_a.plans_digest,
            soak.soak_digest,
            scorecard.soak_axes_passed,
            scorecard.game_crates_count
        )
        .as_bytes(),
    );

    Ok(CardFactoryRenderAndExtendedQaReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        card_factory_total_cards: factory_a.total_cards,
        card_factory_covered_families: factory_a.covered_mechanic_families.len(),
        card_factory_full_coverage_count: factory_a.full_coverage_count,
        card_factory_partial_coverage_count: factory_a.partial_coverage_count,
        card_factory_outlier_count: factory_a.outlier_count,
        card_factory_outlier_tasks: outlier_tasks.len(),
        card_factory_engine_health_ok,
        card_factory_deterministic,
        card_factory_report_hash: factory_a.report_hash,
        render_all_budgets_ok: render_a.all_budgets_ok,
        render_hosiery_shader_valid: render_a.hosiery_shader_valid,
        render_desktop_passes: render_a.desktop.passes.len(),
        render_mobile_passes: render_a.mobile.passes.len(),
        render_webgpu_passes: render_a.webgpu.passes.len(),
        render_desktop_hosiery_active: render_a.desktop.hosiery_anisotropic_pass_active,
        render_plans_digest: render_a.plans_digest,
        render_deterministic,
        soak_total_axes: soak.total_axes,
        soak_passed_axes: soak.passed_axes,
        soak_total_violations: soak.total_violations,
        soak_all_passed: soak.all_passed,
        soak_digest: soak.soak_digest,
        scorecard_game_crates_count: scorecard.game_crates_count,
        scorecard_overall_score_pct: scorecard.overall_score_pct,
        scorecard_ready_for_playtest: scorecard.ready_for_playtest,
        scorecard_blocking_issues_count: scorecard.blocking_issues.len(),
        pillar_digest,
    })
}

pub(super) fn run_pillar_14_wgpu_bridge_ingest_and_broadcast()
-> Result<WgpuBridgeIngestAndBroadcastReport, VerticalSliceError> {
    // 1. Cross-platform pass-descriptor bridge & 48 B 16-byte-aligned hosiery uniforms.
    let bridge_a = build_wgpu_pass_descriptors_showcase();
    let bridge_b = build_wgpu_pass_descriptors_showcase();
    let bridge_deterministic =
        bridge_a == bridge_b && bridge_a.report_digest == bridge_b.report_digest;
    let bridge_webgpu_zero_accel_structs = bridge_a.webgpu.passes.iter().all(|pass| {
        pass.bind_group_layouts.iter().all(|layout| {
            layout
                .entries
                .iter()
                .all(|entry| entry.resource_kind != BindResourceKind::AccelerationStructure)
        })
    });
    let uniform_size = std::mem::size_of::<HosieryUniformBlock>();
    let bridge_hosiery_uniform_aligned_16b = uniform_size == HOSIERY_UNIFORM_BLOCK_SIZE
        && uniform_size == 48
        && uniform_size.is_multiple_of(16)
        && bridge_a.hosiery_uniform_bytes == HOSIERY_UNIFORM_BLOCK_SIZE
        && bridge_a.hosiery_uniforms.len() == HosieryWeaveKind::ALL.len()
        && bridge_a.hosiery_uniforms.iter().all(|block| {
            block.as_bytes().len() == HOSIERY_UNIFORM_BLOCK_SIZE
                && block.pad == 0
                && block.pad_align == [0, 0]
        });
    if !bridge_deterministic
        || !bridge_a.all_webgpu_checks_passed
        || !bridge_a.webgpu.webgpu_compatible
        || !bridge_webgpu_zero_accel_structs
        || !bridge_hosiery_uniform_aligned_16b
        || bridge_a.desktop.passes.len() != 10
        || bridge_a.mobile.passes.len() != 8
        || bridge_a.webgpu.passes.len() != 7
    {
        return Err(VerticalSliceError::WgpuBridgeIngestAndBroadcast(format!(
            "pass descriptor bridge failed: det={bridge_deterministic}, webgpu_ok={}, zero_rt={bridge_webgpu_zero_accel_structs}, aligned_16b={bridge_hosiery_uniform_aligned_16b}",
            bridge_a.all_webgpu_checks_passed
        )));
    }

    // 2. Resumable multi-set offline ingest with coverage ratchet & LFS OID dedup.
    let ingest_a = run_multi_set_ingest_showcase();
    let ingest_b = run_multi_set_ingest_showcase();
    let ingest_deterministic = ingest_a == ingest_b && ingest_a.report_hash == ingest_b.report_hash;
    if !ingest_deterministic
        || ingest_a.completed_total != ingest_a.total_sets
        || ingest_a.total_sets != 3
        || ingest_a.resume_from_index != ingest_a.total_sets
        || ingest_a.total_cards_processed != 38
        || ingest_a.aggregate_coverage_pct < ingest_a.effective_ratchet_min_coverage_pct
        || !ingest_a.lfs_delta_verified
        || ingest_a.lfs_total_bytes_to_upload == 0
        || ingest_a.lfs_total_unchanged_oids != 2
    {
        return Err(VerticalSliceError::WgpuBridgeIngestAndBroadcast(format!(
            "multi-set ingest failed: det={ingest_deterministic}, sets={}/{}, cards={}, lfs_verified={}, dedup={}",
            ingest_a.completed_total,
            ingest_a.total_sets,
            ingest_a.total_cards_processed,
            ingest_a.lfs_delta_verified,
            ingest_a.lfs_total_unchanged_oids
        )));
    }

    // 3. Delay-gated spectator broadcast HUD, 10_000 bps win-prob curves & clip bookmark reel.
    let broadcast_a = simulate_spectator_broadcast_showcase();
    let broadcast_b = simulate_spectator_broadcast_showcase();
    let broadcast_deterministic = broadcast_a == broadcast_b;
    let broadcast_win_prob_balanced = broadcast_a.win_prob_history.is_balanced()
        && !broadcast_a.win_prob_history.is_empty()
        && broadcast_a
            .win_prob_history
            .samples()
            .iter()
            .all(|sample| sample.total_bps() == u32::from(TOTAL_WIN_PROB_BPS));
    if !broadcast_deterministic
        || !broadcast_a.redaction_gate_verified
        || !broadcast_a.caster_reveal_verified
        || !broadcast_a.zero_live_leak_verified
        || broadcast_a.frames_rendered == 0
        || !broadcast_win_prob_balanced
        || broadcast_a.largest_swing.is_none()
        || broadcast_a.clip_reel.is_empty()
        || broadcast_a.exported_reel_json.trim().is_empty()
    {
        return Err(VerticalSliceError::WgpuBridgeIngestAndBroadcast(format!(
            "spectator broadcast failed: det={broadcast_deterministic}, redacted={}, reveal={}, zero_leak={}, balanced={broadcast_win_prob_balanced}, clips={}",
            broadcast_a.redaction_gate_verified,
            broadcast_a.caster_reveal_verified,
            broadcast_a.zero_live_leak_verified,
            broadcast_a.clip_reel.len()
        )));
    }

    let broadcast_digest = fnv1a_64(broadcast_a.exported_reel_json.as_bytes());
    let passed = bridge_deterministic
        && bridge_a.all_webgpu_checks_passed
        && bridge_webgpu_zero_accel_structs
        && bridge_hosiery_uniform_aligned_16b
        && ingest_deterministic
        && ingest_a.lfs_delta_verified
        && broadcast_deterministic
        && broadcast_a.redaction_gate_verified
        && broadcast_a.caster_reveal_verified
        && broadcast_a.zero_live_leak_verified
        && broadcast_win_prob_balanced;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{}|{}",
            bridge_a.report_digest,
            ingest_a.report_hash,
            broadcast_digest,
            ingest_a.lfs_total_unchanged_oids,
            broadcast_a.clip_reel.len()
        )
        .as_bytes(),
    );

    Ok(WgpuBridgeIngestAndBroadcastReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        bridge_desktop_passes: bridge_a.desktop.passes.len(),
        bridge_mobile_passes: bridge_a.mobile.passes.len(),
        bridge_webgpu_passes: bridge_a.webgpu.passes.len(),
        bridge_all_webgpu_checks_passed: bridge_a.all_webgpu_checks_passed,
        bridge_webgpu_zero_accel_structs,
        bridge_hosiery_uniform_bytes: bridge_a.hosiery_uniform_bytes,
        bridge_hosiery_uniform_aligned_16b,
        bridge_hosiery_uniform_count: bridge_a.hosiery_uniforms.len(),
        bridge_deterministic,
        bridge_report_digest: bridge_a.report_digest,
        ingest_completed_sets: ingest_a.completed_total,
        ingest_total_sets: ingest_a.total_sets,
        ingest_total_cards_processed: ingest_a.total_cards_processed,
        ingest_aggregate_coverage_pct: ingest_a.aggregate_coverage_pct,
        ingest_lfs_delta_verified: ingest_a.lfs_delta_verified,
        ingest_lfs_unchanged_oids: ingest_a.lfs_total_unchanged_oids,
        ingest_deterministic,
        ingest_report_hash: ingest_a.report_hash,
        broadcast_delay_ticks: broadcast_a.delay_ticks,
        broadcast_frames_rendered: broadcast_a.frames_rendered,
        broadcast_redaction_gate_verified: broadcast_a.redaction_gate_verified,
        broadcast_caster_reveal_verified: broadcast_a.caster_reveal_verified,
        broadcast_zero_live_leak_verified: broadcast_a.zero_live_leak_verified,
        broadcast_win_prob_sample_count: broadcast_a.win_prob_history.len(),
        broadcast_win_prob_total_bps: TOTAL_WIN_PROB_BPS,
        broadcast_win_prob_balanced,
        broadcast_clip_bookmark_count: broadcast_a.clip_reel.len(),
        broadcast_deterministic,
        broadcast_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_15_playable_client_theater_and_playtest()
-> Result<PlayableClientTheaterAndPlaytestReport, VerticalSliceError> {
    // 1. Live 10-screen client loop FSM, pause/resume/reconnect lifecycle & mode smoke checks.
    let client_a = run_live_client_loop_showcase();
    let client_b = run_live_client_loop_showcase();
    let client_deterministic =
        client_a == client_b && client_a.final_digest == client_b.final_digest;
    let client_screens_visited = ClientScreen::ALL
        .iter()
        .filter(|screen| client_a.screens_visited.contains(screen))
        .count();
    let client_expected_screens = ClientScreen::ALL.len();
    let client_starts_ends_title = client_a.screens_visited.first().copied()
        == Some(ClientScreen::Title)
        && client_a.screens_visited.last().copied() == Some(ClientScreen::Title);
    let client_smoke_all_verified = client_a.smoke.all_verified();
    if !client_deterministic
        || client_screens_visited != client_expected_screens
        || !client_starts_ends_title
        || !client_a.lifecycle.pause_resume_verified
        || !client_a.lifecycle.disconnect_reconnect_verified
        || !client_a.lifecycle.all_modes_verified
        || !client_smoke_all_verified
        || client_a.total_frames < 10
        || client_a.final_digest == 0
    {
        return Err(VerticalSliceError::ClientLoopTheaterAndPlaytest(format!(
            "live client loop failed: det={client_deterministic}, screens={client_screens_visited}/{client_expected_screens}, pause_resume={}, reconnect={}, modes={}",
            client_a.lifecycle.pause_resume_verified,
            client_a.lifecycle.disconnect_reconnect_verified,
            client_a.lifecycle.all_modes_verified
        )));
    }

    // 2. Synchronized Stage3D theater player with visemes, Spoiler Firewall, Commercial gate & 0 ms skip.
    let theater_a = run_stage3d_theater_showcase();
    let theater_b = run_stage3d_theater_showcase();
    let theater_deterministic = theater_a == theater_b
        && theater_a.playback_digest == theater_b.playback_digest
        && theater_a.normal_digest == theater_b.normal_digest;
    let theater_all_shots = CameraShotKind::ALL
        .iter()
        .all(|shot| theater_a.camera_shots_used.contains(shot));
    let theater_boss_phase_music_visited = theater_a
        .music_states_visited
        .contains(&MusicState::BossPhaseTwoTransition);
    if !theater_deterministic
        || theater_a.frame_count != 5
        || !theater_all_shots
        || !theater_boss_phase_music_visited
        || !theater_a.all_frames_spoiler_safe
        || !theater_a.commercial_gate_passed
        || theater_a.commercial_fallback_count != 3
        || theater_a.vfx_choreography_count < 2
        || theater_a.turbo_duration_ms == 0
        || theater_a.normal_duration_ms <= theater_a.turbo_duration_ms
        || theater_a.skip_duration_ms != 0
        || theater_a.skip_blocking_ms != 0
    {
        return Err(VerticalSliceError::ClientLoopTheaterAndPlaytest(format!(
            "stage3d theater player failed: det={theater_deterministic}, frames={}, spoiler_safe={}, commercial={}, skip_blocking_ms={}",
            theater_a.frame_count,
            theater_a.all_frames_spoiler_safe,
            theater_a.commercial_gate_passed,
            theater_a.skip_blocking_ms
        )));
    }

    // 3. 24-pod seeded 4-player Commander AI playtest fairness, 10_000 bps conservation & replay parity.
    let playtest_a = run_commander_ai_playtest_showcase();
    let playtest_b = run_commander_ai_playtest_showcase();
    let playtest_deterministic =
        playtest_a == playtest_b && playtest_a.report_digest == playtest_b.report_digest;
    let playtest_win_rate_bps_sum: u32 = playtest_a.seat_stats.iter().map(|s| s.win_rate_bps).sum();
    let playtest_wins_sum: usize = playtest_a.seat_stats.iter().map(|s| s.wins).sum();
    let playtest_bps_conserved = if playtest_a.winners_decided > 0 {
        playtest_win_rate_bps_sum == AI_PLAYTEST_TOTAL_BPS
    } else {
        playtest_win_rate_bps_sum == 0
    };
    if !playtest_deterministic
        || playtest_a.pods_played != 24
        || playtest_wins_sum != playtest_a.winners_decided
        || !playtest_bps_conserved
        || playtest_a.hidden_info_leaks != 0
        || !playtest_a.replay_determinism_ok
        || !playtest_a.all_checks_passed
        || playtest_a.report_digest == 0
    {
        return Err(VerticalSliceError::ClientLoopTheaterAndPlaytest(format!(
            "commander AI playtest failed: det={playtest_deterministic}, pods={}, bps_sum={playtest_win_rate_bps_sum}, leaks={}, replay_ok={}",
            playtest_a.pods_played, playtest_a.hidden_info_leaks, playtest_a.replay_determinism_ok
        )));
    }

    let passed = client_deterministic
        && client_screens_visited == client_expected_screens
        && client_smoke_all_verified
        && theater_deterministic
        && theater_a.all_frames_spoiler_safe
        && theater_a.commercial_gate_passed
        && theater_a.skip_blocking_ms == 0
        && playtest_deterministic
        && playtest_bps_conserved
        && playtest_a.hidden_info_leaks == 0
        && playtest_a.replay_determinism_ok;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            client_a.final_digest, theater_a.playback_digest, playtest_a.report_digest
        )
        .as_bytes(),
    );

    Ok(PlayableClientTheaterAndPlaytestReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        client_screens_visited,
        client_expected_screens,
        client_total_frames: client_a.total_frames,
        client_pause_resume_verified: client_a.lifecycle.pause_resume_verified,
        client_disconnect_reconnect_verified: client_a.lifecycle.disconnect_reconnect_verified,
        client_all_modes_verified: client_a.lifecycle.all_modes_verified,
        client_smoke_all_verified,
        client_deterministic,
        client_final_digest: client_a.final_digest,
        theater_frame_count: theater_a.frame_count,
        theater_camera_shots_count: theater_a.camera_shots_used.len(),
        theater_all_frames_spoiler_safe: theater_a.all_frames_spoiler_safe,
        theater_commercial_gate_passed: theater_a.commercial_gate_passed,
        theater_commercial_fallback_count: theater_a.commercial_fallback_count,
        theater_skip_duration_ms: theater_a.skip_duration_ms,
        theater_skip_blocking_ms: theater_a.skip_blocking_ms,
        theater_boss_phase_music_visited,
        theater_deterministic,
        theater_playback_digest: theater_a.playback_digest,
        playtest_pods_played: playtest_a.pods_played,
        playtest_winners_decided: playtest_a.winners_decided,
        playtest_loop_draws: playtest_a.loop_draws,
        playtest_win_rate_bps_sum,
        playtest_bps_conserved,
        playtest_hidden_info_leaks: playtest_a.hidden_info_leaks,
        playtest_replay_determinism_ok: playtest_a.replay_determinism_ok,
        playtest_deterministic,
        playtest_report_digest: playtest_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_16_hsr_expansion_sync_and_hud()
-> Result<HsrExpansionSyncAndHudReport, VerticalSliceError> {
    // 1. HSR +60 planar card expansion (BLB/XZA/AMC/AEC; 416 unique IDs) & Spoiler Firewall.
    let exp_a = run_hsr_planar_expansion_showcase();
    let exp_b = run_hsr_planar_expansion_showcase();
    let expansion_deterministic = exp_a == exp_b && exp_a.catalog_hash == exp_b.catalog_hash;
    let expansion_all_sets_exact = ExpansionSetCode::ALL.iter().all(|set_code| {
        exp_a.set_counts.get(set_code.as_code()).copied() == Some(CARDS_PER_EXPANSION_SET)
    });
    let expansion_factory_health_ok =
        exp_a.engine_health.mechanics_all_passed && exp_a.engine_health.subgame_bridge_ready;
    if !expansion_deterministic
        || exp_a.expansion_card_count != TOTAL_EXPANSION_CARDS
        || exp_a.base_catalog_card_count != 356
        || exp_a.combined_unique_card_count != 416
        || exp_a.duplicate_id_count != 0
        || !expansion_all_sets_exact
        || !exp_a.spoiler_firewall_clean
        || !exp_a.all_oracle_compiled_ok
        || exp_a.factory_batch_report.outlier_count != 0
        || !expansion_factory_health_ok
        || exp_a.catalog_hash == 0
    {
        return Err(VerticalSliceError::HsrExpansionSyncAndHud(format!(
            "hsr planar expansion failed: det={expansion_deterministic}, exp={}, combined={}, dup={}, firewall={}, outliers={}, health={expansion_factory_health_ok}",
            exp_a.expansion_card_count,
            exp_a.combined_unique_card_count,
            exp_a.duplicate_id_count,
            exp_a.spoiler_firewall_clean,
            exp_a.factory_batch_report.outlier_count,
        )));
    }

    // 2. Authoritative multiplayer Commander delta-snapshot sync, redaction, reconnect & recovery.
    let sync_a = run_net_session_sync_showcase();
    let sync_b = run_net_session_sync_showcase();
    let sync_deterministic = sync_a == sync_b && sync_a.report_digest == sync_b.report_digest;
    if !sync_deterministic
        || sync_a.player_count != 4
        || sync_a.spectator_count < 1
        || sync_a.final_seq == 0
        || !sync_a.redaction.per_seat_redacted
        || !sync_a.redaction.zero_opponent_leaks
        || !sync_a.redaction.spectator_delay_gated
        || !sync_a.recovery.monotonic_seq
        || !sync_a.recovery.reconnect_converged
        || !sync_a.recovery.desync_recovered
        || sync_a.report_digest == 0
    {
        return Err(VerticalSliceError::HsrExpansionSyncAndHud(format!(
            "net session sync failed: det={sync_deterministic}, players={}, leaks_zero={}, reconnect={}, desync={}, spec_delay={}",
            sync_a.player_count,
            sync_a.redaction.zero_opponent_leaks,
            sync_a.recovery.reconnect_converged,
            sync_a.recovery.desync_recovered,
            sync_a.redaction.spectator_delay_gated,
        )));
    }

    // 3. Accessible Arena telemetry HUD across all 5 color-vision profiles & 1,000-token LOD budget.
    let hud_a = run_arena_telemetry_hud_showcase();
    let hud_b = run_arena_telemetry_hud_showcase();
    let hud_deterministic = hud_a == hud_b && hud_a.digest == hud_b.digest;

    let mut hud_all_profiles_wcag_ok = true;
    let mut hud_all_profiles_glyphs_unique = true;
    let mut hud_global_min_contrast_x100 = u32::MAX;
    for profile in ColorVisionProfile::ALL {
        let palette = build_accessible_mana_palette(profile)
            .map_err(|err| VerticalSliceError::HsrExpansionSyncAndHud(err.to_string()))?;
        let min_required = if profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        let profile_min = palette
            .iter()
            .map(|token| token.contrast_ratio_x100)
            .min()
            .unwrap_or(0);
        if profile_min < hud_global_min_contrast_x100 {
            hud_global_min_contrast_x100 = profile_min;
        }
        if profile_min < min_required {
            hud_all_profiles_wcag_ok = false;
        }
        if !all_shape_glyphs_unique(&palette) {
            hud_all_profiles_glyphs_unique = false;
        }
    }
    if hud_global_min_contrast_x100 == u32::MAX {
        hud_global_min_contrast_x100 = 0;
    }

    let lod = &hud_a.hud_lod_telemetry;
    let hud_hesitation_hints_count = lod.hint_priority_queue.len();
    let hud_narration_event_count = hud_a.narration_events.len();
    if !hud_deterministic
        || ColorVisionProfile::ALL.len() != 5
        || !hud_all_profiles_wcag_ok
        || !hud_all_profiles_glyphs_unique
        || lod.token_count != 1_000
        || !lod.budget_ok
        || lod.estimated_draw_calls > lod.draw_call_budget
        || !hud_a.ecs_budget_telemetry.budget_ok
        || hud_hesitation_hints_count == 0
        || hud_narration_event_count == 0
        || hud_a.digest == 0
    {
        return Err(VerticalSliceError::HsrExpansionSyncAndHud(format!(
            "arena telemetry hud failed: det={hud_deterministic}, wcag={hud_all_profiles_wcag_ok}, glyphs={hud_all_profiles_glyphs_unique}, min_contrast={hud_global_min_contrast_x100}, tokens={}, draw_calls={}/{}, hints={hud_hesitation_hints_count}",
            lod.token_count, lod.estimated_draw_calls, lod.draw_call_budget,
        )));
    }

    let passed = expansion_deterministic
        && expansion_all_sets_exact
        && exp_a.spoiler_firewall_clean
        && expansion_factory_health_ok
        && sync_deterministic
        && sync_a.redaction.per_seat_redacted
        && sync_a.redaction.zero_opponent_leaks
        && sync_a.redaction.spectator_delay_gated
        && sync_a.recovery.monotonic_seq
        && sync_a.recovery.reconnect_converged
        && sync_a.recovery.desync_recovered
        && hud_deterministic
        && hud_all_profiles_wcag_ok
        && hud_all_profiles_glyphs_unique
        && lod.budget_ok
        && hud_a.ecs_budget_telemetry.budget_ok;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            exp_a.catalog_hash, sync_a.report_digest, hud_a.digest
        )
        .as_bytes(),
    );

    Ok(HsrExpansionSyncAndHudReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        expansion_card_count: exp_a.expansion_card_count,
        expansion_base_catalog_count: exp_a.base_catalog_card_count,
        expansion_combined_unique_count: exp_a.combined_unique_card_count,
        expansion_duplicate_id_count: exp_a.duplicate_id_count,
        expansion_all_sets_exact,
        expansion_spoiler_firewall_clean: exp_a.spoiler_firewall_clean,
        expansion_all_oracle_compiled_ok: exp_a.all_oracle_compiled_ok,
        expansion_factory_outlier_count: exp_a.factory_batch_report.outlier_count,
        expansion_factory_health_ok,
        expansion_deterministic,
        expansion_catalog_hash: exp_a.catalog_hash,
        sync_player_count: sync_a.player_count,
        sync_spectator_count: sync_a.spectator_count,
        sync_final_seq: sync_a.final_seq,
        sync_per_seat_redacted: sync_a.redaction.per_seat_redacted,
        sync_zero_opponent_leaks: sync_a.redaction.zero_opponent_leaks,
        sync_spectator_delay_gated: sync_a.redaction.spectator_delay_gated,
        sync_monotonic_seq: sync_a.recovery.monotonic_seq,
        sync_reconnect_converged: sync_a.recovery.reconnect_converged,
        sync_desync_recovered: sync_a.recovery.desync_recovered,
        sync_deterministic,
        sync_report_digest: sync_a.report_digest,
        hud_profiles_checked: ColorVisionProfile::ALL.len(),
        hud_all_profiles_wcag_ok,
        hud_all_profiles_glyphs_unique,
        hud_global_min_contrast_x100,
        hud_token_count: lod.token_count,
        hud_estimated_draw_calls: lod.estimated_draw_calls,
        hud_draw_call_budget: lod.draw_call_budget,
        hud_lod_budget_ok: lod.budget_ok,
        hud_ecs_budget_ok: hud_a.ecs_budget_telemetry.budget_ok,
        hud_hesitation_hints_count,
        hud_narration_event_count,
        hud_deterministic,
        hud_digest: hud_a.digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_17_gpu_arena_formal_and_loom()
-> Result<GpuArenaFormalAndLoomReport, VerticalSliceError> {
    // 1. GPU arena lifecycle verifier: VRAM tier caps, 48 B hosiery alignment & 300-frame zero-leak soak.
    let gpu_a = run_gpu_arena_verifier_showcase();
    let gpu_b = run_gpu_arena_verifier_showcase();
    let gpu_deterministic = gpu_a == gpu_b && gpu_a.report_digest == gpu_b.report_digest;
    let gpu_all_platforms_budget_ok = gpu_a
        .platforms
        .iter()
        .all(|p| p.all_arenas_within_budget && p.conservation_verified);
    let hosiery = &gpu_a.hosiery_alignment;
    let soak = &gpu_a.soak;
    if !gpu_deterministic
        || !gpu_a.all_passed
        || gpu_a.platforms.len() != 3
        || !gpu_all_platforms_budget_ok
        || hosiery.block_size_bytes != 48
        || !hosiery.size_is_aligned
        || !hosiery.arena_alloc_aligned
        || !hosiery.all_padding_zeroed
        || !soak.conservation_verified
        || !soak.zero_leak_verified
        || !soak.zero_growth_verified
        || soak.end_live_bytes != 0
        || soak.high_water_growth_bytes != 0
        || gpu_a.report_digest == 0
    {
        return Err(VerticalSliceError::GpuArenaFormalAndLoom(format!(
            "gpu arena verifier failed: det={gpu_deterministic}, all_passed={}, platforms={}, growth={}, end_live={}",
            gpu_a.all_passed,
            gpu_a.platforms.len(),
            soak.high_water_growth_bytes,
            soak.end_live_bytes,
        )));
    }

    // 2. Formal engine, network redaction & UI state invariant suite (10 models + Kani count).
    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let formal_deterministic =
        formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;
    if !formal_deterministic
        || !formal_a.all_models_verified
        || formal_a.total_count != 10
        || formal_a.passed_count != formal_a.total_count
        || formal_a.kani_harness_count != FORMAL_KANI_HARNESS_COUNT
        || formal_a.report_digest == 0
    {
        return Err(VerticalSliceError::GpuArenaFormalAndLoom(format!(
            "formal invariant suite failed: det={formal_deterministic}, passed={}/{}, kani={}",
            formal_a.passed_count, formal_a.total_count, formal_a.kani_harness_count,
        )));
    }

    // 3. Loom lock-free & async concurrency audit (10 models / 5 async, zero unsafe blocks).
    let loom_a = run_loom_concurrency_showcase();
    let loom_b = run_loom_concurrency_showcase();
    let loom_deterministic = loom_a == loom_b && loom_a.digest == loom_b.digest;
    if !loom_deterministic
        || !loom_a.all_invariants_passed
        || loom_a.loom_model_count != LOOM_MODEL_COUNT
        || loom_a.async_future_test_count != LOOM_ASYNC_FUTURE_COUNT
        || loom_a.unsafe_blocks != 0
        || loom_a.gpu_handoff.in_flight_permits != 0
        || !loom_a.net_handoff.disconnected
        || loom_a.asset_stream.stale_rejections != 1
        || loom_a.ui_arbiter.transitions_rolled_back != 1
        || loom_a.digest == 0
    {
        return Err(VerticalSliceError::GpuArenaFormalAndLoom(format!(
            "loom concurrency audit failed: det={loom_deterministic}, all_passed={}, models={}, async={}, unsafe={}",
            loom_a.all_invariants_passed,
            loom_a.loom_model_count,
            loom_a.async_future_test_count,
            loom_a.unsafe_blocks,
        )));
    }

    let passed = gpu_deterministic
        && gpu_a.all_passed
        && gpu_all_platforms_budget_ok
        && soak.zero_leak_verified
        && formal_deterministic
        && formal_a.all_models_verified
        && loom_deterministic
        && loom_a.all_invariants_passed
        && loom_a.unsafe_blocks == 0;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            gpu_a.report_digest, formal_a.report_digest, loom_a.digest
        )
        .as_bytes(),
    );

    Ok(GpuArenaFormalAndLoomReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        gpu_platform_count: gpu_a.platforms.len(),
        gpu_all_platforms_budget_ok,
        gpu_hosiery_block_size_bytes: hosiery.block_size_bytes,
        gpu_hosiery_aligned_16b: hosiery.size_is_aligned && hosiery.arena_alloc_aligned,
        gpu_hosiery_padding_zeroed: hosiery.all_padding_zeroed,
        gpu_soak_frame_count: soak.frame_count,
        gpu_soak_high_water_growth_bytes: soak.high_water_growth_bytes,
        gpu_soak_end_live_bytes: soak.end_live_bytes,
        gpu_soak_zero_leak_verified: soak.zero_leak_verified,
        gpu_deterministic,
        gpu_report_digest: gpu_a.report_digest,
        formal_passed_count: formal_a.passed_count,
        formal_total_count: formal_a.total_count,
        formal_kani_harness_count: formal_a.kani_harness_count,
        formal_all_models_verified: formal_a.all_models_verified,
        formal_deterministic,
        formal_report_digest: formal_a.report_digest,
        loom_model_count: loom_a.loom_model_count,
        loom_async_future_count: loom_a.async_future_test_count,
        loom_unsafe_blocks: loom_a.unsafe_blocks,
        loom_all_invariants_passed: loom_a.all_invariants_passed,
        loom_gpu_in_flight_permits: loom_a.gpu_handoff.in_flight_permits,
        loom_asset_stale_rejections: loom_a.asset_stream.stale_rejections,
        loom_ui_transitions_rolled_back: loom_a.ui_arbiter.transitions_rolled_back,
        loom_deterministic,
        loom_digest: loom_a.digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_18_live_renderer_shader_lab_and_offscreen()
-> Result<LiveRendererShaderLabAndOffscreenReport, VerticalSliceError> {
    // 1. WGSL shader lab: 9 naga-validated shaders + 48 B hosiery & 64 B UnifiedPathReservoir ABI.
    let shader_a = run_shader_lab_showcase();
    let shader_b = run_shader_lab_showcase();
    let shader_deterministic =
        shader_a == shader_b && shader_a.suite_digest == shader_b.suite_digest;
    let shader_unified_reservoir_bytes = verify_unified_path_reservoir_layout().ok();
    let shader_unified_reservoir_matches_64b =
        shader_unified_reservoir_bytes == Some(UNIFIED_PATH_RESERVOIR_BYTES);
    if !shader_deterministic
        || !shader_a.all_valid
        || shader_a.total_shaders != ShaderId::ALL.len()
        || shader_a.existing_count != 4
        || shader_a.lab_count != 5
        || shader_a.hosiery_uniform_bytes != Some(48)
        || !shader_a.hosiery_layout_matches_bridge
        || !shader_unified_reservoir_matches_64b
        || shader_a.suite_digest == 0
    {
        return Err(VerticalSliceError::LiveRendererShaderLabAndOffscreen(
            format!(
                "shader lab failed: det={shader_deterministic}, valid={}, total={}, hosiery={:?}, reservoir={shader_unified_reservoir_bytes:?}",
                shader_a.all_valid, shader_a.total_shaders, shader_a.hosiery_uniform_bytes,
            ),
        ));
    }

    // 2. Bevy 0.20.1 6-node RenderGraph, zero-growth extraction, 300-frame profiler & RTXDI 3.0.
    let renderer_a = run_bevy_renderer_showcase();
    let renderer_b = run_bevy_renderer_showcase();
    let renderer_deterministic =
        renderer_a == renderer_b && renderer_a.report_digest == renderer_b.report_digest;
    let dlss_decorrelation = DecorrelationConfig::for_upscaler(ActiveUpscalerKind::DlssSrRr);
    let renderer_dlss_rr_auto_decorrelation = dlss_decorrelation.enabled
        && dlss_decorrelation.duplication_map_enabled
        && dlss_decorrelation.decorrelation_factor > 0.0;
    if !renderer_deterministic
        || renderer_a.graph.nodes.len() != EfRenderNodeKind::ALL.len()
        || renderer_a.graph.execution_order.len() != EfRenderNodeKind::ALL.len()
        || !renderer_a.zero_capacity_growth
        || !renderer_a.arena_audit_passed
        || renderer_a.profiler.hardware_label != HardwareExecutionLabel::HeadlessCi
        || renderer_a.profiler.warmup_frames != SHOWCASE_WARMUP_FRAMES
        || renderer_a.profiler.measured_frames != SHOWCASE_MEASURED_FRAMES
        || !renderer_a.profiler.all_passes_passed
        || renderer_a.restir_config.reconnection_mode != ReconnectionMode::Footprint
        || !renderer_a.restir_config.unified_di_gi_reservoir
        || !renderer_a.restir_config.reciprocal_neighbor_pairing
        || !renderer_dlss_rr_auto_decorrelation
        || renderer_a.hosiery_block_size_bytes != 48
        || renderer_a.report_digest == 0
    {
        return Err(VerticalSliceError::LiveRendererShaderLabAndOffscreen(
            format!(
                "bevy renderer failed: det={renderer_deterministic}, nodes={}, zero_growth={}, arena={}, measured={}, recon={}",
                renderer_a.graph.nodes.len(),
                renderer_a.zero_capacity_growth,
                renderer_a.arena_audit_passed,
                renderer_a.profiler.measured_frames,
                renderer_a.restir_config.reconnection_mode.label(),
            ),
        ));
    }

    // 3. Offscreen GPU capture: 4 canonical 512x512 scenes with zero leaked staging bytes.
    let offscreen = run_gpu_offscreen_showcase();
    let offscreen_scene_count = offscreen.results.len();
    let offscreen_scenes_clean = offscreen
        .results
        .iter()
        .all(|res| res.golden_passed && res.arena_live_bytes_after_free == 0);
    if !offscreen.all_passed
        || offscreen.width != CANONICAL_CAPTURE_SIZE
        || offscreen.height != CANONICAL_CAPTURE_SIZE
        || offscreen_scene_count != 4
        || offscreen.total_arena_live_bytes_after_free != 0
        || !offscreen_scenes_clean
        || offscreen.suite_digest == 0
    {
        return Err(VerticalSliceError::LiveRendererShaderLabAndOffscreen(
            format!(
                "gpu offscreen failed: all_passed={}, backend={}, scenes={offscreen_scene_count}, size={}x{}, leaked={}",
                offscreen.all_passed,
                offscreen.backend_kind.label(),
                offscreen.width,
                offscreen.height,
                offscreen.total_arena_live_bytes_after_free,
            ),
        ));
    }

    let passed = shader_deterministic
        && shader_a.all_valid
        && shader_unified_reservoir_matches_64b
        && renderer_deterministic
        && renderer_a.zero_capacity_growth
        && renderer_a.arena_audit_passed
        && renderer_a.profiler.all_passes_passed
        && renderer_dlss_rr_auto_decorrelation
        && offscreen.all_passed
        && offscreen.total_arena_live_bytes_after_free == 0
        && offscreen_scenes_clean;

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            shader_a.suite_digest, renderer_a.report_digest, offscreen.suite_digest
        )
        .as_bytes(),
    );

    Ok(LiveRendererShaderLabAndOffscreenReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        shader_total_count: shader_a.total_shaders,
        shader_existing_count: shader_a.existing_count,
        shader_lab_count: shader_a.lab_count,
        shader_all_valid: shader_a.all_valid,
        shader_hosiery_uniform_bytes: shader_a.hosiery_uniform_bytes,
        shader_hosiery_layout_matches_bridge: shader_a.hosiery_layout_matches_bridge,
        shader_unified_reservoir_bytes,
        shader_unified_reservoir_matches_64b,
        shader_deterministic,
        shader_suite_digest: shader_a.suite_digest,
        renderer_node_count: renderer_a.graph.nodes.len(),
        renderer_warmup_frames: renderer_a.profiler.warmup_frames,
        renderer_measured_frames: renderer_a.profiler.measured_frames,
        renderer_zero_capacity_growth: renderer_a.zero_capacity_growth,
        renderer_arena_audit_passed: renderer_a.arena_audit_passed,
        renderer_all_passes_passed: renderer_a.profiler.all_passes_passed,
        renderer_reconnection_mode: renderer_a
            .restir_config
            .reconnection_mode
            .label()
            .to_owned(),
        renderer_unified_di_gi_reservoir: renderer_a.restir_config.unified_di_gi_reservoir,
        renderer_reciprocal_neighbor_pairing: renderer_a.restir_config.reciprocal_neighbor_pairing,
        renderer_dlss_rr_auto_decorrelation,
        renderer_hosiery_block_size_bytes: renderer_a.hosiery_block_size_bytes,
        renderer_deterministic,
        renderer_report_digest: renderer_a.report_digest,
        offscreen_backend_kind: offscreen.backend_kind.label().to_owned(),
        offscreen_adapter_name: offscreen.adapter_name,
        offscreen_width: offscreen.width,
        offscreen_height: offscreen.height,
        offscreen_scene_count,
        offscreen_total_leaked_bytes: offscreen.total_arena_live_bytes_after_free,
        offscreen_all_passed: offscreen.all_passed,
        offscreen_suite_digest: offscreen.suite_digest,
        pillar_digest,
    })
}
