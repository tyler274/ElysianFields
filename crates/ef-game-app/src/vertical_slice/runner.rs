use super::*;

/// Executes all forty-nine headless Elysian Fields vertical-slice pillars end-to-end.
pub fn run_headless_vertical_slice() -> Result<VerticalSliceReport, VerticalSliceError> {
    let mut shell_app = build_headless_shell_app();
    shell_app.update();

    let catalog_card_count = shell_app
        .world()
        .resource::<HsrCatalogResource>()
        .cards
        .len();
    let act0_tutorial = run_pillar_1_act0_tutorial(&mut shell_app)?;
    let commander_skirmish = run_pillar_2_commander_skirmish()?;
    let roguelike_pvpve = run_pillar_3_roguelike_pvpve()?;
    let stage3d_theater = run_pillar_4_stage3d_theater()?;
    let dormant_clinic = run_pillar_5_dormant_clinic(&mut shell_app)?;
    let universal_mtg_and_penacony = run_pillar_6_universal_mtg_and_penacony()?;
    let pathtrace_rig_and_studio = run_pillar_7_pathtrace_rig_and_studio()?;
    let campaign_meta_and_production_ops = run_pillar_8_campaign_meta_and_production_ops()?;
    let beyond_arena_and_interactive_match = run_pillar_9_beyond_arena_and_interactive_match()?;
    let bevy_3d_mechanics_lobby_story = run_pillar_10_bevy_3d_mechanics_lobby_story()?;
    let audio_voice_vfx_choreography = run_pillar_11_audio_voice_vfx_choreography()?;
    let roguelike_pvpve_and_meta_progression =
        run_pillar_12_roguelike_pvpve_and_meta_progression()?;
    let card_factory_render_and_extended_qa = run_pillar_13_card_factory_render_and_extended_qa()?;
    let wgpu_bridge_ingest_and_broadcast = run_pillar_14_wgpu_bridge_ingest_and_broadcast()?;
    let playable_client_theater_and_playtest =
        run_pillar_15_playable_client_theater_and_playtest()?;
    let hsr_expansion_sync_and_hud = run_pillar_16_hsr_expansion_sync_and_hud()?;
    let gpu_arena_formal_and_loom = run_pillar_17_gpu_arena_formal_and_loom()?;
    let live_renderer_shader_lab_and_offscreen =
        run_pillar_18_live_renderer_shader_lab_and_offscreen()?;
    let neural_rendering_frontier = run_pillar_19_neural_rendering_frontier()?;
    let virtual_geometry_and_streaming = run_pillar_20_virtual_geometry_and_streaming()?;
    let solari_020_lighting = run_pillar_21_solari_020_lighting()?;
    let formal_ecs_and_gpu_swarms = run_pillar_22_formal_ecs_and_gpu_swarms()?;
    let full_rules_playable_and_campaign = run_pillar_23_full_rules_playable_and_campaign()?;
    let playable_shell_and_exact_dag = run_pillar_24_playable_shell_and_exact_dag()?;
    let interactive_playable_and_gpu_compute =
        run_pillar_25_interactive_playable_and_gpu_compute()?;
    let live_multiplayer_audio_and_fv_r3 = run_pillar_26_live_multiplayer_audio_and_fv_r3()?;
    let catalog_28k_packaging_and_runner = run_pillar_27_catalog_28k_packaging_and_runner()?;
    let live_ai_draft_and_ranked_ops = run_pillar_28_live_ai_draft_and_ranked_ops()?;
    let gpu_cloth_hair_studio_and_fv4 = run_pillar_29_gpu_cloth_hair_studio_and_fv4()?;
    let full_card_commander_corpus_and_oracles =
        run_pillar_30_full_card_commander_corpus_and_oracles()?;
    let multiplayer_pod_spatial_audio_and_replay =
        run_pillar_31_multiplayer_pod_spatial_audio_and_replay()?;
    let pathtrace_tabletop_upscaler_and_vrm_summons =
        run_pillar_32_pathtrace_tabletop_upscaler_and_vrm_summons()?;
    let oracle_compiler_chaos_sim_and_fv5 = run_pillar_33_oracle_compiler_chaos_sim_and_fv5()?;
    let tabletop_hud_coach_and_corpus_bridge =
        run_pillar_34_tabletop_hud_coach_and_corpus_bridge()?;
    let hsrmd_stage3d_audiobook_and_genre_bridge =
        run_pillar_35_hsrmd_stage3d_audiobook_and_genre_bridge()?;
    let holo_summon_scene11_and_board_clarity =
        run_pillar_36_holo_summon_scene11_and_board_clarity()?;
    let recursive_subgames_layers_and_permutations =
        run_pillar_37_recursive_subgames_layers_and_permutations()?;
    let divergent_currency_and_raccoon_betrayal =
        run_pillar_38_divergent_currency_and_raccoon_betrayal()?;
    let formal_ratchet_vi_triad_and_release_gate =
        run_pillar_39_formal_ratchet_vi_triad_and_release_gate()?;
    let multiplayer_commander_and_deckbuilder =
        run_pillar_40_multiplayer_commander_and_deckbuilder()?;
    let story_roguelike_betrayal_and_tutorial_hub =
        run_pillar_41_story_roguelike_betrayal_and_tutorial_hub()?;
    let card_renderer_and_mechanic_explainer =
        run_pillar_42_card_renderer_and_mechanic_explainer()?;
    let browser_wasm_gateway_and_arena_gui = run_pillar_43_browser_wasm_gateway_and_arena_gui()?;
    let worktree_orchestrator_and_design_workbench =
        run_pillar_44_worktree_orchestrator_and_design_workbench()?;
    let deck_collection_upgrade_and_search = run_pillar_45_deck_collection_upgrade_and_search()?;
    let hsr_dfc_sagas_limited_and_sideboard = run_pillar_46_hsr_dfc_sagas_limited_and_sideboard()?;
    let commander_politics_stack_and_board_presets =
        run_pillar_47_commander_politics_stack_and_board_presets()?;
    let matchmaker_quests_and_cosmetics = run_pillar_48_matchmaker_quests_and_cosmetics()?;
    let mobile_touch_voice_emote_and_spectator_hud =
        run_pillar_49_mobile_touch_voice_emote_and_spectator_hud()?;

    let all_pillars_passed = act0_tutorial.status == PillarStatus::Passed
        && commander_skirmish.status == PillarStatus::Passed
        && roguelike_pvpve.status == PillarStatus::Passed
        && stage3d_theater.status == PillarStatus::Passed
        && dormant_clinic.status == PillarStatus::Passed
        && universal_mtg_and_penacony.status == PillarStatus::Passed
        && universal_mtg_and_penacony.passed
        && pathtrace_rig_and_studio.status == PillarStatus::Passed
        && pathtrace_rig_and_studio.passed
        && campaign_meta_and_production_ops.status == PillarStatus::Passed
        && campaign_meta_and_production_ops.passed
        && beyond_arena_and_interactive_match.status == PillarStatus::Passed
        && beyond_arena_and_interactive_match.passed
        && bevy_3d_mechanics_lobby_story.status == PillarStatus::Passed
        && bevy_3d_mechanics_lobby_story.passed
        && audio_voice_vfx_choreography.status == PillarStatus::Passed
        && audio_voice_vfx_choreography.passed
        && roguelike_pvpve_and_meta_progression.status == PillarStatus::Passed
        && roguelike_pvpve_and_meta_progression.passed
        && card_factory_render_and_extended_qa.status == PillarStatus::Passed
        && card_factory_render_and_extended_qa.passed
        && wgpu_bridge_ingest_and_broadcast.status == PillarStatus::Passed
        && wgpu_bridge_ingest_and_broadcast.passed
        && playable_client_theater_and_playtest.status == PillarStatus::Passed
        && playable_client_theater_and_playtest.passed
        && hsr_expansion_sync_and_hud.status == PillarStatus::Passed
        && hsr_expansion_sync_and_hud.passed
        && gpu_arena_formal_and_loom.status == PillarStatus::Passed
        && gpu_arena_formal_and_loom.passed
        && live_renderer_shader_lab_and_offscreen.status == PillarStatus::Passed
        && live_renderer_shader_lab_and_offscreen.passed
        && neural_rendering_frontier.status == PillarStatus::Passed
        && neural_rendering_frontier.passed
        && virtual_geometry_and_streaming.status == PillarStatus::Passed
        && virtual_geometry_and_streaming.passed
        && solari_020_lighting.status == PillarStatus::Passed
        && solari_020_lighting.passed
        && formal_ecs_and_gpu_swarms.status == PillarStatus::Passed
        && formal_ecs_and_gpu_swarms.passed
        && full_rules_playable_and_campaign.status == PillarStatus::Passed
        && full_rules_playable_and_campaign.passed
        && playable_shell_and_exact_dag.status == PillarStatus::Passed
        && playable_shell_and_exact_dag.passed
        && interactive_playable_and_gpu_compute.status == PillarStatus::Passed
        && interactive_playable_and_gpu_compute.passed
        && live_multiplayer_audio_and_fv_r3.status == PillarStatus::Passed
        && live_multiplayer_audio_and_fv_r3.passed
        && catalog_28k_packaging_and_runner.status == PillarStatus::Passed
        && catalog_28k_packaging_and_runner.passed
        && live_ai_draft_and_ranked_ops.status == PillarStatus::Passed
        && live_ai_draft_and_ranked_ops.passed
        && gpu_cloth_hair_studio_and_fv4.status == PillarStatus::Passed
        && gpu_cloth_hair_studio_and_fv4.passed
        && full_card_commander_corpus_and_oracles.status == PillarStatus::Passed
        && full_card_commander_corpus_and_oracles.passed
        && multiplayer_pod_spatial_audio_and_replay.status == PillarStatus::Passed
        && multiplayer_pod_spatial_audio_and_replay.passed
        && pathtrace_tabletop_upscaler_and_vrm_summons.status == PillarStatus::Passed
        && pathtrace_tabletop_upscaler_and_vrm_summons.passed
        && oracle_compiler_chaos_sim_and_fv5.status == PillarStatus::Passed
        && oracle_compiler_chaos_sim_and_fv5.passed
        && tabletop_hud_coach_and_corpus_bridge.status == PillarStatus::Passed
        && tabletop_hud_coach_and_corpus_bridge.passed
        && hsrmd_stage3d_audiobook_and_genre_bridge.status == PillarStatus::Passed
        && hsrmd_stage3d_audiobook_and_genre_bridge.passed
        && holo_summon_scene11_and_board_clarity.status == PillarStatus::Passed
        && holo_summon_scene11_and_board_clarity.passed
        && recursive_subgames_layers_and_permutations.status == PillarStatus::Passed
        && recursive_subgames_layers_and_permutations.passed
        && divergent_currency_and_raccoon_betrayal.status == PillarStatus::Passed
        && divergent_currency_and_raccoon_betrayal.passed
        && formal_ratchet_vi_triad_and_release_gate.status == PillarStatus::Passed
        && formal_ratchet_vi_triad_and_release_gate.passed
        && multiplayer_commander_and_deckbuilder.status == PillarStatus::Passed
        && multiplayer_commander_and_deckbuilder.passed
        && story_roguelike_betrayal_and_tutorial_hub.status == PillarStatus::Passed
        && story_roguelike_betrayal_and_tutorial_hub.passed
        && card_renderer_and_mechanic_explainer.status == PillarStatus::Passed
        && card_renderer_and_mechanic_explainer.passed
        && browser_wasm_gateway_and_arena_gui.status == PillarStatus::Passed
        && browser_wasm_gateway_and_arena_gui.passed
        && worktree_orchestrator_and_design_workbench.status == PillarStatus::Passed
        && worktree_orchestrator_and_design_workbench.passed
        && deck_collection_upgrade_and_search.status == PillarStatus::Passed
        && deck_collection_upgrade_and_search.passed
        && hsr_dfc_sagas_limited_and_sideboard.status == PillarStatus::Passed
        && hsr_dfc_sagas_limited_and_sideboard.passed
        && commander_politics_stack_and_board_presets.status == PillarStatus::Passed
        && commander_politics_stack_and_board_presets.passed
        && matchmaker_quests_and_cosmetics.status == PillarStatus::Passed
        && matchmaker_quests_and_cosmetics.passed
        && mobile_touch_voice_emote_and_spectator_hud.status == PillarStatus::Passed
        && mobile_touch_voice_emote_and_spectator_hud.passed;

    Ok(VerticalSliceReport {
        schema_version: VERTICAL_SLICE_SCHEMA_VERSION.to_owned(),
        catalog_card_count,
        act0_tutorial,
        commander_skirmish,
        roguelike_pvpve,
        stage3d_theater,
        dormant_clinic,
        universal_mtg_and_penacony,
        pathtrace_rig_and_studio,
        campaign_meta_and_production_ops,
        beyond_arena_and_interactive_match,
        bevy_3d_mechanics_lobby_story,
        audio_voice_vfx_choreography,
        roguelike_pvpve_and_meta_progression,
        card_factory_render_and_extended_qa,
        wgpu_bridge_ingest_and_broadcast,
        playable_client_theater_and_playtest,
        hsr_expansion_sync_and_hud,
        gpu_arena_formal_and_loom,
        live_renderer_shader_lab_and_offscreen,
        neural_rendering_frontier,
        virtual_geometry_and_streaming,
        solari_020_lighting,
        formal_ecs_and_gpu_swarms,
        full_rules_playable_and_campaign,
        playable_shell_and_exact_dag,
        interactive_playable_and_gpu_compute,
        live_multiplayer_audio_and_fv_r3,
        catalog_28k_packaging_and_runner,
        live_ai_draft_and_ranked_ops,
        gpu_cloth_hair_studio_and_fv4,
        full_card_commander_corpus_and_oracles,
        multiplayer_pod_spatial_audio_and_replay,
        pathtrace_tabletop_upscaler_and_vrm_summons,
        oracle_compiler_chaos_sim_and_fv5,
        tabletop_hud_coach_and_corpus_bridge,
        hsrmd_stage3d_audiobook_and_genre_bridge,
        holo_summon_scene11_and_board_clarity,
        recursive_subgames_layers_and_permutations,
        divergent_currency_and_raccoon_betrayal,
        formal_ratchet_vi_triad_and_release_gate,
        multiplayer_commander_and_deckbuilder,
        story_roguelike_betrayal_and_tutorial_hub,
        card_renderer_and_mechanic_explainer,
        browser_wasm_gateway_and_arena_gui,
        worktree_orchestrator_and_design_workbench,
        deck_collection_upgrade_and_search,
        hsr_dfc_sagas_limited_and_sideboard,
        commander_politics_stack_and_board_presets,
        matchmaker_quests_and_cosmetics,
        mobile_touch_voice_emote_and_spectator_hud,
        all_pillars_passed,
    })
}

pub(super) fn dispatch_shell_command(app: &mut bevy::prelude::App, command: ShellCommand) {
    app.world_mut().write_message(command);
    app.update();
    app.update();
}

pub(super) fn run_pillar_1_act0_tutorial(
    shell_app: &mut bevy::prelude::App,
) -> Result<Act0TutorialReport, VerticalSliceError> {
    dispatch_shell_command(shell_app, ShellCommand::LaunchAct0Tutorial);

    let errors = shell_app.world().resource::<ShellErrorLog>();
    if !errors.0.is_empty() {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "unexpected shell errors: {:?}",
            errors.0
        )));
    }

    let mode = *shell_app.world().resource::<State<GameModeState>>().get();
    if mode != GameModeState::GuidedTutorial {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "expected GuidedTutorial mode, got {mode:?}"
        )));
    }

    let director = &shell_app.world().resource::<TutorialDirectorResource>().0;
    let guidance_level = director.guidance_level();
    if guidance_level != GuidanceLevel::HandHeld {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "expected HandHeld guidance, got {guidance_level:?}"
        )));
    }

    let engine = shell_app
        .world()
        .resource::<RulesEngineResource>()
        .0
        .as_ref()
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("rules engine resource missing".to_owned())
        })?;
    let (_, prompt) = director
        .current_prompt(&engine.state.game, PlayerId(0))
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("expected active HandHeld tutorial prompt".to_owned())
        })?;

    // Exercise auto-tapper with a manual lock preserved.
    let sources = vec![
        ManaSourceSpec {
            object_id: ObjectId(101),
            produces: vec![Color::White],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(102),
            produces: vec![Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(103),
            produces: vec![Color::White, Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Dual,
            tapped: TapState::Untapped,
        },
    ];
    let locked_id = ObjectId(102);
    let cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
    };
    let tap_plan = auto_tap_for_cost(&sources, &cost, &[locked_id])
        .map_err(|err| VerticalSliceError::Act0Tutorial(format!("auto_tap failed: {err}")))?;
    let locked_source_preserved = !tap_plan.tapped_sources.contains(&locked_id);
    if !locked_source_preserved || tap_plan.tapped_sources.len() != 2 {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "unexpected tap plan: {:?}",
            tap_plan.tapped_sources
        )));
    }

    // Spawn a physical Avian 0.8 card slab with a tutorial highlight pulse.
    let mut tabletop_app = build_headless_tabletop_app();
    let card_entity = spawn_card_slab(
        &mut tabletop_app.world_mut().commands(),
        TabletopCard::new(
            ObjectId(201),
            PlayerId(0),
            ZoneKind::Battlefield,
            CardPoseState::Untapped,
            Vec3::new(0.0, 0.2, 0.0),
            Quat::IDENTITY,
        ),
        Transform::from_xyz(0.0, 0.5, 0.0),
    );
    tabletop_app.world_mut().flush();
    tabletop_app
        .world_mut()
        .entity_mut(card_entity)
        .insert(TutorialHighlightPulse::new(prompt.highlight_target));
    tabletop_app.update();

    let world = tabletop_app.world();
    let entity_ref = world.get_entity(card_entity).map_err(|err| {
        VerticalSliceError::Act0Tutorial(format!("spawned card slab entity missing: {err}"))
    })?;
    let has_collider = entity_ref.contains::<Collider>() && entity_ref.contains::<RigidBody>();
    let has_finite_transform = entity_ref
        .get::<Transform>()
        .is_some_and(|t| t.translation.is_finite() && t.rotation.is_finite());
    if !has_collider || !has_finite_transform {
        return Err(VerticalSliceError::Act0Tutorial(
            "card slab missing Avian collider/body or finite transform".to_owned(),
        ));
    }

    // Trigger Doomsday Beast summon sequence and Phase-2 boss audio crossfade.
    let mut vfx_app = build_headless_vfx_app();
    {
        let mut active = vfx_app.world_mut().resource_mut::<ActiveSummons>();
        active.push(SummonSequence::new(
            "doomsday-beast-summon",
            "Doomsday Beast, Engine of Ruin",
            PathIdentity::Destruction,
            Some(ElementalType::Quantum),
            2.5,
        ));
        advance_summons_by(&mut active, 1.3);
    }
    let pose = vfx_app
        .world()
        .resource::<ActiveSummons>()
        .latest_pose
        .clone()
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("summon sequence produced no camera pose".to_owned())
        })?;
    if !pose.hologram_progress.is_finite() || pose.hologram_progress <= 0.0 {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "invalid hologram progress: {}",
            pose.hologram_progress
        )));
    }

    let mut boss_saga = BossPhaseSaga::new(vec![
        BossPhaseSpec {
            phase_number: 1,
            title: "Antimatter Vanguard".to_owned(),
            hp_threshold: 40,
            music_track_id: "hoyo-dawn-of-disaster".to_owned(),
            stage3d_cue_id: "hss-doomsday-phase-1".to_owned(),
        },
        BossPhaseSpec {
            phase_number: 2,
            title: "Engine of Ruin".to_owned(),
            hp_threshold: 20,
            music_track_id: "hoyo-doomsday-catastrophe".to_owned(),
            stage3d_cue_id: "hss-doomsday-phase-2".to_owned(),
        },
    ]);
    let crossfade = {
        let mut director = vfx_app.world_mut().resource_mut::<BossPhaseAudioDirector>();
        let _ = director.trigger_track("hoyo-dawn-of-disaster", 600);
        director
            .evaluate_boss_saga(&mut boss_saga, 18)
            .ok_or_else(|| {
                VerticalSliceError::Act0Tutorial(
                    "expected Phase-2 boss AudioCrossfadeCommand".to_owned(),
                )
            })?
    };

    Ok(Act0TutorialReport {
        status: PillarStatus::Passed,
        mode,
        guidance_level,
        prompt_title: prompt.headline,
        auto_tapped_source_ids: tap_plan.tapped_sources.into_iter().map(|id| id.0).collect(),
        locked_source_preserved,
        card_slab_entity_spawned: true,
        summon_sequence_id: "doomsday-beast-summon".to_owned(),
        summon_phase_reached: format!("{:?}", pose.phase),
        hologram_progress: pose.hologram_progress,
        phase2_music_track: crossfade.to_track,
        phase2_stinger_cue_id: crossfade.stinger_cue_id,
    })
}

pub(super) fn make_card_meta(
    object_id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("vs-card-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: Vec::new(),
        color_identity: ColorIdentity::default(),
    }
}

pub(super) fn run_pillar_2_commander_skirmish()
-> Result<CommanderSkirmishReport, VerticalSliceError> {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, seats.to_vec())
        .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

    let mut hand_ids_by_seat: Vec<(PlayerId, Vec<ObjectId>)> = Vec::with_capacity(seats.len());
    let mut all_library_ids: BTreeSet<ObjectId> = BTreeSet::new();

    for (idx, seat) in seats.iter().enumerate() {
        let base = (idx as u64 + 1) * 10_000;
        let hand_a = ObjectId(base + 101);
        let hand_b = ObjectId(base + 102);
        engine.register_card_in_zone(
            make_card_meta(hand_a.0, *seat, "Hidden Hand Alpha", CardKind::Instant),
            ZoneKind::Hand,
            Some(*seat),
        );
        engine.register_card_in_zone(
            make_card_meta(hand_b.0, *seat, "Hidden Hand Beta", CardKind::Land),
            ZoneKind::Hand,
            Some(*seat),
        );
        hand_ids_by_seat.push((*seat, vec![hand_a, hand_b]));

        for offset in 201..204 {
            let lib_id = ObjectId(base + offset);
            engine.register_card_in_zone(
                make_card_meta(lib_id.0, *seat, "Hidden Library Card", CardKind::Creature),
                ZoneKind::Library,
                Some(*seat),
            );
            all_library_ids.insert(lib_id);
        }
    }

    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, *seat);
    }

    let mut net_app = build_headless_net_app(server);
    net_app.update();

    let initial_table = {
        let mut query = net_app
            .world_mut()
            .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
        query
            .single(net_app.world())
            .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?
            .clone()
    };

    // Confirm unauthorized cross-seat command fails closed.
    let cross_seat_res = net_app
        .world_mut()
        .resource_mut::<AuthoritativeServerState>()
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(2),
                action: GameAction::PassPriority,
            },
        );
    let unauthorized_cross_seat_rejected = matches!(
        cross_seat_res,
        Err(NetCommandError::UnauthorizedSeat { .. })
    );
    if !unauthorized_cross_seat_rejected {
        return Err(VerticalSliceError::CommanderSkirmish(
            "expected unauthorized cross-seat command rejection".to_owned(),
        ));
    }

    // Execute legal PassPriority from seat 1 and verify PublicTableState advances priority.
    let _snapshot_after_pass = net_app
        .world_mut()
        .resource_mut::<AuthoritativeServerState>()
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
        )
        .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

    net_app.update();

    let updated_table = {
        let mut query = net_app
            .world_mut()
            .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
        query
            .single(net_app.world())
            .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?
            .clone()
    };
    if updated_table.priority_player == initial_table.priority_player {
        return Err(VerticalSliceError::CommanderSkirmish(
            "PassPriority did not advance PublicTableState priority_player".to_owned(),
        ));
    }

    // Strict fog-of-war audit across all four seats.
    let mut leaked_opponent_hand_ids = 0usize;
    let mut leaked_library_ids = 0usize;
    {
        let auth = net_app.world().resource::<AuthoritativeServerState>();
        for &viewer in &seats {
            let snapshot: SeatPrivateSnapshot = auth.build_seat_snapshot(viewer);
            let encoded = serde_json::to_string(&snapshot)
                .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

            for player_view in &snapshot.mtg_view.players {
                if player_view.player == viewer {
                    if !matches!(player_view.hand, RedactedZoneView::Public(_)) {
                        return Err(VerticalSliceError::CommanderSkirmish(format!(
                            "viewer {viewer} should see own hand"
                        )));
                    }
                } else if !matches!(player_view.hand, RedactedZoneView::HiddenCount(2)) {
                    leaked_opponent_hand_ids += 1;
                }
                if !matches!(player_view.library, RedactedZoneView::HiddenCount(3)) {
                    leaked_library_ids += 1;
                }
            }

            for (owner, hand_ids) in &hand_ids_by_seat {
                if *owner != viewer {
                    for id in hand_ids {
                        if encoded.contains(&id.0.to_string()) {
                            leaked_opponent_hand_ids += 1;
                        }
                    }
                }
            }
            for lib_id in &all_library_ids {
                if encoded.contains(&lib_id.0.to_string()) {
                    leaked_library_ids += 1;
                }
            }
        }
    }

    if leaked_opponent_hand_ids > 0 || leaked_library_ids > 0 {
        return Err(VerticalSliceError::CommanderSkirmish(format!(
            "fog-of-war violation: opponent_hand_leaks={leaked_opponent_hand_ids}, library_leaks={leaked_library_ids}"
        )));
    }

    Ok(CommanderSkirmishReport {
        status: PillarStatus::Passed,
        seat_count: updated_table.active_player_count,
        initial_priority_seat: initial_table.priority_player.0,
        updated_priority_seat: updated_table.priority_player.0,
        unauthorized_cross_seat_rejected,
        fog_of_war_redaction: FogOfWarAudit {
            seats_verified: seats.len(),
            leaked_opponent_hand_ids,
            leaked_library_ids,
        },
    })
}

pub(super) fn run_pillar_3_roguelike_pvpve() -> Result<RoguelikePvPvEReport, VerticalSliceError> {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mode = ExpeditionMode::co_op(seats.to_vec(), PlayerId(1))
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let protocol = ThresholdProtocol::new(2)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let mut run = RoguelikeRunState::new(VERTICAL_SLICE_RUN_SEED, mode, protocol, 100, Vec::new())
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let plane_count = run.map.planes.len();
    let plane1_node_count = run.map.planes[0].len();
    if plane_count != 3 || plane1_node_count == 0 {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "unexpected DAG shape: planes={plane_count}, plane1_nodes={plane1_node_count}"
        )));
    }

    let first_edge = run.map.planes[0][0].next.first().copied().ok_or_else(|| {
        VerticalSliceError::RoguelikePvPvE("plane 1 entry node has no outgoing edge".to_owned())
    })?;
    let moved_node = run
        .move_to_node(first_edge)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    // Currency Wars economy settlement, equipment synthesis, Star-Merge, and bond check.
    let mut wallet = EconomyWallet::new(20);
    let income = wallet.settle_round_income(RoundOutcome::Victory);

    let pool = default_unit_pool();
    let march = pool
        .iter()
        .find(|u| u.unit_id == "march_7th")
        .cloned()
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("missing march_7th in default unit pool".to_owned())
        })?;
    let dan_heng = pool
        .iter()
        .find(|u| u.unit_id == "dan_heng")
        .cloned()
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("missing dan_heng in default unit pool".to_owned())
        })?;

    let mut board = CurrencyBoard::with_pool(VERTICAL_SLICE_RUN_SEED, vec![march.clone()]);
    let gear = synthesize(
        EquipmentComponent::StarlightCore,
        EquipmentComponent::AmberPlate,
    );
    let field_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::OnField);
    let _bench_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);
    board
        .equip_item(field_id, gear.clone())
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    board.shop = vec![ShopOffer {
        slot: 0,
        unit: march.clone(),
        purchased: OfferState::Available,
    }];
    let merge = board
        .purchase_and_auto_merge(&mut wallet, 0)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    if merge.final_star != StarRank::Two {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "expected StarRank::Two after merge, got {:?}",
            merge.final_star
        )));
    }
    let survivor = board
        .units
        .iter()
        .find(|u| u.instance_id == merge.unit_instance_id)
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("merged survivor unit missing".to_owned())
        })?;
    if !survivor.equipment.contains(&gear) {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "Star-Merge dropped equipped synthesized item".to_owned(),
        ));
    }
    let merged_unit_id = survivor.unit_id.clone();

    let _ = board.add_unit_direct(&dan_heng, StarRank::One, UnitPosition::OnField);
    let active_bonds_count = evaluate_bonds(&board.units)
        .into_iter()
        .filter(|(_, status)| status.breakpoint >= BondBreakpoint::Bronze)
        .count();

    // Trashy Raccoon PvPvE covert skim -> redaction verification -> overt betrayal stinger.
    let mut raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
            max_syndicate_size: 2,
        },
        seats,
        100,
        40,
    );
    let traitor = PlayerId(4);
    let loyalist = PlayerId(1);
    let _ = raid
        .apply_action(traitor, RaccoonAction::EnterCovertRaccoon)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let _ = raid
        .apply_action(traitor, RaccoonAction::SkimSharedLoot { amount: 20 })
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let pre_betrayal_view = redact_pvpve_for_seat(&raid, loyalist);
    let covert_allegiance_redacted_before_betrayal = matches!(
        pre_betrayal_view.seats.get(&traitor),
        Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
    );
    if !covert_allegiance_redacted_before_betrayal {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "covert Trashy Raccoon allegiance leaked to Loyalist prior to betrayal".to_owned(),
        ));
    }

    let _ = raid
        .apply_action(
            traitor,
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::SoloHeist,
            },
        )
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let betrayal_stinger_fired = raid
        .emitted_cues
        .iter()
        .any(|cue| cue == BETRAYAL_STINGER_CUE);
    if !betrayal_stinger_fired {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "expected `{BETRAYAL_STINGER_CUE}` stinger cue on overt betrayal"
        )));
    }

    let post_betrayal_view = redact_pvpve_for_seat(&raid, loyalist);
    let overt_betrayal_public_after_reveal = matches!(
        post_betrayal_view.seats.get(&traitor),
        Some(RedactedAllegianceView::PublicOvertRaccoon { .. })
    );
    if !overt_betrayal_public_after_reveal {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "overt betrayal did not become public to Loyalists".to_owned(),
        ));
    }

    Ok(RoguelikePvPvEReport {
        status: PillarStatus::Passed,
        seed: VERTICAL_SLICE_RUN_SEED,
        threshold_protocol: protocol.level(),
        plane_count,
        plane1_node_count,
        moved_to_node_id: moved_node.id.0,
        round_income_total: income.total,
        merged_unit_id,
        merged_star_rank: merge.final_star,
        active_bonds_count,
        synthesized_equipment_name: gear.name,
        covert_allegiance_redacted_before_betrayal,
        betrayal_stinger_fired,
        betrayal_stinger_cue_id: BETRAYAL_STINGER_CUE.to_owned(),
        overt_betrayal_public_after_reveal,
    })
}

pub(super) fn run_pillar_4_stage3d_theater() -> Result<Stage3dTheaterReport, VerticalSliceError> {
    let act: Stage3dAct = serde_json::from_str(EMBEDDED_STAGE3D_ACT_JSON)
        .map_err(|err| VerticalSliceError::Stage3dTheater(format!("fixture parse error: {err}")))?;
    let endpoint = VoiceboxEndpoint::parse_loopback(LOOPBACK_VOICEBOX_ENDPOINT)
        .map_err(|err| VerticalSliceError::Stage3dTheater(err.to_string()))?;

    let expected_narrator_pose = map_beat_to_vrm_pose(&act.beats[0]);
    let expected_stelle_pose = map_beat_to_vrm_pose(&act.beats[1]);
    let volume_id = act.volume_id.clone();
    let act_title = act.act_title.clone();

    let mut stage_app = build_headless_stage_app();
    {
        let mut controller = stage_app
            .world_mut()
            .resource_mut::<StageTheaterController>();
        controller
            .load_act(act)
            .map_err(|err| VerticalSliceError::Stage3dTheater(err.to_string()))?;
        controller.play();
    }

    // Tick 1: spawns cast and plays beat 0 (narrator).
    stage_app.update();
    let actors_beat0: Vec<StageActorRig> = stage_app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(stage_app.world())
        .cloned()
        .collect();
    let actor_count = actors_beat0.len();
    let narrator_rig = actors_beat0
        .iter()
        .find(|rig| rig.actor_id == "narrator")
        .ok_or_else(|| VerticalSliceError::Stage3dTheater("narrator rig missing".to_owned()))?;
    if narrator_rig.speaking_state != SpeakingState::Speaking
        || narrator_rig.vrm_pose != expected_narrator_pose
    {
        return Err(VerticalSliceError::Stage3dTheater(
            "narrator rig state or VRM pose mismatch on beat 0".to_owned(),
        ));
    }
    let narrator_pose_happy = narrator_rig.vrm_pose.happy;

    // Tick 2: plays beat 1 (stelle).
    stage_app.update();
    let actors_beat1: Vec<StageActorRig> = stage_app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(stage_app.world())
        .cloned()
        .collect();
    let stelle_rig = actors_beat1
        .iter()
        .find(|rig| rig.actor_id == "stelle")
        .ok_or_else(|| VerticalSliceError::Stage3dTheater("stelle rig missing".to_owned()))?;
    if stelle_rig.speaking_state != SpeakingState::Speaking
        || stelle_rig.vrm_pose != expected_stelle_pose
    {
        return Err(VerticalSliceError::Stage3dTheater(
            "stelle rig state or VRM pose mismatch on beat 1".to_owned(),
        ));
    }
    let stelle_pose_happy = stelle_rig.vrm_pose.happy;
    let camera_shot = stage_app.world().resource::<StageCameraRig>().active_shot;
    if camera_shot != CameraShot::CloseupDialogue {
        return Err(VerticalSliceError::Stage3dTheater(format!(
            "expected CloseupDialogue shot on beat 1, got {camera_shot:?}"
        )));
    }

    // Tick 3: completes playback.
    stage_app.update();
    let controller = stage_app.world().resource::<StageTheaterController>();
    let playback_completed = controller.playback == StagePlaybackMode::Completed;
    let emitted_voice_cue_ids: Vec<String> = controller
        .emitted_voice_requests
        .iter()
        .map(|req| req.audio_cue_id.clone())
        .collect();
    if !playback_completed || emitted_voice_cue_ids.len() != 2 {
        return Err(VerticalSliceError::Stage3dTheater(format!(
            "expected completed playback with 2 Voicebox cues, got completed={playback_completed}, cues={emitted_voice_cue_ids:?}"
        )));
    }

    Ok(Stage3dTheaterReport {
        status: PillarStatus::Passed,
        volume_id,
        act_title,
        actor_count,
        beats_played: emitted_voice_cue_ids.len(),
        narrator_pose_happy,
        stelle_pose_happy,
        final_camera_shot: format!("{camera_shot:?}"),
        playback_completed,
        voicebox_endpoint_host: endpoint.host().to_owned(),
        emitted_voice_cue_ids,
    })
}

pub(super) fn run_pillar_5_dormant_clinic(
    shell_app: &mut bevy::prelude::App,
) -> Result<DormantClinicReport, VerticalSliceError> {
    dispatch_shell_command(shell_app, ShellCommand::InspectDormantClinicCartridge);

    let mode = *shell_app.world().resource::<State<GameModeState>>().get();
    if mode != GameModeState::DormantClinicCartridge {
        return Err(VerticalSliceError::DormantClinic(format!(
            "expected DormantClinicCartridge mode, got {mode:?}"
        )));
    }

    let summary = shell_app.world().resource::<ActiveModeSummary>().clone();
    if summary.status_note != DORMANT_CLINIC_STATUS_NOTE {
        return Err(VerticalSliceError::DormantClinic(
            "unexpected dormant clinic status note".to_owned(),
        ));
    }

    let shell_error_count = shell_app.world().resource::<ShellErrorLog>().0.len();
    if shell_error_count != 0 {
        return Err(VerticalSliceError::DormantClinic(format!(
            "shell logged {shell_error_count} error(s) during dormant clinic transition"
        )));
    }

    let mut query = shell_app
        .world_mut()
        .query_filtered::<&AccessibilityNode, With<ShellRootNode>>();
    let root_node = query
        .single(shell_app.world())
        .map_err(|err| VerticalSliceError::DormantClinic(err.to_string()))?;
    let role = root_node.0.role();
    let label = root_node
        .0
        .label()
        .ok_or_else(|| VerticalSliceError::DormantClinic("AccessKit label missing".to_owned()))?
        .to_owned();
    if role != Role::Region || label != GameModeState::DormantClinicCartridge.display_title() {
        return Err(VerticalSliceError::DormantClinic(format!(
            "unexpected AccessKit node: role={role:?}, label={label}"
        )));
    }

    Ok(DormantClinicReport {
        status: PillarStatus::Passed,
        mode,
        cartridge_state: "inactive_decoupled".to_owned(),
        accesskit_role: format!("{role:?}"),
        accesskit_label: label,
        shell_error_count,
    })
}

pub(super) fn run_pillar_6_universal_mtg_and_penacony()
-> Result<UniversalMtgPenaconyReport, VerticalSliceError> {
    // 1. Nested Shahrazad CR 727/730 subgame stack + max_depth guard.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut main_state = GameState::new_game(FormatRules::Commander, vec![p1, p2])
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    if let Some(player) = main_state.players.get_mut(&p1) {
        player.life = 39;
    }
    if let Some(player) = main_state.players.get_mut(&p2) {
        player.life = 25;
    }

    let mut outer_libs = BTreeMap::new();
    outer_libs.insert(p1, vec![ObjectId(101), ObjectId(102)]);
    outer_libs.insert(p2, vec![ObjectId(201)]);

    let cfg = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    let mut session = SubgameSession::new();
    session
        .enter_subgame(cfg.clone(), &main_state, outer_libs)
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    let outer_active = session.active_state().cloned().ok_or_else(|| {
        VerticalSliceError::UniversalMtgPenacony("outer subgame state missing".to_owned())
    })?;
    let mut inner_libs = BTreeMap::new();
    inner_libs.insert(p1, vec![ObjectId(301)]);
    session
        .enter_subgame(cfg.clone(), &outer_active, inner_libs)
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    let subgame_max_depth_reached = session.current_depth();
    if subgame_max_depth_reached != 2 {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "expected nested subgame depth 2, got {subgame_max_depth_reached}"
        )));
    }

    let depth3_err = session.enter_subgame(cfg, &outer_active, BTreeMap::new());
    let subgame_max_depth_guard_rejected = matches!(
        depth3_err,
        Err(SubgameError::MaxDepthExceeded {
            current_depth: 2,
            max_depth: 2
        })
    );
    if !subgame_max_depth_guard_rejected {
        return Err(VerticalSliceError::UniversalMtgPenacony(
            "expected depth 3 subgame to fail closed with MaxDepthExceeded".to_owned(),
        ));
    }

    let (restored_outer, inner_report) = session
        .resolve_current_subgame(&[p1])
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    if restored_outer.players.get(&p1).map(|p| p.life) != Some(10) {
        return Err(VerticalSliceError::UniversalMtgPenacony(
            "inner Shahrazad unwind did not halve p1 life 20 -> 10".to_owned(),
        ));
    }
    let (restored_main, outer_report) = session
        .resolve_current_subgame(&[p1, p2])
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    if restored_main.players.get(&p1).map(|p| p.life) != Some(19)
        || restored_main.players.get(&p2).map(|p| p.life) != Some(12)
        || session.current_depth() != 0
    {
        return Err(VerticalSliceError::UniversalMtgPenacony(
            "outer Shahrazad unwind life totals or depth mismatch".to_owned(),
        ));
    }
    let subgame_returned_library_cards =
        inner_report.returned_library_cards + outer_report.returned_library_cards;

    // 2. CR 613.8 Blood Moon + Urborg dependency resolution.
    let urborg_id = ObjectId(10);
    let urborg_base = BaseCharacteristics {
        object_id: urborg_id,
        name: "Urborg, Tomb of Yawgmoth".to_owned(),
        controller: p1,
        types: vec!["Legendary".to_owned(), "Land".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let layer_effects = vec![
        DependentEffect {
            id: 1,
            label: "Blood Moon".to_owned(),
            layer: Layer::Type,
            timestamp: 100,
            target: urborg_id,
            depends_on: Vec::new(),
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        },
        DependentEffect {
            id: 2,
            label: "Urborg (dependent on Blood Moon)".to_owned(),
            layer: Layer::Type,
            timestamp: 50,
            target: urborg_id,
            depends_on: vec![1],
            modification: EffectModification::RemoveType("Swamp".to_owned()),
        },
    ];
    let layer_report = evaluate_with_dependencies(urborg_base, &layer_effects);
    let layer_dependency_order_verified = layer_report.detected_cycles.is_empty()
        && layer_report.trace.len() == 2
        && layer_report.trace[0].effect_id == 1
        && layer_report.trace[1].effect_id == 2
        && layer_report.trace[1].order_reason == OrderReason::DependencyEdge
        && layer_report
            .characteristics
            .types
            .contains(&"Mountain".to_owned())
        && !layer_report
            .characteristics
            .types
            .contains(&"Swamp".to_owned());
    if !layer_dependency_order_verified {
        return Err(VerticalSliceError::UniversalMtgPenacony(
            "CR 613.8 Blood Moon / Urborg dependency ordering failed".to_owned(),
        ));
    }

    // 3. Oracle compiler over 26 wild showcase cards (average coverage >= 80.0%).
    let showcase = wild_showcase_catalog();
    let showcase_card_count = showcase.len();
    if showcase_card_count != 26 {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "expected 26 wild showcase cards, got {showcase_card_count}"
        )));
    }
    let coverage_sum: f32 = showcase.iter().map(|card| card.metrics.coverage_pct).sum();
    let showcase_avg_coverage_pct = coverage_sum / showcase_card_count as f32;
    if !showcase_avg_coverage_pct.is_finite() || showcase_avg_coverage_pct < 80.0 {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "wild showcase avg coverage {showcase_avg_coverage_pct:.2}% below 80.0%"
        )));
    }

    // 4. All 20 executable Judge Scenarios (skip full 120-game soak to keep debug runtime < 2s).
    let judge_report = run_all_judge_scenarios();
    let judge_scenarios_total = judge_report.scenario_results.len();
    let judge_scenarios_passed = judge_report
        .scenario_results
        .iter()
        .filter(|res| res.passed)
        .count();
    if !judge_report.all_passed || judge_scenarios_total != 20 || judge_scenarios_passed != 20 {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "judge scenarios failed: {judge_scenarios_passed}/{judge_scenarios_total}"
        )));
    }

    // 5. Full HSR planar catalogs (356 cards: 246 PEN + 30 PE2 + 20 XLU + 20 AMP + 20 HSS + 20 JVI) + Penacony Draft.
    let all_records = all_hsr_card_records();
    let total_hsr_card_records = all_records.len();
    let exp_stats = planar_expansion_stats();
    if total_hsr_card_records != ALL_HSR_RECORDS_SIZE
        || exp_stats.penacony_set1_cards != PENACONY_SET_SIZE
        || exp_stats.penacony_set2_cards != PENACONY_SET2_SIZE
        || exp_stats.xianzhou_luofu_cards != XIANZHOU_LUOFU_SET_SIZE
        || exp_stats.amphoreus_cards != AMPHOREUS_SET_SIZE
    {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "planar catalog count mismatch: total={total_hsr_card_records}, pen={}, pe2={}, xlu={}, amp={}",
            exp_stats.penacony_set1_cards,
            exp_stats.penacony_set2_cards,
            exp_stats.xianzhou_luofu_cards,
            exp_stats.amphoreus_cards
        )));
    }

    let draft = simulate_penacony_draft(VERTICAL_SLICE_RUN_SEED)
        .map_err(|err| VerticalSliceError::UniversalMtgPenacony(err.to_string()))?;
    let draft_seat_count = draft.seats.len();
    let draft_legal_decks_count = draft
        .seats
        .iter()
        .filter(|seat| seat.is_legal_commander_deck)
        .count();
    if draft.total_drafted_cards != 240
        || draft_seat_count != 4
        || draft_legal_decks_count != draft_seat_count
    {
        return Err(VerticalSliceError::UniversalMtgPenacony(format!(
            "penacony draft invariant mismatch: drafted={}, legal={draft_legal_decks_count}/{draft_seat_count}",
            draft.total_drafted_cards
        )));
    }

    Ok(UniversalMtgPenaconyReport {
        status: PillarStatus::Passed,
        passed: true,
        subgame_max_depth_reached,
        subgame_max_depth_guard_rejected,
        subgame_returned_library_cards,
        layer_dependency_order_verified,
        layer_dependency_trace_len: layer_report.trace.len(),
        showcase_card_count,
        showcase_avg_coverage_pct,
        judge_scenarios_passed,
        judge_scenarios_total,
        judge_corpus_hash: judge_report.corpus_hash,
        total_hsr_card_records,
        penacony_set1_count: exp_stats.penacony_set1_cards,
        penacony_set2_count: exp_stats.penacony_set2_cards,
        xianzhou_luofu_count: exp_stats.xianzhou_luofu_cards,
        amphoreus_count: exp_stats.amphoreus_cards,
        draft_seed: draft.seed,
        draft_total_drafted_cards: draft.total_drafted_cards,
        draft_legal_decks_count,
        draft_seat_count,
        draft_hash: draft.draft_hash,
    })
}

pub(super) fn run_pillar_7_pathtrace_rig_and_studio()
-> Result<PathTraceRigStudioReport, VerticalSliceError> {
    // 1. Path-tracing tier selection, BVH ray hit, energy-conserving hosiery bounce, and 120 Hz budget.
    let desktop_caps = HardwareCapabilities {
        api: GraphicsApiKind::VulkanRayQuery,
        vram_mb: 12_288,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::Full,
        max_ray_depth: 4,
        supports_frame_gen: FrameGenSupport::HardwareAssisted,
        features: RtFeatureFlags::RAY_QUERY
            .union(RtFeatureFlags::RT_PIPELINE)
            .union(RtFeatureFlags::COOPERATIVE_MATRIX)
            .union(RtFeatureFlags::FRAME_GEN),
    };
    let desktop_plan = select_render_tier(&desktop_caps);
    if !matches!(
        desktop_plan.tier,
        RenderTier::Tier1DesktopPathTrace | RenderTier::Tier3NeuralAssisted
    ) {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "expected desktop RT tier, got {:?}",
            desktop_plan.tier
        )));
    }

    let mobile_caps = HardwareCapabilities {
        api: GraphicsApiKind::WebGpuCompute,
        vram_mb: 2_048,
        rt_cores_tier: CapabilityLevel::None,
        tensor_ml_tier: CapabilityLevel::None,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 1,
        supports_frame_gen: FrameGenSupport::Unavailable,
        features: RtFeatureFlags::NONE,
    };
    let mobile_plan = select_render_tier(&mobile_caps);
    if mobile_plan.tier != RenderTier::Tier4MobileWebGpu {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "expected mobile WebGPU fallback Tier4MobileWebGpu, got {:?}",
            mobile_plan.tier
        )));
    }

    let bvh = BvhTree::build(vec![
        Triangle::new(
            PtVec3::new(-1.0, -1.0, 2.0),
            PtVec3::new(1.0, -1.0, 2.0),
            PtVec3::new(1.0, 1.0, 2.0),
            1,
        ),
        Triangle::new(
            PtVec3::new(-1.0, -1.0, 2.0),
            PtVec3::new(1.0, 1.0, 2.0),
            PtVec3::new(-1.0, 1.0, 2.0),
            1,
        ),
    ]);
    let ray = Ray::new(
        PtVec3::new(0.0, 0.0, 0.0),
        PtVec3::new(0.0, 0.0, 1.0),
        0.01,
        10.0,
    );
    let hit = bvh.intersect_ray(&ray).ok_or_else(|| {
        VerticalSliceError::PathTraceRigStudio("BVH ray query missed target quad".to_owned())
    })?;
    if !hit.t.is_finite() || (hit.t - 2.0).abs() > 1e-4 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "unexpected BVH ray hit distance: {}",
            hit.t
        )));
    }

    let hosiery = HosieryPreset::Denier15SheerSilk.optical_params();
    let bounce = evaluate_hosiery_ray_bounce(&hosiery, 1.15, 1.08, 0.72, [0.35, 0.65])
        .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    let hosiery_energy_conserved = bounce.energy_sum.is_finite() && bounce.energy_sum <= 1.0 + 1e-5;
    if !hosiery_energy_conserved {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "hosiery bounce violated energy conservation: {}",
            bounce.energy_sum
        )));
    }

    let timing = FrameTimingSample {
        total_ms: 7.4,
        bvh_build_ms: 0.7,
        pathtrace_ms: 4.1,
        upscale_ms: 1.6,
        ui_ms: 0.8,
    };
    let vram = VramArenaUsage {
        geometry_mb: 128,
        radiance_cache_mb: 32,
        upscaler_mb: 96,
        textures_mb: 256,
    };
    let budget = audit_frame_budget(TargetProfile::Desktop120Hz, &timing, &vram);
    if !budget.passed {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "Desktop120Hz budget audit failed: {:?}",
            budget.violations
        )));
    }

    // 2. 19-bone humanoid retargeting (1.80m -> 1.52m) + 8 cloth-collider capsules.
    let source_scale = 1.80_f32;
    let target_scale = 1.52_f32;
    let source_skel = HumanoidSkeleton::standard_vrm_skeleton(source_scale);
    let target_skel = HumanoidSkeleton::standard_vrm_skeleton(target_scale);
    let rig_bone_count = target_skel.bones.len();
    if source_skel.bones.len() != 19 || rig_bone_count != 19 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "expected 19-bone VRM skeletons, got src={}, tgt={rig_bone_count}",
            source_skel.bones.len()
        )));
    }
    let clip = build_stage3d_beat_clip("wave");
    let retargeted = retarget_clip(
        &source_skel,
        &target_skel,
        &clip,
        &RetargetConfig {
            extract_root_motion: true,
            clamp_floor_y: true,
        },
    )
    .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    if !retargeted.max_quat_norm_err.is_finite() || retargeted.max_quat_norm_err >= 1e-4 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "retarget max_quat_norm_err {} exceeded 1e-4",
            retargeted.max_quat_norm_err
        )));
    }

    let world_poses = target_skel
        .compute_world_poses(&BTreeMap::new())
        .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    let sim_capsules: Vec<BodyCapsule> =
        extract_cloth_collider_capsules(&target_skel, &world_poses)
            .into_iter()
            .map(|capsule| capsule.to_sim_capsule())
            .collect();
    if sim_capsules.len() != 8 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "expected 8 exported cloth-collider capsules, got {}",
            sim_capsules.len()
        )));
    }
    for (idx, capsule) in sim_capsules.iter().enumerate() {
        capsule.validate().map_err(|err| {
            VerticalSliceError::PathTraceRigStudio(format!(
                "exported cloth capsule {idx} invalid: {err}"
            ))
        })?;
    }

    // 3. Scene Studio snapped Translate gizmo -> apply_edit -> undo digest -> inspector -> hot reload.
    let mut doc = EfSceneDoc::new("vs-stage-01", "Vertical Slice Stage");
    let root = SceneNode::new("stage_root", "Stage Root", NodeKind::StageRoot);
    let mut actor = SceneNode::new("actor_stelle", "Stelle", NodeKind::CharacterActor);
    actor.parent_id = Some("stage_root".to_owned());
    actor.asset_ref = Some("characters/stelle.vrm".to_owned());
    doc.nodes.push(root);
    doc.nodes.push(actor);

    let scene_digest_before_edit = compute_scene_digest(&doc);
    let mut history = SceneHistoryStack::default();
    let drag = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "actor_stelle".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta: 1.37,
            snap: SnapSettings {
                translate_step: 0.25,
                mode: SnapMode::Grid,
                ..SnapSettings::default()
            },
        },
    )
    .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    if (drag.after.translation[0] - 1.25).abs() > 1e-5 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "expected snapped X translation 1.25, got {}",
            drag.after.translation[0]
        )));
    }

    let apply_outcome = apply_edit(&mut doc, &mut history, drag.command)
        .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    let scene_digest_after_edit = apply_outcome.digest_after;
    if scene_digest_after_edit == scene_digest_before_edit {
        return Err(VerticalSliceError::PathTraceRigStudio(
            "apply_edit did not change scene digest".to_owned(),
        ));
    }

    let inspector = inspect_scene_hierarchy(&doc, Some("actor_stelle"));
    let inspector_valid = inspector.validation.is_valid() && inspector.selected.is_some();
    if !inspector_valid || inspector.node_count != 2 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "scene inspector check failed: valid={inspector_valid}, nodes={}",
            inspector.node_count
        )));
    }

    let undo_outcome = undo(&mut doc, &mut history)
        .map_err(|err| VerticalSliceError::PathTraceRigStudio(err.to_string()))?;
    let scene_digest_after_undo = undo_outcome.digest_after;
    let undo_restored_digest = scene_digest_after_undo == scene_digest_before_edit;
    if !undo_restored_digest {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "undo digest mismatch: before={scene_digest_before_edit:#x}, after_undo={scene_digest_after_undo:#x}"
        )));
    }

    let mut tracker = HotReloadTracker::new();
    let v1_events = reconcile_asset_snapshots(
        &mut tracker,
        &doc,
        &[AssetFileSnapshot {
            logical_path: "characters/stelle.vrm".to_owned(),
            content_hash_fnv1a: 0x1111_2222_3333_4444,
            size_bytes: 4096,
        }],
    );
    let hot_reload_added_events = v1_events
        .iter()
        .filter(|evt| {
            evt.kind == HotReloadEventKind::Added
                && evt.affected_node_ids == vec!["actor_stelle".to_owned()]
        })
        .count();

    let v2_events = reconcile_asset_snapshots(
        &mut tracker,
        &doc,
        &[AssetFileSnapshot {
            logical_path: "characters/stelle.vrm".to_owned(),
            content_hash_fnv1a: 0x5555_6666_7777_8888,
            size_bytes: 4224,
        }],
    );
    let hot_reload_modified_events = v2_events
        .iter()
        .filter(|evt| {
            evt.kind == HotReloadEventKind::Modified
                && evt.affected_node_ids == vec!["actor_stelle".to_owned()]
        })
        .count();
    if hot_reload_added_events != 1 || hot_reload_modified_events != 1 {
        return Err(VerticalSliceError::PathTraceRigStudio(format!(
            "hot-reload reconciliation mismatch: added={hot_reload_added_events}, modified={hot_reload_modified_events}"
        )));
    }

    let digest_input = format!(
        "{:?}|{:?}|{}|{:.6}|{}|{}|{}|{}",
        desktop_plan.tier,
        mobile_plan.tier,
        bvh.triangle_count(),
        bounce.energy_sum,
        rig_bone_count,
        sim_capsules.len(),
        scene_digest_before_edit,
        scene_digest_after_edit
    );
    let pillar_digest = fnv1a_64(digest_input.as_bytes());

    Ok(PathTraceRigStudioReport {
        status: PillarStatus::Passed,
        passed: true,
        pathtrace: PathTraceAudit {
            desktop_render_tier: format!("{:?}", desktop_plan.tier),
            mobile_render_tier: format!("{:?}", mobile_plan.tier),
            bvh_triangle_count: bvh.triangle_count(),
            bvh_ray_hit: true,
            hosiery_energy_sum: bounce.energy_sum,
            hosiery_energy_conserved,
            desktop_120hz_budget_passed: budget.passed,
            desktop_120hz_observed_ms: budget.observed_frame_ms,
        },
        rig_retarget: RigRetargetAudit {
            source_scale,
            target_scale,
            bone_count: rig_bone_count,
            hip_scale_ratio: retargeted.hip_scale_ratio,
            max_quat_norm_err: retargeted.max_quat_norm_err,
            exported_cloth_capsule_count: sim_capsules.len(),
        },
        scene_studio: SceneStudioAudit {
            scene_digest_before_edit,
            scene_digest_after_edit,
            scene_digest_after_undo,
            undo_restored_digest,
            inspector_node_count: inspector.node_count,
            inspector_valid,
            hot_reload_added_events,
            hot_reload_modified_events,
        },
        pillar_digest,
    })
}

pub(super) struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Result<Self, VerticalSliceError> {
        let id = PILLAR8_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-game-app-p8-{label}-{pid}-{id}"));
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|err| {
                VerticalSliceError::CampaignAndProductionOps(format!(
                    "failed to clear stale temp dir `{label}`: {err}"
                ))
            })?;
        }
        fs::create_dir_all(&path).map_err(|err| {
            VerticalSliceError::CampaignAndProductionOps(format!(
                "failed to create temp dir `{label}`: {err}"
            ))
        })?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) fn is_shell_safe_arg(arg: &str) -> bool {
    !arg.chars().any(|ch| {
        matches!(
            ch,
            ';' | '|' | '&' | '$' | '`' | '>' | '<' | '\n' | '\r' | '\0'
        )
    })
}

pub(super) fn run_pillar_8_campaign_meta_and_production_ops()
-> Result<CampaignAndProductionOpsReport, VerticalSliceError> {
    // 1. Meta-campaign DAG (6 worlds, 23 volumes, 51 Stage3D act slots), spoiler firewall,
    //    Parlor Car dormant clinic decoupling, HSS prologue advancement, and save round-trip.
    let chapters = canonical_campaign_chapters();
    let world_set: BTreeSet<WorldArc> = chapters.iter().map(|node| node.world).collect();
    let volume_set: BTreeSet<u8> = chapters.iter().map(|node| node.volume_number).collect();
    let stage3d_act_slot_count: usize = chapters
        .iter()
        .map(|node| node.stage3d_act_slot_ids.len())
        .sum();
    if world_set.len() != WorldArc::ALL.len()
        || volume_set.len() != CANONICAL_VOLUME_COUNT
        || stage3d_act_slot_count != CANONICAL_ACT_SLOT_COUNT
    {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "campaign DAG mismatch: worlds={}, volumes={}, acts={stage3d_act_slot_count}",
            world_set.len(),
            volume_set.len()
        )));
    }

    verify_campaign_spoiler_firewall(&chapters)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;

    let mut campaign_state = CampaignState::default();
    let initial_hub = build_parlor_car_hub(&campaign_state);
    let initial_clinic = find_station(&initial_hub, ParlorCarStation::DormantClinicCartridgeSlot)
        .ok_or_else(|| {
        VerticalSliceError::CampaignAndProductionOps(
            "missing DormantClinicCartridgeSlot in Parlor Car hub".to_owned(),
        )
    })?;
    if initial_clinic.access != StationAccess::DormantDecoupled {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "expected DormantDecoupled clinic slot, got {:?}",
            initial_clinic.access
        )));
    }

    let prologue_outcome = advance_chapter(&mut campaign_state, "hss-n0-1-awakening")
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let destruction_aspect_unlocked = campaign_state
        .unlocked_aspects
        .contains(&TrailblazerAspect::Destruction);
    if !destruction_aspect_unlocked || prologue_outcome.stage3d_acts_added != 1 {
        return Err(VerticalSliceError::CampaignAndProductionOps(
            "HSS prologue advancement did not verify Destruction aspect and act slot".to_owned(),
        ));
    }

    let curio_outcome = advance_chapter(&mut campaign_state, "nc1-curio-vault")
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    if curio_outcome.world_completed != Some(WorldArc::HertaSpaceStation)
        || campaign_state.current_world != WorldArc::JariloVI
    {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "expected HSS completion advancing to Jarilo-VI, got completed={:?}, current={:?}",
            curio_outcome.world_completed, campaign_state.current_world
        )));
    }

    let post_hub = build_parlor_car_hub(&campaign_state);
    let post_clinic = find_station(&post_hub, ParlorCarStation::DormantClinicCartridgeSlot)
        .ok_or_else(|| {
            VerticalSliceError::CampaignAndProductionOps(
                "missing DormantClinicCartridgeSlot after progression".to_owned(),
            )
        })?;
    if post_clinic.access != StationAccess::DormantDecoupled {
        return Err(VerticalSliceError::CampaignAndProductionOps(
            "DormantClinicCartridgeSlot changed state after campaign progression".to_owned(),
        ));
    }

    let saved_json = save_campaign_json(&campaign_state)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let reloaded_state = load_and_verify_campaign_json(&saved_json)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let save_round_trip_verified = reloaded_state == campaign_state;
    if !save_round_trip_verified {
        return Err(VerticalSliceError::CampaignAndProductionOps(
            "campaign save JSON round-trip mismatch".to_owned(),
        ));
    }

    // 2. Sample production asset baking into a clean temp dir.
    let bake_temp = TempDirGuard::new("bake")?;
    let bake_cfg = AssetBakeConfig {
        art_width: 64,
        art_height: 90,
        scope: BakeScope::Sample,
        ..AssetBakeConfig::default()
    };
    let bake_report =
        bake_set_production_assets(PlanarSetId::PenaconySet2, bake_temp.path(), &bake_cfg)
            .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    if !bake_report.passed
        || bake_report.vrm_glbs_validated < 1
        || bake_report.key_art_pngs < 1
        || bake_report.total_bytes == 0
    {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "asset bake invariant failed: passed={}, vrm={}, pngs={}, bytes={}",
            bake_report.passed,
            bake_report.vrm_glbs_validated,
            bake_report.key_art_pngs,
            bake_report.total_bytes
        )));
    }

    // 3. Bulk MTGJSON archetype compilation + 100-card chunked campaign & coverage ratchet.
    let archetype_json = archetype_100_atomic_json();
    let archetype_cards = ingest_atomic_cards_json(&archetype_json)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let archetype_cards_parsed = archetype_cards.len();
    if archetype_cards_parsed != 100 {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "expected 100 parsed archetype AtomicCards, got {archetype_cards_parsed}"
        )));
    }

    // `ef-mtg-importer` is not a direct dependency of `ef-game-app`, so execute the
    // chunked bulk ratchet over `ef-mtg-bulk::generate_synthetic_scale_corpus(100)`.
    let bulk_corpus = generate_synthetic_scale_corpus(100);
    let bulk_cfg = BulkImportConfig {
        batch_size: 25,
        lane_count: 4,
        cr_rules_enabled: false,
    };
    let bulk_baseline = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: 40.0,
        min_auto_synthesis_pct: 35.0,
        max_manual_swarm_pct: 55.0,
    };
    let bulk_report = run_bulk_atomic_campaign(&bulk_corpus, &bulk_cfg, &bulk_baseline, None);
    let bulk_manual_pct = manual_swarm_pct(&bulk_report);
    if !bulk_report.ratchet_passed || bulk_report.total_cards != 100 {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "bulk ratchet failed: passed={}, total={}, violations={:?}",
            bulk_report.ratchet_passed, bulk_report.total_cards, bulk_report.ratchet_violations
        )));
    }
    enforce_ratchet(&bulk_report)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;

    // 4. Git-LFS promotion audit against root `.gitattributes`, CDN pack-index diff,
    //    and pure argv-only `git` upload plan verification.
    let stage_temp = TempDirGuard::new("lfs-stage")?;
    let set_slug = "pe2_sample";
    let promote_cfg = PromoteConfig {
        source_dir: bake_temp.path().to_path_buf(),
        stage_root: stage_temp.path().to_path_buf(),
        set_slug: set_slug.to_owned(),
        virtual_prefix: format!("assets/generated_cards/{set_slug}"),
        max_non_lfs_bytes: MAX_NON_LFS_BYTES,
    };
    let promotion = promote_dist_to_lfs_stage(&promote_cfg, REPO_GITATTRIBUTES)
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    if !promotion.passed || promotion.lfs_tracked_files == 0 {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "LFS promotion failed: passed={}, lfs_files={}",
            promotion.passed, promotion.lfs_tracked_files
        )));
    }

    let empty_index = CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: set_slug.to_owned(),
        entries: Vec::new(),
        total_bytes: 0,
        total_lfs_bytes: 0,
        index_hash: 0,
    };
    let pack_index = build_cdn_pack_index(&promotion.audit_report, set_slug);
    let delta = diff_pack_indices(&empty_index, &pack_index);
    let upload_plan = build_lfs_upload_plan(&delta, set_slug, "origin", "main")
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;

    let noop_delta = diff_pack_indices(&pack_index, &pack_index);
    let noop_plan = build_lfs_upload_plan(&noop_delta, set_slug, "origin", "main")
        .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let argv_only_git_verified = !upload_plan.steps.is_empty()
        && upload_plan
            .steps
            .iter()
            .chain(noop_plan.steps.iter())
            .all(|step| {
                step.program == "git" && step.args.iter().all(|arg| is_shell_safe_arg(arg))
            });
    if !argv_only_git_verified || !noop_plan.dry_run_only {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "LFS upload plan verification failed: argv_only={argv_only_git_verified}, noop_dry_run={}",
            noop_plan.dry_run_only
        )));
    }

    // 5. 16x16 SoftwareReference GPU golden baseline capture and clean verification.
    let golden_temp = TempDirGuard::new("gpu-golden")?;
    let golden_resolution = 16_u32;
    let golden_backend = GpuBackendTarget::SoftwareReference;
    let golden_manifest =
        capture_golden_baseline(golden_temp.path(), golden_resolution, &[golden_backend])
            .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    let golden_report = verify_against_goldens(
        golden_temp.path(),
        golden_resolution,
        0.0,
        REPO_GITATTRIBUTES,
    )
    .map_err(|err| VerticalSliceError::CampaignAndProductionOps(err.to_string()))?;
    if !golden_report.passed
        || !golden_report.lfs_audit_passed
        || golden_report.captured_count != golden_manifest.entries.len()
    {
        return Err(VerticalSliceError::CampaignAndProductionOps(format!(
            "GPU golden verification failed: passed={}, lfs_audit={}, count={}",
            golden_report.passed, golden_report.lfs_audit_passed, golden_report.captured_count
        )));
    }

    // Clean up all temporary directories explicitly before returning and confirm removal.
    let bake_path = bake_temp.path().to_path_buf();
    let stage_path = stage_temp.path().to_path_buf();
    let golden_path = golden_temp.path().to_path_buf();
    drop(bake_temp);
    drop(stage_temp);
    drop(golden_temp);
    let temp_dirs_cleaned = !bake_path.exists() && !stage_path.exists() && !golden_path.exists();
    if !temp_dirs_cleaned {
        return Err(VerticalSliceError::CampaignAndProductionOps(
            "one or more Pillar 8 temp directories remained after cleanup".to_owned(),
        ));
    }

    let digest_input = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        world_set.len(),
        volume_set.len(),
        stage3d_act_slot_count,
        bake_report.bake_hash,
        bulk_report.campaign_hash,
        pack_index.index_hash,
        golden_manifest.manifest_hash,
        golden_report.report_hash
    );
    let pillar_digest = fnv1a_64(digest_input.as_bytes());

    Ok(CampaignAndProductionOpsReport {
        status: PillarStatus::Passed,
        passed: true,
        campaign_meta: CampaignMetaAudit {
            world_count: world_set.len(),
            volume_count: volume_set.len(),
            stage3d_act_slot_count,
            spoiler_firewall_passed: true,
            dormant_clinic_slot_access: "dormant_decoupled".to_owned(),
            destruction_aspect_unlocked,
            advanced_current_world: campaign_state.current_world.display_name().to_owned(),
            unlocked_stage3d_acts: campaign_state.total_stage3d_acts_unlocked,
            save_round_trip_verified,
        },
        asset_bake: AssetBakeAudit {
            set_code: bake_report.set_code,
            cards_baked: bake_report.cards_baked,
            key_art_pngs: bake_report.key_art_pngs,
            vrm_glbs_validated: bake_report.vrm_glbs_validated,
            voicebox_cues: bake_report.voicebox_cues,
            hosiery_sidecars: bake_report.hosiery_sidecars,
            total_bytes: bake_report.total_bytes,
            bake_hash: bake_report.bake_hash,
            passed: bake_report.passed,
        },
        mtg_bulk: MtgBulkAudit {
            archetype_cards_parsed,
            total_cards: bulk_report.total_cards,
            batches_processed: bulk_report.batches_processed,
            auto_complete_count: bulk_report.auto_complete_count,
            partial_assist_count: bulk_report.partial_assist_count,
            manual_swarm_count: bulk_report.manual_swarm_count,
            avg_ir_coverage_pct: bulk_report.avg_ir_coverage_pct,
            auto_synthesis_pct: bulk_report.auto_synthesis_pct,
            manual_swarm_pct: bulk_manual_pct,
            ratchet_passed: bulk_report.ratchet_passed,
            campaign_hash: bulk_report.campaign_hash,
        },
        lfs_publish: LfsPublishAudit {
            set_slug: set_slug.to_owned(),
            files_copied: promotion.files_copied,
            lfs_tracked_files: promotion.lfs_tracked_files,
            plain_text_files: promotion.plain_text_files,
            added_oids_count: delta.added_oids.len(),
            bytes_to_upload: delta.bytes_to_upload,
            pack_index_hash: pack_index.index_hash,
            upload_step_count: upload_plan.steps.len(),
            noop_dry_run_only: noop_plan.dry_run_only,
            argv_only_git_verified,
        },
        gpu_golden: GpuGoldenAudit {
            backend: golden_backend.display_name().to_owned(),
            resolution: golden_resolution,
            captured_count: golden_report.captured_count,
            manifest_hash: golden_manifest.manifest_hash,
            report_hash: golden_report.report_hash,
            lfs_audit_passed: golden_report.lfs_audit_passed,
            passed: golden_report.passed,
        },
        temp_dirs_cleaned,
        pillar_digest,
    })
}

pub(super) fn pillar9_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        CatalogCardEntry {
            id: CardDefId::new("cmd-guide"),
            name: "Astral Guide".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White),
            colors: ColorIdentity::from_color(Color::White),
            mana_value: 3,
            color_pips: BTreeMap::from([(Color::White, 1)]),
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature \u{2014} Guide".to_owned(),
            oracle_text: "Guide the table.".to_owned(),
            path_tag: Some("Harmony".to_owned()),
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
        CatalogCardEntry {
            id: CardDefId::new("mountain"),
            name: "Mountain".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("2".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Mountain".to_owned(),
            oracle_text: "Add R.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("plains"),
            name: "Plains".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("3".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Plains".to_owned(),
            oracle_text: "Add W.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
    ])
}
