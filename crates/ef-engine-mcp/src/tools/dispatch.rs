use super::*;

/// Strictly dispatches one of the 164 typed tools with JSON arguments.
pub fn call_tool(name: &str, args: Value) -> Result<Value, EngineMcpError> {
    let map = match args {
        Value::Null => serde_json::Map::new(),
        Value::Object(m) => m,
        _ => {
            return Err(EngineMcpError::InvalidParams(
                "tool arguments must be a JSON object".to_owned(),
            ));
        }
    };

    match name {
        "lookup_cr_rule" => handle_lookup_cr_rule(&map),
        "inspect_game_state" => handle_inspect_game_state(&map),
        "step_simulation" => handle_step_simulation(&map),
        "explain_layers" => handle_explain_layers(&map),
        "run_subgame_test" => handle_run_subgame_test(&map),
        "run_corpus_suite" => handle_run_corpus_suite(&map),
        "profile_engine_perf" => handle_profile_engine_perf(&map),
        "verify_ci_gate" => handle_verify_ci_gate(&map),
        "validate_asset_manifest" => handle_validate_asset_manifest(&map),
        "inspect_scene" => handle_inspect_scene(&map),
        "apply_scene_edit" => handle_apply_scene_edit(&map),
        "validate_script_graph" => handle_validate_script_graph(&map),
        "inspect_hsr_set" => handle_inspect_hsr_set(&map),
        "generate_card_assets" => handle_generate_card_assets(&map),
        "import_mtg_set" => handle_import_mtg_set(&map),
        "plan_swarm_rule_worklist" => handle_plan_swarm_rule_worklist(&map),
        "audit_lfs_assets" => handle_audit_lfs_assets(&map),
        "select_render_tier" => handle_select_render_tier(&map),
        "retarget_humanoid_clip" => handle_retarget_humanoid_clip(&map),
        "apply_gizmo_edit" => handle_apply_gizmo_edit(&map),
        "run_render_diff_suite" => handle_run_render_diff_suite(&map),
        "run_gameplay_diff_suite" => handle_run_gameplay_diff_suite(&map),
        "run_gui_diff_suite" => handle_run_gui_diff_suite(&map),
        "compare_render_frames" => handle_compare_render_frames(&map),
        "inspect_campaign_state" => handle_inspect_campaign_state(&map),
        "bake_production_assets" => handle_bake_production_assets(&map),
        "run_bulk_mtg_campaign" => handle_run_bulk_mtg_campaign(&map),
        "plan_lfs_publish" => handle_plan_lfs_publish(&map),
        "ratchet_gpu_goldens" => handle_ratchet_gpu_goldens(&map),
        "run_tournament_scenarios" => handle_run_tournament_scenarios(&map),
        "run_multiplayer_corpus" => handle_run_multiplayer_corpus(&map),
        "evaluate_table_threats" => handle_evaluate_table_threats(&map),
        "run_swiss_tournament" => handle_run_swiss_tournament(&map),
        "parse_decklist_and_mulligan" => handle_parse_decklist_and_mulligan(&map),
        "render_arena_table_layout" => handle_render_arena_table_layout(&map),
        "step_interactive_match" => handle_step_interactive_match(&map),
        "check_arena_parity_matrix" => handle_check_arena_parity_matrix(&map),
        "step_bevy_table_3d_scene" => handle_step_bevy_table_3d_scene(&map),
        "verify_rules_mechanics_suite" => handle_verify_rules_mechanics_suite(&map),
        "simulate_commander_lobby_session" => handle_simulate_commander_lobby_session(&map),
        "run_story_tutorial_encounter" => handle_run_story_tutorial_encounter(&map),
        "step_audio_director" => handle_step_audio_director(&map),
        "resolve_voice_cast_cue" => handle_resolve_voice_cast_cue(&map),
        "compile_vfx_choreography" => handle_compile_vfx_choreography(&map),
        "audit_commercial_audio_gate" => handle_audit_commercial_audio_gate(&map),
        "simulate_roguelike_run" => handle_simulate_roguelike_run(&map),
        "simulate_pvpve_raccoon_betrayal" => handle_simulate_pvpve_raccoon_betrayal(&map),
        "evaluate_meta_progression" => handle_evaluate_meta_progression(&map),
        "verify_daily_challenge_seed" => handle_verify_daily_challenge_seed(&map),
        "compile_universal_card_batch" => handle_compile_universal_card_batch(&map),
        "plan_viewport_render_graph" => handle_plan_viewport_render_graph(&map),
        "run_extended_qa_soak" => handle_run_extended_qa_soak(&map),
        "check_release_readiness_scorecard" => handle_check_release_readiness_scorecard(&map),
        "build_wgpu_pass_descriptors" => handle_build_wgpu_pass_descriptors(&map),
        "run_multi_set_ingest_plan" => handle_run_multi_set_ingest_plan(&map),
        "simulate_spectator_broadcast" => handle_simulate_spectator_broadcast(&map),
        "check_g25_platform_readiness" => handle_check_g25_platform_readiness(&map),
        "run_live_client_loop" => handle_run_live_client_loop(&map),
        "run_stage3d_theater_player" => handle_run_stage3d_theater_player(&map),
        "run_commander_ai_playtest" => handle_run_commander_ai_playtest(&map),
        "check_g26_playable_vertical_readiness" => {
            handle_check_g26_playable_vertical_readiness(&map)
        }
        "audit_hsr_planar_expansion" => handle_audit_hsr_planar_expansion(&map),
        "run_net_session_sync" => handle_run_net_session_sync(&map),
        "run_arena_telemetry_hud" => handle_run_arena_telemetry_hud(&map),
        "check_g27_expansion_sync_hud_readiness" => {
            handle_check_g27_expansion_sync_hud_readiness(&map)
        }
        "verify_gpu_arena_lifecycle" => handle_verify_gpu_arena_lifecycle(&map),
        "run_formal_invariant_suite" => handle_run_formal_invariant_suite(&map),
        "run_loom_concurrency_audit" => handle_run_loom_concurrency_audit(&map),
        "check_proof_ratchet_summary" => handle_check_proof_ratchet_summary(&map),
        "check_g28_formal_verification_readiness" => {
            handle_check_g28_formal_verification_readiness(&map)
        }
        "validate_all_wgsl_shaders" => handle_validate_all_wgsl_shaders(&map),
        "inspect_bevy_render_graph" => handle_inspect_bevy_render_graph(&map),
        "run_offscreen_gpu_capture" => handle_run_offscreen_gpu_capture(&map),
        "check_g29_renderer_readiness" => handle_check_g29_renderer_readiness(&map),
        "evaluate_dvsm_view_synthesis" => handle_evaluate_dvsm_view_synthesis(&map),
        "build_diffusion_relight_manifest" => handle_build_diffusion_relight_manifest(&map),
        "audit_lss_and_coop_vec_brdf" => handle_audit_lss_and_coop_vec_brdf(&map),
        "check_g30_neural_frontier_readiness" => handle_check_g30_neural_frontier_readiness(&map),
        "build_meshlet_dag_and_lod_cut" => handle_build_meshlet_dag_and_lod_cut(&map),
        "audit_skinned_meshlet_pool" => handle_audit_skinned_meshlet_pool(&map),
        "plan_virtual_texture_streaming" => handle_plan_virtual_texture_streaming(&map),
        "check_g31_vgeom_streaming_readiness" => handle_check_g31_vgeom_streaming_readiness(&map),
        "evaluate_solari_lighting_policy" => handle_evaluate_solari_lighting_policy(&map),
        "audit_solari_dual_tlas_and_psr" => handle_audit_solari_dual_tlas_and_psr(&map),
        "plan_envmap_cdf_and_vrpt_clusters" => handle_plan_envmap_cdf_and_vrpt_clusters(&map),
        "check_g32_solari_lighting_readiness" => handle_check_g32_solari_lighting_readiness(&map),
        "verify_ecs_schedule_soundness" => handle_verify_ecs_schedule_soundness(&map),
        "simulate_gpu_ecs_swarm_soak" => handle_simulate_gpu_ecs_swarm_soak(&map),
        "audit_gpu_ecs_framestat_ring" => handle_audit_gpu_ecs_framestat_ring(&map),
        "check_g33_formal_ecs_swarms_readiness" => {
            handle_check_g33_formal_ecs_swarms_readiness(&map)
        }
        "audit_mtg_full_rules_parity" => handle_audit_mtg_full_rules_parity(&map),
        "run_playable_arena_vertical_slice" => handle_run_playable_arena_vertical_slice(&map),
        "audit_hsr_story_campaign_complete" => handle_audit_hsr_story_campaign_complete(&map),
        "check_g34_full_rules_and_campaign_readiness" => {
            handle_check_g34_full_rules_and_campaign_readiness(&map)
        }
        "run_playable_shell_showcase" => handle_run_playable_shell_showcase(&map),
        "verify_exact_replacement_dag" => handle_verify_exact_replacement_dag(&map),
        "audit_g35_formal_expansion" => handle_audit_g35_formal_expansion(&map),
        "check_g35_clap_shell_and_exact_dag_readiness" => {
            handle_check_g35_clap_shell_and_exact_dag_readiness(&map)
        }
        "run_interactive_duel_showcase" => handle_run_interactive_duel_showcase(&map),
        "run_live_window_bridge_showcase" => handle_run_live_window_bridge_showcase(&map),
        "audit_gpu_offscreen_6_scenes" => handle_audit_gpu_offscreen_6_scenes(&map),
        "check_g36_interactive_playable_and_gpu_compute_readiness" => {
            handle_check_g36_interactive_playable_and_gpu_compute_readiness(&map)
        }
        "run_net_transport_showcase" => handle_run_net_transport_showcase(&map),
        "run_audio_playback_bridge_showcase" => handle_run_audio_playback_bridge_showcase(&map),
        "audit_formal_ratchet_3" => handle_audit_formal_ratchet_3(&map),
        "check_g37_multiplayer_audio_fv3_readiness" => {
            handle_check_g37_multiplayer_audio_fv3_readiness(&map)
        }
        "run_28k_catalog_audit_showcase" => handle_run_28k_catalog_audit_showcase(&map),
        "run_release_packager_showcase" => handle_run_release_packager_showcase(&map),
        "run_desktop_wasm_runner_showcase" => handle_run_desktop_wasm_runner_showcase(&map),
        "check_g38_catalog_packaging_runner_readiness" => {
            handle_check_g38_catalog_packaging_runner_readiness(&map)
        }
        "run_live_ai_director_showcase" => handle_run_live_ai_director_showcase(&map),
        "run_draft_sealed_showcase" => handle_run_draft_sealed_showcase(&map),
        "run_ranked_season_ops_showcase" => handle_run_ranked_season_ops_showcase(&map),
        "check_g39_ai_draft_ranked_readiness" => handle_check_g39_ai_draft_ranked_readiness(&map),
        "run_gpu_cloth_hair_showcase" => handle_run_gpu_cloth_hair_showcase(&map),
        "run_studio_cli_bridge_showcase" => handle_run_studio_cli_bridge_showcase(&map),
        "check_g40_formal_ratchet_iv_summary" => handle_check_g40_formal_ratchet_iv_summary(&map),
        "check_g40_cloth_studio_fv4_readiness" => handle_check_g40_cloth_studio_fv4_readiness(&map),
        "run_deck_harvester_showcase" => handle_run_deck_harvester_showcase(&map),
        "run_xmage_log_oracle_showcase" => handle_run_xmage_log_oracle_showcase(&map),
        "run_full_card_commander_corpus_showcase" => {
            handle_run_full_card_commander_corpus_showcase(&map)
        }
        "check_g41_commander_corpus_readiness" => handle_check_g41_commander_corpus_readiness(&map),
        "run_multiplayer_pod_server_showcase" => handle_run_multiplayer_pod_server_showcase(&map),
        "run_spatial_audio_director_showcase" => handle_run_spatial_audio_director_showcase(&map),
        "run_replay_theater_showcase" => handle_run_replay_theater_showcase(&map),
        "check_g42_pod_audio_replay_readiness" => handle_check_g42_pod_audio_replay_readiness(&map),
        "run_gpu_pathtrace_tabletop_showcase" => handle_run_gpu_pathtrace_tabletop_showcase(&map),
        "run_upscaler_framegen_showcase" => handle_run_upscaler_framegen_showcase(&map),
        "run_vrm_summon_rig_showcase" => handle_run_vrm_summon_rig_showcase(&map),
        "check_g43_pathtrace_upscaler_vrm_readiness" => {
            handle_check_g43_pathtrace_upscaler_vrm_readiness(&map)
        }
        "run_oracle_rule_compiler_showcase" => handle_run_oracle_rule_compiler_showcase(&map),
        "run_commander_chaos_sim_showcase" => handle_run_commander_chaos_sim_showcase(&map),
        "check_g44_formal_ratchet_v_summary" => handle_check_g44_formal_ratchet_v_summary(&map),
        "check_g44_oracle_chaos_fv5_readiness" => handle_check_g44_oracle_chaos_fv5_readiness(&map),
        "run_tabletop_hud_ux_showcase" => handle_run_tabletop_hud_ux_showcase(&map),
        "run_tutorial_campaign_coach_showcase" => handle_run_tutorial_campaign_coach_showcase(&map),
        "run_corpus_ingestor_bridge_showcase" => handle_run_corpus_ingestor_bridge_showcase(&map),
        "check_g45_hud_coach_corpus_readiness" => handle_check_g45_hud_coach_corpus_readiness(&map),
        "run_hsrmd_stage_compiler_showcase" => handle_run_hsrmd_stage_compiler_showcase(&map),
        "run_audiobook_cast_export_showcase" => handle_run_audiobook_cast_export_showcase(&map),
        "run_inscryption_genre_bridge_showcase" => {
            handle_run_inscryption_genre_bridge_showcase(&map)
        }
        "check_g46_hsrmd_audiobook_genre_readiness" => {
            handle_check_g46_hsrmd_audiobook_genre_readiness(&map)
        }
        "run_holo_summon_director_showcase" => handle_run_holo_summon_director_showcase(&map),
        "run_gpu_holo_summon_showcase" => handle_run_gpu_holo_summon_showcase(&map),
        "run_board_clarity_governor_showcase" => handle_run_board_clarity_governor_showcase(&map),
        "check_g47_holo_summon_clarity_readiness" => {
            handle_check_g47_holo_summon_clarity_readiness(&map)
        }
        "run_recursive_subgame_showcase" => handle_run_recursive_subgame_showcase(&map),
        "run_layer_dependency_solver_showcase" => handle_run_layer_dependency_solver_showcase(&map),
        "run_commander_permutation_matrix_showcase" => {
            handle_run_commander_permutation_matrix_showcase(&map)
        }
        "check_g48_recursive_layers_permutations_readiness" => {
            handle_check_g48_recursive_layers_permutations_readiness(&map)
        }
        "run_divergent_universe_equations_showcase" => {
            handle_run_divergent_universe_equations_showcase(&map)
        }
        "run_currency_wars_market_showcase" => handle_run_currency_wars_market_showcase(&map),
        "run_raccoon_betrayal_director_showcase" => {
            handle_run_raccoon_betrayal_director_showcase(&map)
        }
        "check_g49_divergent_currency_raccoon_readiness" => {
            handle_check_g49_divergent_currency_raccoon_readiness(&map)
        }
        "run_formal_ratchet_vi_showcase" => handle_run_formal_ratchet_vi_showcase(&map),
        "run_diff_triad_harness_showcase" => handle_run_diff_triad_harness_showcase(&map),
        "run_live_release_gate_showcase" => handle_run_live_release_gate_showcase(&map),
        "check_g50_formal_triad_release_gate_readiness" => {
            handle_check_g50_formal_triad_release_gate_readiness(&map)
        }
        "decklist_import_report" => handle_decklist_import_report(&map),
        "dedicated_server_report" => handle_dedicated_server_report(&map),
        "worktree_orchestrator_report" => handle_worktree_orchestrator_report(&map),
        "design_workbench_report" => handle_design_workbench_report(&map),
        "card_renderer_and_explainer_report" => handle_card_renderer_and_explainer_report(&map),
        "playable_modes_hub_report" => handle_playable_modes_hub_report(&map),
        other => Err(EngineMcpError::UnknownTool(other.to_owned())),
    }
}

pub(super) fn opt_str<'a>(
    map: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, EngineMcpError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(EngineMcpError::InvalidParams(format!(
            "parameter '{key}' must be a string"
        ))),
    }
}

pub(super) fn opt_bool(
    map: &serde_json::Map<String, Value>,
    key: &str,
    default: bool,
) -> Result<bool, EngineMcpError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(EngineMcpError::InvalidParams(format!(
            "parameter '{key}' must be a boolean"
        ))),
    }
}

pub(super) fn opt_u64(
    map: &serde_json::Map<String, Value>,
    key: &str,
    default: u64,
) -> Result<u64, EngineMcpError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n.as_u64().ok_or_else(|| {
            EngineMcpError::InvalidParams(format!(
                "parameter '{key}' must be a non-negative integer"
            ))
        }),
        Some(_) => Err(EngineMcpError::InvalidParams(format!(
            "parameter '{key}' must be a non-negative integer"
        ))),
    }
}

pub(super) fn opt_f64(
    map: &serde_json::Map<String, Value>,
    key: &str,
    default: f64,
) -> Result<f64, EngineMcpError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n.as_f64().ok_or_else(|| {
            EngineMcpError::InvalidParams(format!("parameter '{key}' must be a finite number"))
        }),
        Some(_) => Err(EngineMcpError::InvalidParams(format!(
            "parameter '{key}' must be a finite number"
        ))),
    }
}

pub(super) fn parse_typed_arg<T: for<'de> Deserialize<'de>>(
    map: &serde_json::Map<String, Value>,
    str_key: &str,
    obj_keys: &[&str],
    label: &str,
) -> Result<T, EngineMcpError> {
    if let Some(raw) = opt_str(map, str_key)? {
        return serde_json::from_str(raw).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid {label} JSON in '{str_key}': {err}"))
        });
    }
    for key in obj_keys {
        if let Some(value) = map.get(*key)
            && !value.is_null()
        {
            return serde_json::from_value(value.clone()).map_err(|err| {
                EngineMcpError::InvalidParams(format!("invalid {label} object in '{key}': {err}"))
            });
        }
    }
    Err(EngineMcpError::InvalidParams(format!(
        "missing required {label} parameter ('{str_key}')"
    )))
}

pub(super) fn format_rule_match(entry: &RuleEntry, include_examples: bool) -> Value {
    let examples = if include_examples {
        entry.examples.clone()
    } else {
        Vec::new()
    };
    json!({
        "number": entry.number.to_string(),
        "text": entry.text,
        "examples": examples,
    })
}

pub(super) fn handle_lookup_cr_rule(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let query = opt_str(map, "query")?
        .or(opt_str(map, "rule_id")?)
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .ok_or_else(|| {
            EngineMcpError::InvalidParams("missing non-empty 'query' (or 'rule_id')".to_owned())
        })?;
    let include_examples = opt_bool(map, "include_examples", true)?;
    let limit = usize::try_from(opt_u64(map, "limit", 20)?)
        .unwrap_or(20)
        .clamp(1, 200);
    let path = match opt_str(map, "rules_path")? {
        Some(p) => PathBuf::from(p),
        None => resolve_default_cr_path(),
    };

    let raw = fs::read_to_string(&path)?;
    let cr = ComprehensiveRules::parse(&raw)?;

    let mut matches = Vec::new();
    let mut match_kind = "none";
    let mut total_matches = 0usize;

    if let Ok(rule_num) = query.parse::<RuleNumber>() {
        if rule_num.sub.is_none() {
            let entries: Vec<&RuleEntry> = cr.rules_under(rule_num.major).collect();
            total_matches = entries.len();
            if total_matches > 0 {
                match_kind = "major_section";
                matches = entries
                    .into_iter()
                    .take(limit)
                    .map(|e| format_rule_match(e, include_examples))
                    .collect();
            }
        } else if let Some(entry) = cr.get_rule(rule_num) {
            match_kind = "exact_rule";
            total_matches = 1;
            matches.push(format_rule_match(entry, include_examples));
        }
    } else if let Some(ext) = cr.get_extended_rule(query) {
        match_kind = "extended_rule";
        total_matches = 1;
        let examples = if include_examples {
            ext.examples.clone()
        } else {
            Vec::new()
        };
        matches.push(json!({
            "number": ext.code,
            "text": ext.text,
            "examples": examples,
        }));
    } else if let Some(def) = cr.glossary_lookup(query) {
        match_kind = "glossary";
        total_matches = 1;
        matches.push(json!({
            "number": format!("glossary:{query}"),
            "text": def,
            "examples": [],
        }));
    } else {
        let needle = query.to_ascii_lowercase();
        let keyword_hits: Vec<(&RuleNumber, &String)> = cr
            .rules
            .iter()
            .filter(|(num, entry)| {
                (num.major == 701 || num.major == 702)
                    && num.letter.is_none()
                    && entry.text.to_ascii_lowercase().contains(&needle)
            })
            .map(|(n, e)| (n, &e.text))
            .collect();
        if !keyword_hits.is_empty() {
            match_kind = "keyword";
            total_matches = keyword_hits.len();
            matches = keyword_hits
                .into_iter()
                .take(limit)
                .map(|(n, text)| {
                    json!({
                        "number": n.to_string(),
                        "text": text,
                        "examples": [],
                    })
                })
                .collect();
        } else {
            let text_hits: Vec<&RuleEntry> = cr
                .rules
                .values()
                .filter(|entry| entry.text.to_ascii_lowercase().contains(&needle))
                .collect();
            total_matches = text_hits.len();
            if total_matches > 0 {
                match_kind = "text_search";
                matches = text_hits
                    .into_iter()
                    .take(limit)
                    .map(|e| format_rule_match(e, include_examples))
                    .collect();
            }
        }
    }

    Ok(json!({
        "effective_date": cr.effective_date,
        "query": query,
        "rules_path": path.display().to_string(),
        "match_kind": match_kind,
        "total_matches": total_matches,
        "matches": matches,
    }))
}

pub(super) fn starter_engine() -> Result<GameEngine, EngineMcpError> {
    let engine = GameEngine::new(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
    )?;
    Ok(engine)
}

pub(super) fn summarize_game_state(state: &GameState, engine: Option<&GameEngine>) -> Value {
    let players: Vec<Value> = state
        .players
        .iter()
        .map(|(id, ps)| {
            json!({
                "id": id.0,
                "life": ps.life,
                "poison_counters": ps.poison_counters,
                "status": ps.status,
            })
        })
        .collect();
    let zones: Vec<Value> = state
        .zones
        .iter()
        .map(|(zid, z)| {
            json!({
                "zone_id": zid.0,
                "kind": z.kind().to_string(),
                "owner": z.owner().map(|p| p.0),
                "count": z.len(),
            })
        })
        .collect();
    let stack_items: Vec<Value> = state
        .stack
        .iter_top_down()
        .map(|item| serde_json::to_value(item).unwrap_or(Value::Null))
        .collect();
    let sbas = state.check_state_based_actions();
    let legal_actions: Vec<Value> = match (engine, state.priority.holder()) {
        (Some(eng), Some(holder)) => eng
            .legal_actions(holder)
            .into_iter()
            .map(|opt| {
                json!({
                    "label": opt.label,
                    "cr_rule_ref": opt.cr_rule_ref,
                    "action": opt.action,
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    let canonical = state.to_snapshot_json().unwrap_or_default();
    let state_hash = fnv1a_64(canonical.as_bytes());

    json!({
        "format": state.format,
        "turn": state.turn_order.turn_number(),
        "active_player": state.turn_order.active_player().0,
        "phase": state.phase,
        "priority_holder": state.priority.holder().map(|p| p.0),
        "players": players,
        "zones": zones,
        "permanent_count": state.permanents.len(),
        "stack_depth": state.stack.len(),
        "stack": stack_items,
        "pending_sba_count": sbas.len(),
        "legal_actions": legal_actions,
        "state_hash": state_hash,
        "state_hash_hex": format!("{state_hash:016x}"),
    })
}

pub(super) fn handle_inspect_game_state(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let raw_value: Option<Value> = if let Some(s) = opt_str(map, "snapshot_json")? {
        Some(serde_json::from_str(s).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid snapshot_json: {err}"))
        })?)
    } else {
        map.get("game_state").filter(|v| !v.is_null()).cloned()
    };

    match raw_value {
        None => {
            let engine = starter_engine()?;
            let mut summary = summarize_game_state(&engine.state.game, Some(&engine));
            if let Some(obj) = summary.as_object_mut() {
                let _ = obj.insert("source".to_owned(), json!("starter_commander_fixture"));
            }
            Ok(summary)
        }
        Some(val) => {
            if let Ok(sim) = serde_json::from_value::<SimulationState>(val.clone()) {
                let engine = GameEngine {
                    state: sim,
                    checkpoints: ef_mtg_rules::CheckpointStack::new(),
                };
                let mut summary = summarize_game_state(&engine.state.game, Some(&engine));
                if let Some(obj) = summary.as_object_mut() {
                    let _ = obj.insert("source".to_owned(), json!("simulation_state"));
                }
                Ok(summary)
            } else {
                let gs: GameState = serde_json::from_value(val).map_err(|err| {
                    EngineMcpError::InvalidParams(format!(
                        "payload is neither valid SimulationState nor GameState JSON: {err}"
                    ))
                })?;
                let mut summary = summarize_game_state(&gs, None);
                if let Some(obj) = summary.as_object_mut() {
                    let _ = obj.insert("source".to_owned(), json!("game_state"));
                }
                Ok(summary)
            }
        }
    }
}

pub(super) fn handle_step_simulation(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let mut engine = if let Some(raw) = opt_str(map, "snapshot_json")? {
        let sim: SimulationState = serde_json::from_str(raw).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid SimulationState snapshot_json: {err}"))
        })?;
        GameEngine {
            state: sim,
            checkpoints: ef_mtg_rules::CheckpointStack::new(),
        }
    } else {
        starter_engine()?
    };

    let before = summarize_game_state(&engine.state.game, Some(&engine));
    let before_hash = before
        .get("state_hash_hex")
        .cloned()
        .unwrap_or_else(|| json!(""));
    let mut events = Vec::new();
    let steps_executed: usize;

    if let Some(actions_val) = map.get("actions").filter(|v| !v.is_null()) {
        let actions: Vec<GameAction> =
            serde_json::from_value(actions_val.clone()).map_err(|err| {
                EngineMcpError::InvalidParams(format!("invalid 'actions' array: {err}"))
            })?;
        for action in actions {
            let actor = engine
                .state
                .game
                .priority
                .holder()
                .unwrap_or_else(|| engine.state.game.turn_order.active_player());
            match engine.apply_action(actor, action) {
                Ok(res) => {
                    events.push(json!({
                        "outcome": "applied",
                        "player": actor.0,
                        "summary": res.record.summary,
                        "sba_count": res.sba_actions.len(),
                    }));
                }
                Err(reason) => {
                    events.push(json!({
                        "outcome": "rejected",
                        "player": actor.0,
                        "reason": reason,
                        "hint": reason.plain_language_hint(),
                    }));
                }
            }
        }
        steps_executed = events.len();
    } else {
        let steps = usize::try_from(opt_u64(map, "steps", 1)?)
            .unwrap_or(1)
            .min(200);
        for step_idx in 0..steps {
            let combat_summary = engine.advance_phase();
            events.push(json!({
                "outcome": "phase_advanced",
                "step": step_idx + 1,
                "turn": engine.state.game.turn_order.turn_number(),
                "phase": engine.state.game.phase,
                "combat_occurred": combat_summary.is_some(),
            }));
        }
        steps_executed = steps;
    }

    let after = summarize_game_state(&engine.state.game, Some(&engine));
    let after_hash = after
        .get("state_hash_hex")
        .cloned()
        .unwrap_or_else(|| json!(""));
    let snapshot_json = serde_json::to_string(&engine.state)?;

    Ok(json!({
        "steps_executed": steps_executed,
        "state_hash_before": before_hash,
        "state_hash_after": after_hash,
        "before": before,
        "after": after,
        "events": events,
        "snapshot_json": snapshot_json,
    }))
}

pub(super) fn preset_blood_moon_urborg() -> (BaseCharacteristics, Vec<DependentEffect>) {
    let target = ObjectId(10);
    let base = BaseCharacteristics {
        object_id: target,
        name: "Urborg, Tomb of Yawgmoth".to_owned(),
        controller: PlayerId(1),
        types: vec!["Legendary".to_owned(), "Land".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let effects = vec![
        DependentEffect {
            id: 1,
            label: "Blood Moon".to_owned(),
            layer: Layer::Type,
            timestamp: 100,
            target,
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
            target,
            depends_on: vec![1],
            modification: EffectModification::RemoveType("Swamp".to_owned()),
        },
    ];
    (base, effects)
}

pub(super) fn preset_humility_opalescence() -> (BaseCharacteristics, Vec<DependentEffect>) {
    let target = ObjectId(20);
    let base = BaseCharacteristics {
        object_id: target,
        name: "Opalescence Target Enchantment".to_owned(),
        controller: PlayerId(1),
        types: vec!["Enchantment".to_owned(), "Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let effects = vec![
        DependentEffect {
            id: 10,
            label: "Humility".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target,
            depends_on: vec![20],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 20,
            label: "Opalescence".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target,
            depends_on: vec![10],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];
    (base, effects)
}

pub(super) fn handle_explain_layers(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let (preset_label, base, effects) = if let (Some(base_val), Some(eff_val)) = (
        map.get("base").filter(|v| !v.is_null()),
        map.get("effects").filter(|v| !v.is_null()),
    ) {
        let base: BaseCharacteristics =
            serde_json::from_value(base_val.clone()).map_err(|err| {
                EngineMcpError::InvalidParams(format!("invalid 'base' BaseCharacteristics: {err}"))
            })?;
        let effects: Vec<DependentEffect> =
            serde_json::from_value(eff_val.clone()).map_err(|err| {
                EngineMcpError::InvalidParams(format!("invalid 'effects' array: {err}"))
            })?;
        ("custom", base, effects)
    } else {
        let preset = opt_str(map, "preset")?.unwrap_or("blood-moon");
        match preset {
            "blood-moon" | "blood_moon" => {
                let (b, e) = preset_blood_moon_urborg();
                ("blood-moon", b, e)
            }
            "humility" | "humility_opalescence" => {
                let (b, e) = preset_humility_opalescence();
                ("humility", b, e)
            }
            other => {
                return Err(EngineMcpError::InvalidParams(format!(
                    "unknown layers preset '{other}' (expected 'blood-moon' or 'humility')"
                )));
            }
        }
    };

    let report = evaluate_with_dependencies(base, &effects);
    let topo_order: Vec<u64> = report.trace.iter().map(|entry| entry.effect_id).collect();
    let cycle_detected = !report.detected_cycles.is_empty();
    let used_timestamp_fallback = report
        .trace
        .iter()
        .any(|entry| entry.order_reason == OrderReason::TimestampFallbackCycle);

    Ok(json!({
        "preset": preset_label,
        "cycle_detected": cycle_detected,
        "used_timestamp_fallback": used_timestamp_fallback,
        "detected_cycles": report.detected_cycles,
        "topological_order": topo_order,
        "trace": report.trace,
        "final_characteristics": report.characteristics,
    }))
}

pub(super) fn handle_run_subgame_test(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let depth = usize::try_from(opt_u64(map, "depth", 2)?).unwrap_or(2);
    let max_depth = usize::try_from(opt_u64(map, "max_depth", 3)?).unwrap_or(3);
    let starting_life_raw = opt_u64(map, "starting_life", 20)?;
    let starting_life = i32::try_from(starting_life_raw).unwrap_or(20).max(1);

    if depth == 0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'depth' must be >= 1".to_owned(),
        ));
    }

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut main_state = GameState::new_game(FormatRules::Commander, vec![p1, p2])?;
    if let Some(ps) = main_state.players.get_mut(&p1) {
        ps.life = 39;
    }
    if let Some(ps) = main_state.players.get_mut(&p2) {
        ps.life = 25;
    }
    let life_before = json!({
        "p1": main_state.players[&p1].life,
        "p2": main_state.players[&p2].life,
    });

    let cfg = SubgameConfig {
        max_depth,
        starting_life,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    let mut session = SubgameSession::new();
    let mut guard_error: Option<String> = None;

    for level in 0..depth {
        let mut libs = BTreeMap::new();
        if level == 0 {
            let _ = libs.insert(p1, vec![ObjectId(101), ObjectId(102)]);
            let _ = libs.insert(p2, vec![ObjectId(201)]);
        } else {
            let _ = libs.insert(p1, vec![ObjectId(300 + level as u64)]);
        }
        let parent_ref = session
            .active_state()
            .cloned()
            .unwrap_or_else(|| main_state.clone());
        if let Err(err) = session.enter_subgame(cfg.clone(), &parent_ref, libs) {
            if matches!(err, SubgameError::MaxDepthExceeded { .. }) {
                guard_error = Some(err.to_string());
                break;
            }
            return Err(err.into());
        }
    }

    let max_depth_reached = session.current_depth();
    let mut total_returned_cards = 0usize;
    let mut last_life_deltas = BTreeMap::new();
    let mut current_state = main_state;

    while session.current_depth() > 0 {
        let losers = if session.current_depth() == 1 {
            vec![p1, p2]
        } else {
            vec![p1]
        };
        let (restored, report) = session.resolve_current_subgame(&losers)?;
        total_returned_cards += report.returned_library_cards;
        last_life_deltas = report.life_deltas;
        current_state = restored;
    }

    let rollback_ok = session.current_depth() == 0;
    let life_after = json!({
        "p1": current_state.players[&p1].life,
        "p2": current_state.players[&p2].life,
    });
    let passed = guard_error.is_none() && rollback_ok && max_depth_reached == depth;

    Ok(json!({
        "passed": passed,
        "guard_triggered": guard_error.is_some(),
        "error": guard_error,
        "depth_requested": depth,
        "max_depth": max_depth,
        "max_depth_reached": max_depth_reached,
        "rollback_ok": rollback_ok,
        "life_before": life_before,
        "life_after": life_after,
        "outer_life_deltas": last_life_deltas,
        "returned_library_cards": total_returned_cards,
    }))
}

pub(super) fn handle_run_corpus_suite(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let games_per_format = usize::try_from(opt_u64(
        map,
        "games_per_format",
        DEFAULT_GAMES_PER_FORMAT as u64,
    )?)
    .unwrap_or(DEFAULT_GAMES_PER_FORMAT);
    let seed = opt_u64(map, "seed", DEFAULT_CORPUS_SEED)?;
    let max_turns = u32::try_from(opt_u64(
        map,
        "max_turns_per_game",
        u64::from(DEFAULT_MAX_TURNS_PER_GAME),
    )?)
    .unwrap_or(DEFAULT_MAX_TURNS_PER_GAME)
    .max(1);
    let include_judge = opt_bool(map, "include_judge_scenarios", true)?;
    let expected_hash = opt_str(map, "expected_hash")?;

    let mut violations = Vec::new();
    let mut judge_passed = 0usize;
    let mut judge_total = 0usize;
    let mut judge_hash_hex = String::new();
    let mut judge_ok = true;

    if include_judge {
        let judge_report = run_all_judge_scenarios();
        judge_total = judge_report.scenario_results.len();
        judge_passed = judge_report
            .scenario_results
            .iter()
            .filter(|r| r.passed)
            .count();
        judge_hash_hex = format!("{:016x}", judge_report.corpus_hash);
        judge_ok = judge_report.all_passed;
        violations.extend(judge_report.invariant_violations);
    }

    let mut corpus_hash = 0u64;
    let mut corpus_hash_hex = String::new();
    let mut games_played = 0usize;
    let mut format_counts = BTreeMap::new();
    let mut corpus_ok = true;
    let mut duration_ms = 0u64;

    if games_per_format > 0 {
        let cfg = CorpusRunConfig {
            seed,
            games_per_format,
            max_turns_per_game: max_turns,
            ..CorpusRunConfig::default()
        };
        let report = run_corpus_suite(&cfg);
        corpus_hash = report.corpus_hash;
        corpus_hash_hex = format!("{corpus_hash:016x}");
        games_played = report.games_played;
        format_counts = report.format_counts;
        corpus_ok = report.all_passed;
        duration_ms = report.duration_ms;
        violations.extend(report.invariant_violations);
    }

    let expected_hash_match =
        expected_hash.map(|expected| corpus_hash_hex.eq_ignore_ascii_case(expected.trim()));
    let hash_ok = expected_hash_match.unwrap_or(true);
    let all_passed = judge_ok && corpus_ok && hash_ok && violations.is_empty();

    Ok(json!({
        "all_passed": all_passed,
        "games_played": games_played,
        "seed": seed,
        "corpus_hash": corpus_hash,
        "corpus_hash_hex": corpus_hash_hex,
        "expected_hash_match": expected_hash_match,
        "judge_scenarios_passed": judge_passed,
        "judge_scenarios_total": judge_total,
        "judge_corpus_hash_hex": judge_hash_hex,
        "format_counts": format_counts,
        "violations": violations,
        "duration_ms": duration_ms,
    }))
}

pub(super) fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

pub(super) fn check_perf_baseline(
    baseline_path: &Path,
    metrics: &BTreeMap<String, f64>,
    default_max_regression_pct: f64,
) -> Result<(bool, Vec<Value>), EngineMcpError> {
    let raw = fs::read_to_string(baseline_path)?;
    let doc: Value = serde_json::from_str(&raw)
        .map_err(|err| EngineMcpError::InvalidParams(format!("invalid baseline JSON: {err}")))?;
    let max_reg = doc
        .get("max_regression_pct")
        .and_then(Value::as_f64)
        .unwrap_or(default_max_regression_pct);
    let mut regressions = Vec::new();

    if let Some(table) = doc
        .get("engine_metrics")
        .and_then(Value::as_object)
        .or_else(|| doc.as_object())
    {
        for (metric, measured) in metrics {
            let Some(entry) = table.get(metric) else {
                continue;
            };
            let (baseline, max_allowed) = if let Some(obj) = entry.as_object() {
                let b = obj.get("baseline").and_then(Value::as_f64);
                let m = obj.get("max_allowed").and_then(Value::as_f64);
                (b, m)
            } else {
                (entry.as_f64(), None)
            };

            if let Some(cap) = max_allowed
                && *measured > cap
            {
                regressions.push(json!({
                    "metric": metric,
                    "measured": measured,
                    "max_allowed": cap,
                    "reason": "exceeded_max_allowed",
                }));
                continue;
            }
            if let Some(base) = baseline
                && base > 0.0
            {
                let pct_delta = ((*measured - base) / base) * 100.0;
                if max_allowed.is_none() && pct_delta > max_reg {
                    regressions.push(json!({
                        "metric": metric,
                        "measured": measured,
                        "baseline": base,
                        "delta_pct": pct_delta,
                        "max_regression_pct": max_reg,
                        "reason": "exceeded_regression_pct",
                    }));
                }
            }
        }
    }

    Ok((regressions.is_empty(), regressions))
}

pub(super) fn handle_profile_engine_perf(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let games_per_format = usize::try_from(opt_u64(map, "games_per_format", 5)?).unwrap_or(5);
    let seed = opt_u64(map, "seed", DEFAULT_CORPUS_SEED)?;
    let max_reg_pct = opt_f64(map, "max_regression_pct", DEFAULT_MAX_REGRESSION_PCT)?;
    let baseline_path = opt_str(map, "baseline_path")?.map(PathBuf::from);

    let cr_path = resolve_default_cr_path();
    let t0 = Instant::now();
    let cr_raw = fs::read_to_string(&cr_path)?;
    let cr = ComprehensiveRules::parse(&cr_raw)?;
    let rule_613_8b: RuleNumber = "613.8b"
        .parse()
        .map_err(|err| EngineMcpError::CheckFailed(format!("rule parse failed: {err}")))?;
    let found_rule = cr.get_rule(rule_613_8b).is_some();
    let cr_parse_lookup_ms = elapsed_ms(t0);

    let (bm_base, bm_effects) = preset_blood_moon_urborg();
    let (hm_base, hm_effects) = preset_humility_opalescence();
    let t1 = Instant::now();
    for _ in 0..100 {
        let _ = evaluate_with_dependencies(bm_base.clone(), &bm_effects);
        let _ = evaluate_with_dependencies(hm_base.clone(), &hm_effects);
    }
    let layer_eval_us = (t1.elapsed().as_secs_f64() * 1_000_000.0) / 200.0;

    let t2 = Instant::now();
    let catalog = wild_showcase_catalog();
    let showcase_26_cards_ms = elapsed_ms(t2);

    let t3 = Instant::now();
    let judge_report = run_all_judge_scenarios();
    let judge_20_scenarios_ms = elapsed_ms(t3);

    let t4 = Instant::now();
    let corpus_report = run_corpus_suite(&CorpusRunConfig {
        seed,
        games_per_format,
        max_turns_per_game: DEFAULT_MAX_TURNS_PER_GAME,
        ..CorpusRunConfig::default()
    });
    let corpus_ms = elapsed_ms(t4);

    let mut metrics = BTreeMap::new();
    let _ = metrics.insert("cr_parse_lookup_ms".to_owned(), cr_parse_lookup_ms);
    let _ = metrics.insert("layer_eval_p95_us".to_owned(), layer_eval_us);
    let _ = metrics.insert("showcase_26_cards_ms".to_owned(), showcase_26_cards_ms);
    let _ = metrics.insert("judge_20_scenarios_ms".to_owned(), judge_20_scenarios_ms);
    let _ = metrics.insert("corpus_ms".to_owned(), corpus_ms);

    let (within_budget, regressions) = match baseline_path.as_deref() {
        Some(path) => check_perf_baseline(path, &metrics, max_reg_pct)?,
        None => (true, Vec::new()),
    };

    Ok(json!({
        "within_budget": within_budget,
        "cr_rule_613_8b_found": found_rule,
        "showcase_card_count": catalog.len(),
        "judge_all_passed": judge_report.all_passed,
        "corpus_games_played": corpus_report.games_played,
        "corpus_hash_hex": format!("{:016x}", corpus_report.corpus_hash),
        "metrics": metrics,
        "baseline_checked": baseline_path.is_some(),
        "regressions": regressions,
    }))
}

pub(super) fn sample_valid_asset_manifest() -> AssetPipelineManifest {
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let bones = vec![
        BoneDef {
            name: "hips".to_owned(),
            parent_index: None,
            humanoid_slot: Some(HumanoidSlot::Hips),
        },
        BoneDef {
            name: "spine".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::Spine),
        },
        BoneDef {
            name: "head".to_owned(),
            parent_index: Some(1),
            humanoid_slot: Some(HumanoidSlot::Head),
        },
        BoneDef {
            name: "left_upper_leg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::LeftUpperLeg),
        },
        BoneDef {
            name: "right_upper_leg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::RightUpperLeg),
        },
    ];
    let inverse_bind_matrices = vec![identity; bones.len()];
    AssetPipelineManifest {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        bundle_id: "ci_gate_sample_bundle".to_owned(),
        lod_budget: LodBudget::default(),
        meshes: vec![GltfVrmAssetSpec {
            asset_id: "sample_hero_rig".to_owned(),
            meshes: Vec::new(),
            vertex_count: 120,
            triangle_count: 80,
            bones,
            skin_samples: vec![VertexSkinSample {
                joints: [0, 1, 0, 0],
                weights: [0.6, 0.4, 0.0, 0.0],
            }],
            inverse_bind_matrices,
            material_refs: vec!["hero_mat".to_owned()],
            morph_targets: Vec::new(),
        }],
        atlas_inputs: vec![
            AtlasRectInput {
                id: "card_frame".to_owned(),
                width: 64,
                height: 64,
                padding: 2,
            },
            AtlasRectInput {
                id: "icon_path".to_owned(),
                width: 32,
                height: 32,
                padding: 2,
            },
        ],
        atlas_max_dim: 256,
        atlas_compression: CompressionFormat::Ktx2Uastc,
        materials: vec![MaterialManifest {
            material_id: "hero_mat".to_owned(),
            pbr_channels: vec![PbrChannelSpec {
                channel: PbrChannelKind::BaseColor,
                asset_key: "textures/hero_albedo.ktx2".to_owned(),
                compression: CompressionFormat::Ktx2Uastc,
                srgb: true,
                min_dim: 64,
                max_dim: 2048,
            }],
            hosiery: None,
            compression_profile: CompressionFormat::Ktx2Uastc,
        }],
        audio_stems: vec![
            AudioStemSpec {
                id: "boss_phase_1".to_owned(),
                kind: StemKind::MusicLoop,
                sample_rate_hz: 48_000,
                channels: 2,
                frame_count: 48_000 * 4,
                loop_start_frame: Some(0),
                loop_end_frame: Some(48_000 * 4),
                target_lufs: -16.0,
                peak_dbtp: -1.5,
                cloned_voice: false,
                fallback_voice_id: None,
                license_tag: "commercial-cleared".to_owned(),
            },
            AudioStemSpec {
                id: "boss_phase_2".to_owned(),
                kind: StemKind::MusicLoop,
                sample_rate_hz: 48_000,
                channels: 2,
                frame_count: 48_000 * 4,
                loop_start_frame: Some(0),
                loop_end_frame: Some(48_000 * 4),
                target_lufs: -14.0,
                peak_dbtp: -1.2,
                cloned_voice: false,
                fallback_voice_id: None,
                license_tag: "commercial-cleared".to_owned(),
            },
        ],
        boss_phase_edges: vec![BossPhaseTransitionEdge {
            from_stem_id: "boss_phase_1".to_owned(),
            to_stem_id: "boss_phase_2".to_owned(),
            phase_index: 2,
            crossfade_ms: 800,
            stinger_stem_id: None,
        }],
        craft_requests: Vec::new(),
    }
}

pub(super) fn sample_valid_scene_doc() -> EfSceneDoc {
    let mut doc = EfSceneDoc::new("ci_gate_parlor_car", "Parlor Car CI Sample");
    doc.nodes.push(SceneNode::new(
        "stage_root",
        "Stage Root",
        NodeKind::StageRoot,
    ));
    let mut cam = SceneNode::new("cam_main", "Main Camera", NodeKind::CameraRig);
    cam.parent_id = Some("stage_root".to_owned());
    doc.nodes.push(cam);

    let mut graph = SceneScriptGraph::new("ci_gate_script");
    graph.nodes.push(ScriptNode::with_default_ports(
        "enter",
        "On Scene Enter",
        ScriptNodeKind::OnSceneEnter,
    ));
    graph.nodes.push(ScriptNode::with_default_ports(
        "cue",
        "Play Opening Cue",
        ScriptNodeKind::PlayAudioCue {
            cue_id: "boss_phase_1".to_owned(),
        },
    ));
    graph
        .edges
        .push(ScriptEdge::new("enter", "exec", "cue", "exec"));
    doc.script_graph = Some(graph);
    doc
}

pub(super) fn handle_verify_ci_gate(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let rules_path = match opt_str(map, "rules_path")? {
        Some(p) => PathBuf::from(p),
        None => resolve_default_cr_path(),
    };
    let games_per_format = usize::try_from(opt_u64(
        map,
        "games_per_format",
        DEFAULT_GAMES_PER_FORMAT as u64,
    )?)
    .unwrap_or(DEFAULT_GAMES_PER_FORMAT);
    let seed = opt_u64(map, "seed", DEFAULT_CORPUS_SEED)?;
    let expected_hash = opt_str(map, "expected_corpus_hash")?;
    let min_coverage = opt_f64(
        map,
        "min_showcase_coverage_pct",
        f64::from(MIN_SHOWCASE_COVERAGE_PCT),
    )? as f32;
    let baseline_path = opt_str(map, "baseline_path")?.map(PathBuf::from);

    let mut checks = Vec::new();
    let mut violations = Vec::new();

    // 1. CR mirror integrity & SHA-256 check.
    let (cr_ok, cr_sha256, cr_detail) = match fs::read(&rules_path) {
        Ok(bytes) => {
            let digest = sha256_hex(&bytes);
            let sha_ok = digest == EXPECTED_CR_SHA256;
            let text_res = std::str::from_utf8(&bytes)
                .map_err(|err| format!("utf-8 error: {err}"))
                .and_then(|s| ComprehensiveRules::parse(s).map_err(|err| err.to_string()));
            match text_res {
                Ok(cr) => {
                    let has_613_8b = "613.8b"
                        .parse::<RuleNumber>()
                        .ok()
                        .and_then(|n| cr.get_rule(n))
                        .is_some();
                    let has_727_4 = "727.4"
                        .parse::<RuleNumber>()
                        .ok()
                        .and_then(|n| cr.get_rule(n))
                        .is_some();
                    let ok = sha_ok && has_613_8b && has_727_4;
                    let detail = format!(
                        "sha256_match={sha_ok}, rule_613_8b={has_613_8b}, rule_727_4={has_727_4}, rules={}",
                        cr.rules.len()
                    );
                    (ok, digest, detail)
                }
                Err(err) => (false, digest, format!("parse failed: {err}")),
            }
        }
        Err(err) => (false, String::new(), format!("read failed: {err}")),
    };
    checks.push(json!({
        "name": "cr_mirror_integrity",
        "passed": cr_ok,
        "detail": cr_detail,
    }));

    // 2. 26 wild showcase Oracle card coverage >= threshold.
    let catalog = wild_showcase_catalog();
    let showcase_count = catalog.len();
    let avg_coverage = if catalog.is_empty() {
        0.0_f32
    } else {
        catalog.iter().map(|c| c.metrics.coverage_pct).sum::<f32>() / catalog.len() as f32
    };
    let oracle_ok = showcase_count == EXPECTED_SHOWCASE_CARD_COUNT && avg_coverage >= min_coverage;
    checks.push(json!({
        "name": "oracle_showcase_coverage",
        "passed": oracle_ok,
        "detail": format!("cards={showcase_count}/{EXPECTED_SHOWCASE_CARD_COUNT}, avg_coverage_pct={avg_coverage:.2}, min={min_coverage:.2}"),
    }));

    // 3. 20/20 Judge Scenarios.
    let judge_report = run_all_judge_scenarios();
    let judge_passed = judge_report
        .scenario_results
        .iter()
        .filter(|s| s.passed)
        .count();
    let judge_total = judge_report.scenario_results.len();
    let judge_ok = judge_report.all_passed && judge_passed == EXPECTED_JUDGE_SCENARIO_COUNT;
    violations.extend(judge_report.invariant_violations);
    checks.push(json!({
        "name": "judge_scenarios",
        "passed": judge_ok,
        "detail": format!("passed={judge_passed}/{judge_total}, hash={:016x}", judge_report.corpus_hash),
    }));

    // 4. Deterministic corpus with 0 violations.
    let corpus_report = run_corpus_suite(&CorpusRunConfig {
        seed,
        games_per_format,
        max_turns_per_game: DEFAULT_MAX_TURNS_PER_GAME,
        ..CorpusRunConfig::default()
    });
    let corpus_hash_hex = format!("{:016x}", corpus_report.corpus_hash);
    let hash_match = expected_hash
        .map(|exp| corpus_hash_hex.eq_ignore_ascii_case(exp.trim()))
        .unwrap_or(true);
    let corpus_ok = corpus_report.all_passed && hash_match;
    violations.extend(corpus_report.invariant_violations);
    checks.push(json!({
        "name": "deterministic_corpus",
        "passed": corpus_ok,
        "detail": format!(
            "games_played={}, violations={}, hash={corpus_hash_hex}, hash_match={hash_match}",
            corpus_report.games_played,
            violations.len()
        ),
    }));

    // 5. Sample ef-asset-pipeline manifest validation.
    let asset_summary = validate_asset_manifest(
        &sample_valid_asset_manifest(),
        DistributionProfile::Commercial,
    );
    checks.push(json!({
        "name": "asset_pipeline_manifest",
        "passed": asset_summary.passed,
        "detail": format!("bundle={}, total_issues={}", asset_summary.bundle_id, asset_summary.total_issues),
    }));

    // 6. Sample ef-scene-studio doc/script validation.
    let sample_scene = sample_valid_scene_doc();
    let scene_report = validate_scene_doc(&sample_scene);
    let scene_digest = compute_scene_digest(&sample_scene);
    checks.push(json!({
        "name": "scene_studio_validation",
        "passed": scene_report.valid,
        "detail": format!("scene_id={}, issues={}, digest={scene_digest:016x}", sample_scene.scene_id, scene_report.issues.len()),
    }));

    // 7. Penacony 246-card set integrity, deterministic 4p draft, and Mythic asset smoke pass.
    let pen_stats = penacony_set_stats();
    let pen_counts_ok = pen_stats.total_cards == EXPECTED_PENACONY_CARD_COUNT
        && pen_stats.total_faces == EXPECTED_PENACONY_FACE_COUNT
        && pen_stats.designated_commanders == EXPECTED_PENACONY_COMMANDER_COUNT;
    let (pen_draft_ok, pen_draft_detail) = match simulate_penacony_draft(seed) {
        Ok(report) => {
            let all_decks_legal = report.seats.iter().all(|s| s.is_legal_commander_deck);
            let ok =
                report.total_drafted_cards == EXPECTED_PENACONY_DRAFTED_COUNT && all_decks_legal;
            (
                ok,
                format!(
                    "drafted={}/{EXPECTED_PENACONY_DRAFTED_COUNT}, all_decks_legal={all_decks_legal}, draft_hash={:016x}",
                    report.total_drafted_cards, report.draft_hash
                ),
            )
        }
        Err(err) => (false, format!("draft_error={err}")),
    };
    let mythic_inputs = penacony_mythic_asset_inputs();
    let smoke_dir = unique_smoke_temp_dir("pen_mythic_ci");
    let smoke_cfg = CardAssetBuildConfig {
        distribution_profile: DistributionProfile::NonCommercial,
        ..CardAssetBuildConfig::default()
    };
    let (pen_assets_ok, pen_assets_detail) = match generate_card_assets_for_inputs(
        "pen",
        &mythic_inputs,
        &smoke_dir,
        &smoke_cfg,
    ) {
        Ok(asset_report) => {
            let ok = asset_report.total_cards == EXPECTED_PENACONY_MYTHIC_COUNT
                && asset_report.mesh_validation_passed
                && asset_report.material_validation_passed
                && asset_report.audio_validation_passed;
            (
                ok,
                format!(
                    "mythics={}/{EXPECTED_PENACONY_MYTHIC_COUNT}, atlas={}x{}, bundle_hash={:016x}",
                    asset_report.total_cards,
                    asset_report.atlas_width,
                    asset_report.atlas_height,
                    asset_report.bundle_hash
                ),
            )
        }
        Err(err) => (false, format!("asset_error={err}")),
    };
    let _ = fs::remove_dir_all(&smoke_dir);
    let pen_ok = pen_counts_ok && pen_draft_ok && pen_assets_ok;
    checks.push(json!({
        "name": "penacony_set_and_assets",
        "passed": pen_ok,
        "detail": format!(
            "cards={}/{EXPECTED_PENACONY_CARD_COUNT}, faces={}/{EXPECTED_PENACONY_FACE_COUNT}, commanders={}/{EXPECTED_PENACONY_COMMANDER_COUNT}, {pen_draft_detail}, {pen_assets_detail}",
            pen_stats.total_cards,
            pen_stats.total_faces,
            pen_stats.designated_commanders
        ),
    }));

    // 8. Offline multi-format importer, deterministic worklist/codegen, and Git-LFS binary guard.
    let (importer_lfs_ok, importer_lfs_detail) = run_importer_and_lfs_ci_check();
    checks.push(json!({
        "name": "importer_and_lfs_gate",
        "passed": importer_lfs_ok,
        "detail": importer_lfs_detail,
    }));

    // 9. Path-tracing tier selection, BVH smoke ray hit, hosiery energy conservation, and Desktop120Hz budget.
    let (pathtrace_ok, pathtrace_detail) = run_pathtrace_and_hosiery_ci_check();
    checks.push(json!({
        "name": "pathtrace_and_hosiery_ray_gate",
        "passed": pathtrace_ok,
        "detail": pathtrace_detail,
    }));

    // 10. 19-bone humanoid retargeting (1.80 -> 1.52) and snapped gizmo edit + undo digest round-trip.
    let (rig_gizmo_ok, rig_gizmo_detail) = run_rig_retarget_and_gizmo_ci_check();
    checks.push(json!({
        "name": "rig_retarget_and_gizmo_gate",
        "passed": rig_gizmo_ok,
        "detail": rig_gizmo_detail,
    }));

    // 11. Cross-tier differential rendering suite at resolution 32 with zero HDR NaN/Inf.
    let (render_diff_ok, render_diff_detail) = run_render_diff_ci_check();
    checks.push(json!({
        "name": "render_diff_gate",
        "passed": render_diff_ok,
        "detail": render_diff_detail,
    }));

    // 12. Five-oracle gameplay differential suite + compact deterministic fuzz campaign.
    let (gameplay_diff_ok, gameplay_diff_detail) = run_gameplay_diff_ci_check();
    checks.push(json!({
        "name": "gameplay_diff_gate",
        "passed": gameplay_diff_ok,
        "detail": gameplay_diff_detail,
    }));

    // 13. Four-scenario headless GUI + AccessKit differential suite.
    let (gui_diff_ok, gui_diff_detail) = run_gui_diff_ci_check();
    checks.push(json!({
        "name": "gui_interaction_diff_gate",
        "passed": gui_diff_ok,
        "detail": gui_diff_detail,
    }));

    // 14. Cross-genre meta-campaign DAG, Spoiler Firewall, DormantDecoupled slot & save round-trip.
    let (campaign_meta_ok, campaign_meta_detail) = run_campaign_meta_ci_check();
    checks.push(json!({
        "name": "campaign_meta_gate",
        "passed": campaign_meta_ok,
        "detail": campaign_meta_detail,
    }));

    // 15. Production baker PE2 sample (19-bone VRM rigs, key-art PNGs, Voicebox cues, hosiery sidecars).
    let (baker_ok, baker_detail) = run_production_baker_ci_check();
    checks.push(json!({
        "name": "production_baker_gate",
        "passed": baker_ok,
        "detail": baker_detail,
    }));

    // 16. Bulk MTGJSON 100-card archetype campaign with honest coverage ratchet.
    let (bulk_ok, bulk_detail) = run_bulk_mtg_ratchet_ci_check();
    checks.push(json!({
        "name": "bulk_mtg_ratchet_gate",
        "passed": bulk_ok,
        "detail": bulk_detail,
    }));

    // 17. Git-LFS pack index / delta / argv-only upload plan + 16x16 SoftwareReference GPU golden gate.
    let (lfs_golden_ok, lfs_golden_detail) = run_lfs_and_gpu_golden_ci_check();
    checks.push(json!({
        "name": "lfs_and_gpu_golden_gate",
        "passed": lfs_golden_ok,
        "detail": lfs_golden_detail,
    }));

    // 18. 40/40 executable tournament & judge scenarios (TS-01..TS-40).
    let (tourn_scenarios_ok, tourn_scenarios_detail) = run_tournament_scenarios_ci_check();
    checks.push(json!({
        "name": "tournament_scenarios_40_gate",
        "passed": tourn_scenarios_ok,
        "detail": tourn_scenarios_detail,
    }));

    // 19. 10 DeckArchetypes valid + 4p/6p threat ranking + Goad compliance + lethal combo HoldInteraction.
    let (bot_threat_ok, bot_threat_detail) = run_multiplayer_bot_threat_ci_check();
    checks.push(json!({
        "name": "multiplayer_bot_threat_gate",
        "passed": bot_threat_ok,
        "detail": bot_threat_detail,
    }));

    // 20. 14-format tournament corpus (5 games/format = 70 games, 0 violations) + 8p/3r cEDH Swiss.
    let (tourn_corpus_ok, tourn_corpus_detail) = run_multi_format_tournament_corpus_ci_check();
    checks.push(json!({
        "name": "multi_format_tournament_corpus_gate",
        "passed": tourn_corpus_ok,
        "detail": tourn_corpus_detail,
    }));

    // 21. Deckbuilder parse/export round-trip, legality, CR 103.5 London Mulligan & CR 100.4a sideboard swap.
    let (deck_mull_ok, deck_mull_detail) = run_deckbuilder_mulligan_sideboard_ci_check();
    checks.push(json!({
        "name": "deckbuilder_mulligan_sideboard",
        "passed": deck_mull_ok,
        "detail": deck_mull_detail,
    }));

    // 22. Beyond-Arena 3D model budget, 1,000+ token swarm clustering, 40-trigger stack compression & clarity toggle.
    let (arena_ux_ok, arena_ux_detail) = run_arena_table_ux_3d_swarm_clarity_ci_check();
    checks.push(json!({
        "name": "arena_table_ux_3d_swarm_clarity",
        "passed": arena_ux_ok,
        "detail": arena_ux_detail,
    }));

    // 23. Interactive match loop, CR 800.4a concede, bit-for-bit replay digest parity & 6/6 parity matrix.
    let (match_replay_ok, match_replay_detail) = run_interactive_match_replay_parity_ci_check();
    checks.push(json!({
        "name": "interactive_match_replay_parity",
        "passed": match_replay_ok,
        "detail": match_replay_detail,
    }));

    // 24. Headless Bevy 0.20.1 3D tabletop runtime (1,000+ token swarm, 150ms TacticalFlatOverlay, 4p camera pan).
    let (bevy_3d_ok, bevy_3d_detail) = run_bevy_3d_tabletop_runtime_ci_check();
    checks.push(json!({
        "name": "bevy_3d_tabletop_runtime",
        "passed": bevy_3d_ok,
        "detail": bevy_3d_detail,
    }));

    // 25. Extended MTG CR mechanics parity suite (all 7 modules).
    let (mechanics_ok, mechanics_detail) = run_extended_mtg_mechanics_ci_check();
    checks.push(json!({
        "name": "extended_mtg_mechanics_suite",
        "passed": mechanics_ok,
        "detail": mechanics_detail,
    }));

    // 26. 4-player Commander lobby Rule 0 consensus, redaction, timers, emotes, reconnect & spectator delay.
    let (lobby_ok, lobby_detail) = run_commander_lobby_ci_check();
    checks.push(json!({
        "name": "commander_lobby_redaction_reconnect",
        "passed": lobby_ok,
        "detail": lobby_detail,
    }));

    // 27. 5-world HSR story campaign showcase across all 356 full-descriptor cards.
    let (story_ok, story_detail) = run_story_campaign_ci_check();
    checks.push(json!({
        "name": "story_campaign_5_worlds_356_cards",
        "passed": story_ok,
        "detail": story_detail,
    }));

    // 28. Adaptive audio director (-6.0 dB ducking, Boss Phase 2 stinger, fail-closed commercial gate).
    let (audio_dir_ok, audio_dir_detail) = run_audio_director_ci_check();
    checks.push(json!({
        "name": "audio_director_ducking_and_commercial_gate",
        "passed": audio_dir_ok,
        "detail": audio_dir_detail,
    }));

    // 29. Offline voice cast bridge (9 speakers, non-verbal tags, lexicon overrides, monotonic subtitles).
    let (voice_bridge_ok, voice_bridge_detail) = run_voice_cast_bridge_ci_check();
    checks.push(json!({
        "name": "voice_cast_bridge_tags_and_subtitles",
        "passed": voice_bridge_ok,
        "detail": voice_bridge_detail,
    }));

    // 30. Synchronized VFX choreography (5 kinds x 3 pace modes, 0ms blocking skip).
    let (vfx_choreo_ok, vfx_choreo_detail) = run_vfx_choreography_ci_check();
    checks.push(json!({
        "name": "vfx_choreography_turbo_and_skip_modes",
        "passed": vfx_choreo_ok,
        "detail": vfx_choreo_detail,
    }));

    // 31. Branching roguelike run engine & deterministic daily challenge seed verification.
    let (roguelike_ok, roguelike_detail) = run_roguelike_run_engine_ci_check();
    checks.push(json!({
        "name": "roguelike_run_engine_and_daily_seed",
        "passed": roguelike_ok,
        "detail": roguelike_detail,
    }));

    // 32. 4-player PvPvE Trashy Raccoon betrayal across all 3 outcomes with strict economy conservation.
    let (pvpve_ok, pvpve_detail) = run_pvpve_betrayal_ci_check();
    checks.push(json!({
        "name": "pvpve_raccoon_betrayal_conservation",
        "passed": pvpve_ok,
        "detail": pvpve_detail,
    }));

    // 33. Ranked ladder, Ascension A0-A20, cosmetics, wildcards & tamper-evident v2 save round-trip.
    let (meta_ok, meta_detail) = run_meta_progression_ci_check();
    checks.push(json!({
        "name": "meta_progression_ladder_ascension_save",
        "passed": meta_ok,
        "detail": meta_detail,
    }));

    // 34. Universal card factory 12-family compilation & engine binding health.
    let (card_factory_ok, card_factory_detail) = run_card_factory_ci_check();
    checks.push(json!({
        "name": "card_factory_12_families_compilation",
        "passed": card_factory_ok,
        "detail": card_factory_detail,
    }));

    // 35. Multi-platform render viewport DAG/budget & anisotropic hosiery pass plan.
    let (viewport_plan_ok, viewport_plan_detail) = run_viewport_render_plan_ci_check();
    checks.push(json!({
        "name": "render_viewport_multiplatform_and_hosiery",
        "passed": viewport_plan_ok,
        "detail": viewport_plan_detail,
    }));

    // 36. 11-axis extended QA soak & fail-closed release readiness scorecard.
    let (extended_qa_ok, extended_qa_detail) = run_extended_qa_and_scorecard_ci_check();
    checks.push(json!({
        "name": "extended_qa_soak_and_release_scorecard",
        "passed": extended_qa_ok,
        "detail": extended_qa_detail,
    }));

    // 37. Compiled cross-platform pass descriptors & 48 B 16-byte-aligned hosiery uniforms.
    let (pass_descriptors_ok, pass_descriptors_detail) = run_wgpu_pass_descriptors_ci_check();
    checks.push(json!({
        "name": "wgpu_pass_descriptors_and_hosiery_uniforms",
        "passed": pass_descriptors_ok,
        "detail": pass_descriptors_detail,
    }));

    // 38. Resumable multi-set ingest checkpoints, coverage ratchet & LFS OID dedup.
    let (multiset_ingest_ok, multiset_ingest_detail) = run_multi_set_ingest_ci_check();
    checks.push(json!({
        "name": "multiset_ingest_resumable_and_lfs_dedup",
        "passed": multiset_ingest_ok,
        "detail": multiset_ingest_detail,
    }));

    // 39. Delayed spectator broadcast, integer win-prob curves & clip bookmark reel.
    let (spectator_broadcast_ok, spectator_broadcast_detail) = run_spectator_broadcast_ci_check();
    checks.push(json!({
        "name": "spectator_broadcast_delay_winprob_and_clips",
        "passed": spectator_broadcast_ok,
        "detail": spectator_broadcast_detail,
    }));

    // 40. Live client loop 10-screen FSM, pause/resume/reconnect lifecycle & determinism.
    let (live_client_loop_ok, live_client_loop_detail) = run_live_client_loop_ci_check();
    checks.push(json!({
        "name": "live_client_loop_screens_and_lifecycle",
        "passed": live_client_loop_ok,
        "detail": live_client_loop_detail,
    }));

    // 41. Stage3D theater player Spoiler Firewall, Commercial gate & 0 ms SkipInstant.
    let (stage3d_theater_ok, stage3d_theater_detail) = run_stage3d_theater_ci_check();
    checks.push(json!({
        "name": "stage3d_theater_spoiler_and_commercial_gate",
        "passed": stage3d_theater_ok,
        "detail": stage3d_theater_detail,
    }));

    // 42. 24-pod seeded 4p Commander AI fairness, 10_000 bps conservation & replay parity.
    let (commander_ai_playtest_ok, commander_ai_playtest_detail) =
        run_commander_ai_playtest_ci_check();
    checks.push(json!({
        "name": "commander_ai_playtest_fairness_and_determinism",
        "passed": commander_ai_playtest_ok,
        "detail": commander_ai_playtest_detail,
    }));

    // 43. HSR +60 planar expansion (BLB/XZA/AMC/AEC), 416 unique IDs & Spoiler Firewall.
    let (hsr_expansion_ok, hsr_expansion_detail) = run_hsr_planar_expansion_ci_check();
    checks.push(json!({
        "name": "hsr_planar_expansion_60_cards_and_firewall",
        "passed": hsr_expansion_ok,
        "detail": hsr_expansion_detail,
    }));

    // 44. Authoritative multiplayer net session sync, redaction, reconnect & recovery.
    let (net_session_sync_ok, net_session_sync_detail) = run_net_session_sync_ci_check();
    checks.push(json!({
        "name": "net_session_sync_redaction_and_recovery",
        "passed": net_session_sync_ok,
        "detail": net_session_sync_detail,
    }));

    // 45. Arena telemetry HUD 5-profile WCAG a11y, unique shape glyphs & 1,000-token LOD.
    let (arena_telemetry_hud_ok, arena_telemetry_hud_detail) = run_arena_telemetry_hud_ci_check();
    checks.push(json!({
        "name": "arena_telemetry_hud_a11y_and_lod",
        "passed": arena_telemetry_hud_ok,
        "detail": arena_telemetry_hud_detail,
    }));

    // 46. GPU arena lifecycle conservation, VRAM tier caps, alignment & zero-leak soak.
    let (gpu_arena_lifecycle_ok, gpu_arena_lifecycle_detail) = run_gpu_arena_lifecycle_ci_check();
    checks.push(json!({
        "name": "gpu_arena_lifecycle_conservation_and_no_leaks",
        "passed": gpu_arena_lifecycle_ok,
        "detail": gpu_arena_lifecycle_detail,
    }));

    // 47. Formal engine, network redaction & UI invariant proof suite.
    let (formal_proofs_ok, formal_proofs_detail) = run_formal_proofs_ci_check();
    checks.push(json!({
        "name": "formal_proofs_engine_net_ui_invariants",
        "passed": formal_proofs_ok,
        "detail": formal_proofs_detail,
    }));

    // 48. Loom lock-free & async concurrency audit report.
    let (loom_concurrency_ok, loom_concurrency_detail) = run_loom_concurrency_ci_check();
    checks.push(json!({
        "name": "loom_concurrency_async_audit_report",
        "passed": loom_concurrency_ok,
        "detail": loom_concurrency_detail,
    }));

    // 49. Proof ratchet & zero-escapes contract across all 5 provers.
    let (proof_ratchet_ok, proof_ratchet_detail) = run_proof_ratchet_ci_check();
    checks.push(json!({
        "name": "proof_ratchet_zero_escapes_contract",
        "passed": proof_ratchet_ok,
        "detail": proof_ratchet_detail,
    }));

    // 50. Shader lab 9 WGSL naga validation & 48 B / 64 B ABI checks.
    let shader_lab_val = handle_validate_all_wgsl_shaders(&serde_json::Map::new());
    let (shader_lab_ok, shader_lab_detail) = format_shader_lab_ci_result(&shader_lab_val);
    checks.push(json!({
        "name": "shader_lab_9_wgsl_naga_and_abi",
        "passed": shader_lab_ok,
        "detail": shader_lab_detail,
    }));

    // 51. Bevy 0.20.1 6-node RenderGraph, zero-growth extraction, 300-frame profiler & RTXDI 3.0.
    let bevy_renderer_val = handle_inspect_bevy_render_graph(&serde_json::Map::new());
    let (bevy_renderer_ok, bevy_renderer_detail) =
        format_bevy_renderer_ci_result(&bevy_renderer_val);
    checks.push(json!({
        "name": "bevy_renderer_6node_graph_and_rtxdi3",
        "passed": bevy_renderer_ok,
        "detail": bevy_renderer_detail,
    }));

    // 52. Offscreen GPU capture across 4 canonical 512x512 scenes with zero leaks.
    let gpu_offscreen_val = handle_run_offscreen_gpu_capture(&serde_json::Map::new());
    let (gpu_offscreen_ok, gpu_offscreen_detail) =
        format_gpu_offscreen_ci_result(&gpu_offscreen_val);
    checks.push(json!({
        "name": "gpu_offscreen_4_scenes_zero_leaks",
        "passed": gpu_offscreen_ok,
        "detail": gpu_offscreen_detail,
    }));

    // 53. Aggregated G29 live renderer readiness report.
    let (g29_readiness_ok, g29_readiness_detail) = match (
        &shader_lab_val,
        &bevy_renderer_val,
        &gpu_offscreen_val,
    ) {
        (Ok(shader_lab), Ok(bevy_renderer), Ok(gpu_offscreen)) => {
            let readiness = aggregate_g29_readiness(shader_lab, bevy_renderer, gpu_offscreen);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "shader_lab={}, bevy_renderer={}, gpu_offscreen={}, blocking={}",
                readiness["shader_lab_ready"].as_bool().unwrap_or(false),
                readiness["bevy_renderer_ready"].as_bool().unwrap_or(false),
                readiness["gpu_offscreen_ready"].as_bool().unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g29 prerequisite failed: shader_lab_ok={shader_lab_ok}, bevy_renderer_ok={bevy_renderer_ok}, gpu_offscreen_ok={gpu_offscreen_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g29_live_renderer_readiness",
        "passed": g29_readiness_ok,
        "detail": g29_readiness_detail,
    }));

    // 54. TTB-DVSM zero-KV-cache O(1) fast-weight MLP novel-view evaluation.
    let dvsm_val = handle_evaluate_dvsm_view_synthesis(&serde_json::Map::new());
    let (dvsm_ok, dvsm_detail) = format_dvsm_ci_result(&dvsm_val);
    checks.push(json!({
        "name": "dvsm_zero_kv_cache_o1_eval",
        "passed": dvsm_ok,
        "detail": dvsm_detail,
    }));

    // 55. DiffusionRenderer 5-channel inverse G-buffer + 4-preset relighting manifest.
    let diffusion_val = handle_build_diffusion_relight_manifest(&serde_json::Map::new());
    let (diffusion_ok, diffusion_detail) = format_diffusion_relight_ci_result(&diffusion_val);
    checks.push(json!({
        "name": "diffusion_renderer_gbuffer_manifest",
        "passed": diffusion_ok,
        "detail": diffusion_detail,
    }));

    // 56. LSS hair/hosiery primitives, coop-vec neural BRDF & multi-layer reservoir splat bounds.
    let lss_brdf_val = handle_audit_lss_and_coop_vec_brdf(&serde_json::Map::new());
    let (lss_brdf_ok, lss_brdf_detail) = format_lss_brdf_ci_result(&lss_brdf_val);
    checks.push(json!({
        "name": "lss_and_coop_vec_brdf_bounds",
        "passed": lss_brdf_ok,
        "detail": lss_brdf_detail,
    }));

    // 57. Aggregated G30 neural rendering frontier readiness report.
    let (g30_readiness_ok, g30_readiness_detail) = match (&dvsm_val, &diffusion_val, &lss_brdf_val)
    {
        (Ok(dvsm), Ok(diffusion), Ok(lss_brdf)) => {
            let readiness = aggregate_g30_readiness(dvsm, diffusion, lss_brdf);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "dvsm={}, diffusion={}, lss_brdf={}, kv_cache={}B, blocking={}",
                readiness["dvsm_ready"].as_bool().unwrap_or(false),
                readiness["diffusion_relight_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["lss_and_coop_vec_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase"]["dvsm_kv_cache_bytes"]
                    .as_u64()
                    .unwrap_or(u64::MAX),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g30 prerequisite failed: dvsm_ok={dvsm_ok}, diffusion_ok={diffusion_ok}, lss_brdf_ok={lss_brdf_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g30_neural_frontier_readiness",
        "passed": g30_readiness_ok,
        "detail": g30_readiness_detail,
    }));

    // 58. Hierarchical meshlet DAG & <= 1.0 px SSE LOD cut bounds.
    let vgeom_cut_val = handle_build_meshlet_dag_and_lod_cut(&serde_json::Map::new());
    let (vgeom_cut_ok, vgeom_cut_detail) = format_vgeom_cut_ci_result(&vgeom_cut_val);
    checks.push(json!({
        "name": "meshlet_dag_sse_cut_bounds",
        "passed": vgeom_cut_ok,
        "detail": vgeom_cut_detail,
    }));

    // 59. Skinned meshlet assembly & 64 KB cluster residency pool audit.
    let vgeom_pool_val = handle_audit_skinned_meshlet_pool(&serde_json::Map::new());
    let (vgeom_pool_ok, vgeom_pool_detail) = format_vgeom_pool_ci_result(&vgeom_pool_val);
    checks.push(json!({
        "name": "skinned_meshlet_64kb_pool_audit",
        "passed": vgeom_pool_ok,
        "detail": vgeom_pool_detail,
    }));

    // 60. Virtual-texture upload budgets, async archive checksums & fence-pinned LRU eviction.
    let vt_plan_val = handle_plan_virtual_texture_streaming(&serde_json::Map::new());
    let (vt_plan_ok, vt_plan_detail) = format_vt_plan_ci_result(&vt_plan_val);
    checks.push(json!({
        "name": "virtual_texture_budget_and_fence_lru",
        "passed": vt_plan_ok,
        "detail": vt_plan_detail,
    }));

    // 61. Aggregated G31 virtual-geometry and asset-streaming readiness report.
    let (g31_readiness_ok, g31_readiness_detail) = match (
        &vgeom_cut_val,
        &vgeom_pool_val,
        &vt_plan_val,
    ) {
        (Ok(cut), Ok(pool), Ok(vt)) => {
            let readiness = aggregate_g31_readiness(cut, pool, vt);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "vgeom_cut={}, skinned_pool={}, vt_streaming={}, kv_cache={}B, blocking={}",
                readiness["vgeom_cut_ready"].as_bool().unwrap_or(false),
                readiness["skinned_pool_ready"].as_bool().unwrap_or(false),
                readiness["vt_streaming_ready"].as_bool().unwrap_or(false),
                readiness["vgeom_showcase"]["far_field_kv_cache_bytes"]
                    .as_u64()
                    .unwrap_or(u64::MAX),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g31 prerequisite failed: vgeom_cut_ok={vgeom_cut_ok}, vgeom_pool_ok={vgeom_pool_ok}, vt_plan_ok={vt_plan_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g31_vgeom_streaming_readiness",
        "passed": g31_readiness_ok,
        "detail": g31_readiness_detail,
    }));

    // 62. Solari 0.20 DLSS-RR v4.5 ReSTIR policy, banned radius halving & dielectric specular boost.
    let solari_policy_val = handle_evaluate_solari_lighting_policy(&serde_json::Map::new());
    let (solari_policy_ok, solari_policy_detail) =
        format_solari_policy_ci_result(&solari_policy_val);
    checks.push(json!({
        "name": "solari_dlss_rr_policy_and_specular_boost",
        "passed": solari_policy_ok,
        "detail": solari_policy_detail,
    }));

    // 63. Solari 0.20 dual-TLAS zero-leak ping-pong audit & extended PSR/hosiery routing.
    let solari_psr_val = handle_audit_solari_dual_tlas_and_psr(&serde_json::Map::new());
    let (solari_psr_ok, solari_psr_detail) = format_solari_psr_ci_result(&solari_psr_val);
    checks.push(json!({
        "name": "solari_dual_tlas_ping_pong_audit",
        "passed": solari_psr_ok,
        "detail": solari_psr_detail,
    }));

    // 64. Planetary 2D envmap CDF NEE normalization & exact VRPT ray-budget conservation.
    let solari_vrpt_val = handle_plan_envmap_cdf_and_vrpt_clusters(&serde_json::Map::new());
    let (solari_vrpt_ok, solari_vrpt_detail) =
        format_solari_envmap_vrpt_ci_result(&solari_vrpt_val);
    checks.push(json!({
        "name": "solari_envmap_cdf_and_vrpt_conservation",
        "passed": solari_vrpt_ok,
        "detail": solari_vrpt_detail,
    }));

    // 65. Aggregated G32 Solari 0.20 lighting readiness report.
    let (g32_readiness_ok, g32_readiness_detail) = match (
        &solari_policy_val,
        &solari_psr_val,
        &solari_vrpt_val,
    ) {
        (Ok(policy), Ok(psr), Ok(vrpt)) => {
            let readiness = aggregate_g32_readiness(policy, psr, vrpt);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "policy={}, dual_tlas_psr={}, envmap_vrpt={}, det={}, blocking={}",
                readiness["policy_ready"].as_bool().unwrap_or(false),
                readiness["dual_tlas_psr_ready"].as_bool().unwrap_or(false),
                readiness["envmap_vrpt_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g32 prerequisite failed: policy_ok={solari_policy_ok}, psr_ok={solari_psr_ok}, vrpt_ok={solari_vrpt_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g32_solari_lighting_readiness",
        "passed": g32_readiness_ok,
        "detail": g32_readiness_detail,
    }));

    // 66. Static archetype ECS schedule soundness and residual conflict freedom.
    let ecs_schedule_val = handle_verify_ecs_schedule_soundness(&serde_json::Map::new());
    let (ecs_schedule_ok, ecs_schedule_detail) = format_ecs_schedule_ci_result(&ecs_schedule_val);
    checks.push(json!({
        "name": "ecs_schedule_residual_conflict_free",
        "passed": ecs_schedule_ok,
        "detail": ecs_schedule_detail,
    }));

    // 67. GPU-resident sub-ECS 120-frame SoA ping-pong compaction soak.
    let gpu_swarm_soak_val = handle_simulate_gpu_ecs_swarm_soak(&serde_json::Map::new());
    let (gpu_swarm_soak_ok, gpu_swarm_soak_detail) =
        format_gpu_ecs_swarm_soak_ci_result(&gpu_swarm_soak_val);
    checks.push(json!({
        "name": "gpu_ecs_swarm_pingpong_compaction",
        "passed": gpu_swarm_soak_ok,
        "detail": gpu_swarm_soak_detail,
    }));

    // 68. Fixed 48 B FrameStatGpu ring and ef-gpu-arena-verifier zero-leak audit.
    let framestat_audit_val = handle_audit_gpu_ecs_framestat_ring(&serde_json::Map::new());
    let (framestat_audit_ok, framestat_audit_detail) =
        format_gpu_ecs_framestat_ci_result(&framestat_audit_val);
    checks.push(json!({
        "name": "gpu_ecs_framestat_48b_arena_audit",
        "passed": framestat_audit_ok,
        "detail": framestat_audit_detail,
    }));

    // 69. Aggregated G33 formal ECS and GPU swarms readiness report.
    let (g33_readiness_ok, g33_readiness_detail) = match (
        &ecs_schedule_val,
        &gpu_swarm_soak_val,
        &framestat_audit_val,
    ) {
        (Ok(ecs), Ok(soak), Ok(framestat)) => {
            let readiness = aggregate_g33_readiness(ecs, soak, framestat);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "ecs={}, swarm_soak={}, framestat_arena={}, det={}, blocking={}",
                readiness["ecs_verifier_ready"].as_bool().unwrap_or(false),
                readiness["gpu_swarm_soak_ready"].as_bool().unwrap_or(false),
                readiness["framestat_arena_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g33 prerequisite failed: ecs_ok={ecs_schedule_ok}, soak_ok={gpu_swarm_soak_ok}, framestat_ok={framestat_audit_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g33_formal_ecs_swarms_readiness",
        "passed": g33_readiness_ok,
        "detail": g33_readiness_detail,
    }));

    // 70. Full CR 613 / 614-616 / 727 rules parity audit across 112 fixtures.
    let full_rules_val = handle_audit_mtg_full_rules_parity(&serde_json::Map::new());
    let (full_rules_ok, full_rules_detail) = format_mtg_full_rules_ci_result(&full_rules_val);
    checks.push(json!({
        "name": "mtg_full_rules_112_fixtures",
        "passed": full_rules_ok,
        "detail": full_rules_detail,
    }));

    // 71. Playable Bevy arena vertical slice, 1,000-token swarm clarity & ECS audit.
    let playable_slice_val = handle_run_playable_arena_vertical_slice(&serde_json::Map::new());
    let (playable_slice_ok, playable_slice_detail) =
        format_playable_arena_slice_ci_result(&playable_slice_val);
    checks.push(json!({
        "name": "playable_arena_slice_and_swarms",
        "passed": playable_slice_ok,
        "detail": playable_slice_detail,
    }));

    // 72. Complete Book 1-5B HSR story campaign (51 acts, 416 cards, Spoiler Firewall & voice gate).
    let story_campaign_val = handle_audit_hsr_story_campaign_complete(&serde_json::Map::new());
    let (story_campaign_ok, story_campaign_detail) =
        format_hsr_story_campaign_ci_result(&story_campaign_val);
    checks.push(json!({
        "name": "hsr_story_51_acts_spoiler_and_voice",
        "passed": story_campaign_ok,
        "detail": story_campaign_detail,
    }));

    // 73. Aggregated G34 full rules, playable arena slice & complete campaign readiness.
    let (g34_readiness_ok, g34_readiness_detail) = match (
        &full_rules_val,
        &playable_slice_val,
        &story_campaign_val,
    ) {
        (Ok(rules), Ok(slice), Ok(campaign)) => {
            let readiness = aggregate_g34_readiness(rules, slice, campaign);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "rules={}, slice={}, campaign={}, det={}, blocking={}",
                readiness["rules_parity_ready"].as_bool().unwrap_or(false),
                readiness["playable_slice_ready"].as_bool().unwrap_or(false),
                readiness["story_campaign_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g34 prerequisite failed: rules_ok={full_rules_ok}, slice_ok={playable_slice_ok}, campaign_ok={story_campaign_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g34_full_rules_and_campaign_readiness",
        "passed": g34_readiness_ok,
        "detail": g34_readiness_detail,
    }));

    // 74. 6-mode playable shell launcher, SaveProfileV1 recovery & unified input routing.
    let playable_shell_val = handle_run_playable_shell_showcase(&serde_json::Map::new());
    let (playable_shell_ok, playable_shell_detail) =
        format_playable_shell_ci_result(&playable_shell_val);
    checks.push(json!({
        "name": "playable_shell_6_modes_and_save_recovery",
        "passed": playable_shell_ok,
        "detail": playable_shell_detail,
    }));

    // 75. Exact CR 616 replacement DAG solver (Doubling Season + Hardened Scales).
    let exact_dag_val = handle_verify_exact_replacement_dag(&serde_json::Map::new());
    let (exact_dag_ok, exact_dag_detail) = format_exact_replacement_dag_ci_result(&exact_dag_val);
    checks.push(json!({
        "name": "exact_cr616_replacement_dag_solver",
        "passed": exact_dag_ok,
        "detail": exact_dag_detail,
    }));

    // 76. G35 formal verification expansion (15 Kani in ef-formal-proofs, 12 Loom / 7 async).
    let g35_formal_val = handle_audit_g35_formal_expansion(&serde_json::Map::new());
    let (g35_formal_ok, g35_formal_detail) = format_g35_formal_expansion_ci_result(&g35_formal_val);
    checks.push(json!({
        "name": "g35_formal_expansion_kani15_loom12",
        "passed": g35_formal_ok,
        "detail": g35_formal_detail,
    }));

    // 77. Aggregated G35 clap shell, exact replacement DAG & formal expansion readiness.
    let (g35_readiness_ok, g35_readiness_detail) = match (
        &playable_shell_val,
        &exact_dag_val,
        &g35_formal_val,
    ) {
        (Ok(shell), Ok(dag), Ok(expansion)) => {
            let readiness = aggregate_g35_readiness(shell, dag, expansion);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "shell={}, exact_dag={}, formal_expansion={}, det={}, blocking={}",
                readiness["playable_shell_ready"].as_bool().unwrap_or(false),
                readiness["exact_dag_ready"].as_bool().unwrap_or(false),
                readiness["formal_expansion_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g35 prerequisite failed: shell_ok={playable_shell_ok}, exact_dag_ok={exact_dag_ok}, formal_ok={g35_formal_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g35_clap_shell_and_exact_dag_readiness",
        "passed": g35_readiness_ok,
        "detail": g35_readiness_detail,
    }));

    // 78. G36 interactive 6-mode duel showcase & SaveProfileV1 replay determinism.
    let interactive_duel_val = handle_run_interactive_duel_showcase(&serde_json::Map::new());
    let (interactive_duel_ok, interactive_duel_detail) =
        format_interactive_duel_ci_result(&interactive_duel_val);
    checks.push(json!({
        "name": "g36_interactive_duel_6_modes",
        "passed": interactive_duel_ok,
        "detail": interactive_duel_detail,
    }));

    // 79. G36 live Bevy 0.20.1 window bridge showcase (AccessKit, 5 input families, 0 ms skip).
    let window_bridge_val = handle_run_live_window_bridge_showcase(&serde_json::Map::new());
    let (window_bridge_ok, window_bridge_detail) =
        format_live_window_bridge_ci_result(&window_bridge_val);
    checks.push(json!({
        "name": "g36_live_window_bridge_bevy020",
        "passed": window_bridge_ok,
        "detail": window_bridge_detail,
    }));

    // 80. G36 6-scene GPU offscreen compute & hosiery PSR audit (zero leaked bytes, CI-safe).
    let gpu_6_scenes_val = handle_audit_gpu_offscreen_6_scenes(&serde_json::Map::new());
    let (gpu_6_scenes_ok, gpu_6_scenes_detail) =
        format_gpu_offscreen_6_scenes_ci_result(&gpu_6_scenes_val);
    checks.push(json!({
        "name": "g36_gpu_offscreen_6_scenes_zero_leaks",
        "passed": gpu_6_scenes_ok,
        "detail": gpu_6_scenes_detail,
    }));

    // 81. Aggregated G36 interactive playable & GPU compute readiness.
    let (g36_readiness_ok, g36_readiness_detail) = match (
        &interactive_duel_val,
        &window_bridge_val,
        &gpu_6_scenes_val,
    ) {
        (Ok(duel), Ok(bridge), Ok(gpu6)) => {
            let readiness = aggregate_g36_readiness(duel, bridge, gpu6);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "duel={}, bridge={}, gpu_6_scenes={}, det={}, blocking={}",
                readiness["interactive_duel_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["live_window_bridge_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["gpu_offscreen_6_scenes_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g36 prerequisite failed: duel_ok={interactive_duel_ok}, bridge_ok={window_bridge_ok}, gpu6_ok={gpu_6_scenes_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g36_interactive_playable_and_gpu_compute_readiness",
        "passed": g36_readiness_ok,
        "detail": g36_readiness_detail,
    }));

    // 82. G37 framed 4p Commander/PvPvE net transport, reconnect catch-up & chaos soak.
    let net_transport_val = handle_run_net_transport_showcase(&serde_json::Map::new());
    let (net_transport_ok, net_transport_detail) =
        format_net_transport_ci_result(&net_transport_val);
    checks.push(json!({
        "name": "g37_net_transport_4p_and_chaos_soak",
        "passed": net_transport_ok,
        "detail": net_transport_detail,
    }));

    // 83. G37 offline HOYO-MiX & Voicebox audio playback bridge (WAV + Commercial fallback).
    let audio_playback_val = handle_run_audio_playback_bridge_showcase(&serde_json::Map::new());
    let (audio_playback_ok, audio_playback_detail) =
        format_audio_playback_bridge_ci_result(&audio_playback_val);
    checks.push(json!({
        "name": "g37_audio_playback_bridge_wav_and_gate",
        "passed": audio_playback_ok,
        "detail": audio_playback_detail,
    }));

    // 84. G37 Formal Proof Ratchet III (26 Kani / 44 Verus / 67 Lean 4.35.0 theorems).
    let fv3_val = handle_audit_formal_ratchet_3(&serde_json::Map::new());
    let (fv3_ok, fv3_detail) = format_formal_ratchet_3_ci_result(&fv3_val);
    checks.push(json!({
        "name": "g37_formal_ratchet_3_kani26_verus44_lean67",
        "passed": fv3_ok,
        "detail": fv3_detail,
    }));

    // 85. Aggregated G37 live multiplayer, audio playback bridge & FV3 readiness.
    let (g37_readiness_ok, g37_readiness_detail) = match (
        &net_transport_val,
        &audio_playback_val,
        &fv3_val,
    ) {
        (Ok(net), Ok(audio), Ok(fv3)) => {
            let readiness = aggregate_g37_readiness(net, audio, fv3);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "net={}, audio={}, fv3={}, det={}, blocking={}",
                readiness["net_transport_ready"].as_bool().unwrap_or(false),
                readiness["audio_playback_bridge_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["formal_ratchet_3_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g37 prerequisite failed: net_ok={net_transport_ok}, audio_ok={audio_playback_ok}, fv3_ok={fv3_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g37_multiplayer_audio_fv3_readiness",
        "passed": g37_readiness_ok,
        "detail": g37_readiness_detail,
    }));

    // 86. G38 28,000-card 23-layout offline catalog audit and coverage ratchet.
    let catalog_28k_val = handle_run_28k_catalog_audit_showcase(&serde_json::Map::new());
    let (catalog_28k_ok, catalog_28k_detail) = format_28k_catalog_ci_result(&catalog_28k_val);
    checks.push(json!({
        "name": "g38_28k_catalog_audit_and_ratchet",
        "passed": catalog_28k_ok,
        "detail": catalog_28k_detail,
    }));

    // 87. G38 4-platform release packager, FIPS 180-4 SHA-256, and SPDX SBOM showcase.
    let release_packager_val = handle_run_release_packager_showcase(&serde_json::Map::new());
    let (release_packager_ok, release_packager_detail) =
        format_release_packager_ci_result(&release_packager_val);
    checks.push(json!({
        "name": "g38_release_packager_4platform_sbom",
        "passed": release_packager_ok,
        "detail": release_packager_detail,
    }));

    // 88. G38 5-profile desktop and Wasm (/elysianfields) launch profile runner.
    let desktop_wasm_runner_val = handle_run_desktop_wasm_runner_showcase(&serde_json::Map::new());
    let (desktop_wasm_runner_ok, desktop_wasm_runner_detail) =
        format_desktop_wasm_runner_ci_result(&desktop_wasm_runner_val);
    checks.push(json!({
        "name": "g38_desktop_wasm_runner_5profiles",
        "passed": desktop_wasm_runner_ok,
        "detail": desktop_wasm_runner_detail,
    }));

    // 89. Aggregated G38 28k catalog, release packager & desktop/Wasm runner readiness.
    let (g38_readiness_ok, g38_readiness_detail) = match (
        &catalog_28k_val,
        &release_packager_val,
        &desktop_wasm_runner_val,
    ) {
        (Ok(catalog), Ok(packager), Ok(runner)) => {
            let readiness = aggregate_g38_readiness(catalog, packager, runner);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "catalog={}, packager={}, runner={}, det={}, blocking={}",
                readiness["catalog_28k_ready"].as_bool().unwrap_or(false),
                readiness["release_packager_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["desktop_wasm_runner_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g38 prerequisite failed: catalog_ok={catalog_28k_ok}, packager_ok={release_packager_ok}, runner_ok={desktop_wasm_runner_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g38_catalog_packaging_runner_readiness",
        "passed": g38_readiness_ok,
        "detail": g38_readiness_detail,
    }));

    // 90. G39 live AI director showcase across 5 difficulty tiers with explainability.
    let live_ai_director_val = handle_run_live_ai_director_showcase(&serde_json::Map::new());
    let (live_ai_director_ok, live_ai_director_detail) =
        format_live_ai_director_ci_result(&live_ai_director_val);
    checks.push(json!({
        "name": "g39_live_ai_director_5tiers_and_explain",
        "passed": live_ai_director_ok,
        "detail": live_ai_director_detail,
    }));

    // 91. G39 8-player Booster Draft, 6-pack Sealed Pool & HSR Planar Expansion draft.
    let draft_sealed_val = handle_run_draft_sealed_showcase(&serde_json::Map::new());
    let (draft_sealed_ok, draft_sealed_detail) = format_draft_sealed_ci_result(&draft_sealed_val);
    checks.push(json!({
        "name": "g39_draft_8p_and_sealed_6pack",
        "passed": draft_sealed_ok,
        "detail": draft_sealed_detail,
    }));

    // 92. G39 ranked season ops, Glicko-2, matchmaking & offline telemetry rollup.
    let ranked_season_ops_val = handle_run_ranked_season_ops_showcase(&serde_json::Map::new());
    let (ranked_season_ops_ok, ranked_season_ops_detail) =
        format_ranked_season_ops_ci_result(&ranked_season_ops_val);
    checks.push(json!({
        "name": "g39_ranked_season_ops_and_telemetry",
        "passed": ranked_season_ops_ok,
        "detail": ranked_season_ops_detail,
    }));

    // 93. Aggregated G39 live AI director, draft/sealed & ranked season ops readiness.
    let (g39_readiness_ok, g39_readiness_detail) = match (
        &live_ai_director_val,
        &draft_sealed_val,
        &ranked_season_ops_val,
    ) {
        (Ok(ai), Ok(draft), Ok(ranked)) => {
            let readiness = aggregate_g39_readiness(ai, draft, ranked);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "ai={}, draft={}, ranked={}, det={}, blocking={}",
                readiness["live_ai_director_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["draft_sealed_ready"].as_bool().unwrap_or(false),
                readiness["ranked_season_ops_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g39 prerequisite failed: ai_ok={live_ai_director_ok}, draft_ok={draft_sealed_ok}, ranked_ok={ranked_season_ops_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g39_ai_draft_ranked_readiness",
        "passed": g39_readiness_ok,
        "detail": g39_readiness_detail,
    }));

    // 94. G40 RTX 4090 / CPU fallback Scenes 7 & 8 XPBD cloth and LSS hair compute.
    let gpu_cloth_hair_val = handle_run_gpu_cloth_hair_showcase(&serde_json::Map::new());
    let (gpu_cloth_hair_ok, gpu_cloth_hair_detail) =
        format_gpu_cloth_hair_ci_result(&gpu_cloth_hair_val);
    checks.push(json!({
        "name": "g40_gpu_cloth_hair_scenes7_8",
        "passed": gpu_cloth_hair_ok,
        "detail": gpu_cloth_hair_detail,
    }));

    // 95. G40 declarative Asset Studio CLI bridge workflow showcase.
    let studio_cli_bridge_val = handle_run_studio_cli_bridge_showcase(&serde_json::Map::new());
    let (studio_cli_bridge_ok, studio_cli_bridge_detail) =
        format_studio_cli_bridge_ci_result(&studio_cli_bridge_val);
    checks.push(json!({
        "name": "g40_studio_cli_bridge_workflow",
        "passed": studio_cli_bridge_ok,
        "detail": studio_cli_bridge_detail,
    }));

    // 96. G40 Formal Proof Ratchet IV summary (kani>=30, verus>=54/88 VCs, lean>=84, 0 escapes).
    let g40_fv4_val = handle_check_g40_formal_ratchet_iv_summary(&serde_json::Map::new());
    let (g40_fv4_ok, g40_fv4_detail) = format_g40_fv4_ci_result(&g40_fv4_val);
    checks.push(json!({
        "name": "g40_formal_ratchet_4_kani30_verus54_lean84",
        "passed": g40_fv4_ok,
        "detail": g40_fv4_detail,
    }));

    // 97. Aggregated G40 cloth/hair compute, Asset Studio CLI bridge & Formal Proof Ratchet IV readiness.
    let (g40_readiness_ok, g40_readiness_detail) = match (
        &gpu_cloth_hair_val,
        &studio_cli_bridge_val,
        &g40_fv4_val,
    ) {
        (Ok(gpu), Ok(studio), Ok(fv4)) => {
            let readiness = aggregate_g40_readiness(gpu, studio, fv4);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "gpu={}, studio={}, fv4={}, det={}, blocking={}",
                readiness["gpu_cloth_hair_ready"].as_bool().unwrap_or(false),
                readiness["studio_cli_bridge_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["formal_ratchet_iv_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g40 prerequisite failed: gpu_ok={gpu_cloth_hair_ok}, studio_ok={studio_cli_bridge_ok}, fv4_ok={g40_fv4_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g40_cloth_studio_fv4_readiness",
        "passed": g40_readiness_ok,
        "detail": g40_readiness_detail,
    }));

    // 98. G41 offline Commander deck harvester showcase (Moxfield/Archidekt/EDHREC/Spellbook).
    let g41_harvester_val = handle_run_deck_harvester_showcase(&serde_json::Map::new());
    let (g41_harvester_ok, g41_harvester_detail) =
        format_g41_harvester_ci_result(&g41_harvester_val);
    checks.push(json!({
        "name": "g41_commander_deck_harvester",
        "passed": g41_harvester_ok,
        "detail": g41_harvester_detail,
    }));

    // 99. G41 XMage Java DSL transpiler & multi-log differential oracle showcase.
    let g41_oracle_val = handle_run_xmage_log_oracle_showcase(&serde_json::Map::new());
    let (g41_oracle_ok, g41_oracle_detail) = format_g41_oracle_ci_result(&g41_oracle_val);
    checks.push(json!({
        "name": "g41_xmage_log_oracle",
        "passed": g41_oracle_ok,
        "detail": g41_oracle_detail,
    }));

    // 100. G41 28,000+ full-card Commander set-cover, pairwise t=2 & ratchet showcase.
    let g41_corpus_val = handle_run_full_card_commander_corpus_showcase(&serde_json::Map::new());
    let (g41_corpus_ok, g41_corpus_detail) = format_g41_corpus_ci_result(&g41_corpus_val);
    checks.push(json!({
        "name": "g41_full_card_commander_corpus",
        "passed": g41_corpus_ok,
        "detail": g41_corpus_detail,
    }));

    // 101. Aggregated G41 Commander corpus & differential log oracle readiness.
    let (g41_readiness_ok, g41_readiness_detail) = match (
        &g41_harvester_val,
        &g41_oracle_val,
        &g41_corpus_val,
    ) {
        (Ok(harvester), Ok(oracle), Ok(corpus)) => {
            let readiness = aggregate_g41_readiness(harvester, oracle, corpus);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "harvester={}, oracle={}, corpus={}, det={}, blocking={}",
                readiness["deck_harvester_ready"].as_bool().unwrap_or(false),
                readiness["xmage_log_oracle_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["full_corpus_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g41 prerequisite failed: harvester_ok={g41_harvester_ok}, oracle_ok={g41_oracle_ok}, corpus_ok={g41_corpus_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g41_commander_corpus_readiness",
        "passed": g41_readiness_ok,
        "detail": g41_readiness_detail,
    }));

    // 102. G42 authoritative 4-6p Commander pod server showcase.
    let g42_pod_val = handle_run_multiplayer_pod_server_showcase(&serde_json::Map::new());
    let (g42_pod_ok, g42_pod_detail) = format_g42_pod_ci_result(&g42_pod_val);
    checks.push(json!({
        "name": "g42_multiplayer_pod_server",
        "passed": g42_pod_ok,
        "detail": g42_pod_detail,
    }));

    // 103. G42 3D VBAP 5.1 + Woodworth ITD spatial audio director showcase.
    let g42_audio_val = handle_run_spatial_audio_director_showcase(&serde_json::Map::new());
    let (g42_audio_ok, g42_audio_detail) = format_g42_audio_ci_result(&g42_audio_val);
    checks.push(json!({
        "name": "g42_spatial_audio_director",
        "passed": g42_audio_ok,
        "detail": g42_audio_detail,
    }));

    // 104. G42 versioned replay theater format (EFRP) showcase.
    let g42_replay_val = handle_run_replay_theater_showcase(&serde_json::Map::new());
    let (g42_replay_ok, g42_replay_detail) = format_g42_replay_ci_result(&g42_replay_val);
    checks.push(json!({
        "name": "g42_replay_theater_format",
        "passed": g42_replay_ok,
        "detail": g42_replay_detail,
    }));

    // 105. Aggregated G42 multiplayer pod server, spatial audio & replay readiness.
    let (g42_readiness_ok, g42_readiness_detail) = match (
        &g42_pod_val,
        &g42_audio_val,
        &g42_replay_val,
    ) {
        (Ok(pod), Ok(audio), Ok(replay)) => {
            let readiness = aggregate_g42_readiness(pod, audio, replay);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "pod={}, audio={}, replay={}, det={}, blocking={}",
                readiness["pod_server_ready"].as_bool().unwrap_or(false),
                readiness["spatial_audio_ready"].as_bool().unwrap_or(false),
                readiness["replay_theater_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g42 prerequisite failed: pod_ok={g42_pod_ok}, audio_ok={g42_audio_ok}, replay_ok={g42_replay_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g42_pod_audio_replay_readiness",
        "passed": g42_readiness_ok,
        "detail": g42_readiness_detail,
    }));

    // 106. G43 RTX 4090 / CPU fallback Scenes 9 & 10 path-traced tabletop & hosiery optics II.
    let g43_pathtrace_val = handle_run_gpu_pathtrace_tabletop_showcase(&serde_json::Map::new());
    let (g43_pathtrace_ok, g43_pathtrace_detail) =
        format_g43_pathtrace_ci_result(&g43_pathtrace_val);
    checks.push(json!({
        "name": "g43_gpu_pathtrace_tabletop_scenes9_10",
        "passed": g43_pathtrace_ok,
        "detail": g43_pathtrace_detail,
    }));

    // 107. G43 vendor-agnostic upscaler & frame-generation bridge showcase.
    let g43_upscaler_val = handle_run_upscaler_framegen_showcase(&serde_json::Map::new());
    let (g43_upscaler_ok, g43_upscaler_detail) = format_g43_upscaler_ci_result(&g43_upscaler_val);
    checks.push(json!({
        "name": "g43_upscaler_framegen_bridge",
        "passed": g43_upscaler_ok,
        "detail": g43_upscaler_detail,
    }));

    // 108. G43 VRM summon rig, spring-bone, and hosiery/foil material bridge showcase.
    let g43_vrm_val = handle_run_vrm_summon_rig_showcase(&serde_json::Map::new());
    let (g43_vrm_ok, g43_vrm_detail) = format_g43_vrm_ci_result(&g43_vrm_val);
    checks.push(json!({
        "name": "g43_vrm_summon_rig_bridge",
        "passed": g43_vrm_ok,
        "detail": g43_vrm_detail,
    }));

    // 109. Aggregated G43 pathtrace tabletop, upscaler/frame-gen & VRM summon rig readiness.
    let (g43_readiness_ok, g43_readiness_detail) = match (
        &g43_pathtrace_val,
        &g43_upscaler_val,
        &g43_vrm_val,
    ) {
        (Ok(pathtrace), Ok(upscaler), Ok(vrm)) => {
            let readiness = aggregate_g43_readiness(pathtrace, upscaler, vrm);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "pathtrace={}, upscaler={}, vrm={}, det={}, blocking={}",
                readiness["pathtrace_tabletop_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["upscaler_framegen_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["vrm_summon_rig_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g43 prerequisite failed: pathtrace_ok={g43_pathtrace_ok}, upscaler_ok={g43_upscaler_ok}, vrm_ok={g43_vrm_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g43_pathtrace_upscaler_vrm_readiness",
        "passed": g43_readiness_ok,
        "detail": g43_readiness_detail,
    }));

    // 110. G44 deterministic Oracle rule compiler showcase & catalog-scale corpus audit.
    let g44_oracle_val = handle_run_oracle_rule_compiler_showcase(&serde_json::Map::new());
    let (g44_oracle_ok, g44_oracle_detail) = format_g44_oracle_compiler_ci_result(&g44_oracle_val);
    checks.push(json!({
        "name": "g44_oracle_rule_compiler_showcase",
        "passed": g44_oracle_ok,
        "detail": g44_oracle_detail,
    }));

    // 111. G44 1,000-pod headless multiplayer Commander chaos simulator showcase.
    let g44_chaos_val = handle_run_commander_chaos_sim_showcase(&serde_json::Map::new());
    let (g44_chaos_ok, g44_chaos_detail) = format_g44_chaos_sim_ci_result(&g44_chaos_val);
    checks.push(json!({
        "name": "g44_commander_chaos_sim_1000_pods",
        "passed": g44_chaos_ok,
        "detail": g44_chaos_detail,
    }));

    // 112. G44 Formal Proof Ratchet V summary (kani>=34, verus>=66, lean>=105, 0 escapes).
    let g44_fv5_val = handle_check_g44_formal_ratchet_v_summary(&serde_json::Map::new());
    let (g44_fv5_ok, g44_fv5_detail) = format_g44_fv5_ci_result(&g44_fv5_val);
    checks.push(json!({
        "name": "g44_formal_ratchet_5_kani34_verus66_lean105",
        "passed": g44_fv5_ok,
        "detail": g44_fv5_detail,
    }));

    // 113. Aggregated G44 Oracle rule compiler, chaos simulator & Formal Proof Ratchet V readiness.
    let (g44_readiness_ok, g44_readiness_detail) = match (
        &g44_oracle_val,
        &g44_chaos_val,
        &g44_fv5_val,
    ) {
        (Ok(oracle), Ok(chaos), Ok(fv5)) => {
            let readiness = aggregate_g44_readiness(oracle, chaos, fv5);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "oracle={}, chaos={}, fv5={}, det={}, blocking={}",
                readiness["oracle_compiler_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["chaos_simulator_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["formal_ratchet_v_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g44 prerequisite failed: oracle_ok={g44_oracle_ok}, chaos_ok={g44_chaos_ok}, fv5_ok={g44_fv5_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g44_oracle_chaos_fv5_readiness",
        "passed": g44_readiness_ok,
        "detail": g44_readiness_detail,
    }));

    // 114. G45 tabletop HUD UX showcase (1,024-token lossless grouping, auto-tapper, LIFO stack hints).
    let g45_hud_val = handle_run_tabletop_hud_ux_showcase(&serde_json::Map::new());
    let (g45_hud_ok, g45_hud_detail) = format_g45_tabletop_hud_ci_result(&g45_hud_val);
    checks.push(json!({
        "name": "g45_tabletop_hud_ux_showcase",
        "passed": g45_hud_ok,
        "detail": g45_hud_detail,
    }));

    // 115. G45 tutorial campaign coach showcase (5 lessons / 20 steps, hints, undo, save).
    let g45_coach_val = handle_run_tutorial_campaign_coach_showcase(&serde_json::Map::new());
    let (g45_coach_ok, g45_coach_detail) = format_g45_tutorial_coach_ci_result(&g45_coach_val);
    checks.push(json!({
        "name": "g45_tutorial_campaign_coach_showcase",
        "passed": g45_coach_ok,
        "detail": g45_coach_detail,
    }));

    // 116. G45 offline 5-source corpus ingestor bridge showcase (SHA-256 bundle & diff guard).
    let g45_corpus_val = handle_run_corpus_ingestor_bridge_showcase(&serde_json::Map::new());
    let (g45_corpus_ok, g45_corpus_detail) = format_g45_corpus_ingestor_ci_result(&g45_corpus_val);
    checks.push(json!({
        "name": "g45_corpus_ingestor_bridge_showcase",
        "passed": g45_corpus_ok,
        "detail": g45_corpus_detail,
    }));

    // 117. Aggregated G45 tabletop HUD UX, tutorial coach & corpus ingestor bridge readiness.
    let (g45_readiness_ok, g45_readiness_detail) = match (
        &g45_hud_val,
        &g45_coach_val,
        &g45_corpus_val,
    ) {
        (Ok(hud), Ok(coach), Ok(corpus)) => {
            let readiness = aggregate_g45_readiness(hud, coach, corpus);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "hud={}, coach={}, corpus={}, det={}, blocking={}",
                readiness["tabletop_hud_ux_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["tutorial_coach_ready"].as_bool().unwrap_or(false),
                readiness["corpus_bridge_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g45 prerequisite failed: hud_ok={g45_hud_ok}, coach_ok={g45_coach_ok}, corpus_ok={g45_corpus_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g45_hud_coach_corpus_readiness",
        "passed": g45_readiness_ok,
        "detail": g45_readiness_detail,
    }));

    // 118. G46 dual-format HSR-MD Stage3D compiler showcase (Spoiler Firewall, Commercial gate, 0 ms skip).
    let g46_hsrmd_val = handle_run_hsrmd_stage_compiler_showcase(&serde_json::Map::new());
    let (g46_hsrmd_ok, g46_hsrmd_detail) = format_g46_hsrmd_compiler_ci_result(&g46_hsrmd_val);
    checks.push(json!({
        "name": "g46_hsrmd_stage_compiler_showcase",
        "passed": g46_hsrmd_ok,
        "detail": g46_hsrmd_detail,
    }));

    // 119. G46 calibre-studio audiobook cast export showcase (narrator lock, Commercial gate, SHA-256).
    let g46_audio_val = handle_run_audiobook_cast_export_showcase(&serde_json::Map::new());
    let (g46_audio_ok, g46_audio_detail) = format_g46_audiobook_export_ci_result(&g46_audio_val);
    checks.push(json!({
        "name": "g46_audiobook_cast_export_showcase",
        "passed": g46_audio_ok,
        "detail": g46_audio_detail,
    }));

    // 120. G46 Inscryption-style 6-node genre transition bridge showcase (rollback, dormant Clinic isolation).
    let g46_genre_val = handle_run_inscryption_genre_bridge_showcase(&serde_json::Map::new());
    let (g46_genre_ok, g46_genre_detail) = format_g46_genre_bridge_ci_result(&g46_genre_val);
    checks.push(json!({
        "name": "g46_inscryption_genre_bridge_showcase",
        "passed": g46_genre_ok,
        "detail": g46_genre_detail,
    }));

    // 121. Aggregated G46 HSR-MD Stage3D compiler, audiobook cast export & Inscryption genre bridge readiness.
    let (g46_readiness_ok, g46_readiness_detail) = match (
        &g46_hsrmd_val,
        &g46_audio_val,
        &g46_genre_val,
    ) {
        (Ok(hsrmd), Ok(audio), Ok(genre)) => {
            let readiness = aggregate_g46_readiness(hsrmd, audio, genre);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "hsrmd={}, audio={}, genre={}, det={}, blocking={}",
                readiness["hsrmd_stage_compiler_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["audiobook_cast_export_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["genre_bridge_ready"].as_bool().unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g46 prerequisite failed: hsrmd_ok={g46_hsrmd_ok}, audio_ok={g46_audio_ok}, genre_ok={g46_genre_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g46_hsrmd_audiobook_genre_readiness",
        "passed": g46_readiness_ok,
        "detail": g46_readiness_detail,
    }));

    // 122. G47 holographic summon director showcase (5 tiers x 3 modes, safe zones, 0 ms skip parity).
    let g47_dir_val = handle_run_holo_summon_director_showcase(&serde_json::Map::new());
    let (g47_dir_ok, g47_dir_detail) = format_g47_holo_director_ci_result(&g47_dir_val);
    checks.push(json!({
        "name": "g47_holo_summon_director_showcase",
        "passed": g47_dir_ok,
        "detail": g47_dir_detail,
    }));

    // 123. G47 GPU Scene 11 volumetric holographic summon showcase (live GPU or skipped_no_adapter fallback).
    let g47_gpu_val = handle_run_gpu_holo_summon_showcase(&serde_json::Map::new());
    let (g47_gpu_ok, g47_gpu_detail) = format_g47_gpu_holo_ci_result(&g47_gpu_val);
    checks.push(json!({
        "name": "g47_gpu_holo_summon_showcase",
        "passed": g47_gpu_ok,
        "detail": g47_gpu_detail,
    }));

    // 124. G47 dynamic board clarity governor showcase (hitboxes, WCAG halos, 4p arrows, occlusion, <= 600 ms storm).
    let g47_clarity_val = handle_run_board_clarity_governor_showcase(&serde_json::Map::new());
    let (g47_clarity_ok, g47_clarity_detail) = format_g47_board_clarity_ci_result(&g47_clarity_val);
    checks.push(json!({
        "name": "g47_board_clarity_governor_showcase",
        "passed": g47_clarity_ok,
        "detail": g47_clarity_detail,
    }));

    // 125. Aggregated G47 holographic summon director, Scene 11 GPU render & board clarity governor readiness.
    let (g47_readiness_ok, g47_readiness_detail) = match (
        &g47_dir_val,
        &g47_gpu_val,
        &g47_clarity_val,
    ) {
        (Ok(dir), Ok(gpu), Ok(clarity)) => {
            let readiness = aggregate_g47_readiness(dir, gpu, clarity);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "director={}, scene11={}, clarity={}, det={}, blocking={}",
                readiness["holo_summon_director_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["gpu_holo_summon_render_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["board_clarity_governor_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g47 prerequisite failed: dir_ok={g47_dir_ok}, gpu_ok={g47_gpu_ok}, clarity_ok={g47_clarity_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g47_holo_summon_clarity_readiness",
        "passed": g47_readiness_ok,
        "detail": g47_readiness_detail,
    }));

    // 126. G48 deep nested CR 727 recursive subgame engine showcase (depths 0..=4, scope isolation, wish boundary).
    let g48_subgame_val = handle_run_recursive_subgame_showcase(&serde_json::Map::new());
    let (g48_subgame_ok, g48_subgame_detail) =
        format_g48_recursive_subgame_ci_result(&g48_subgame_val);
    checks.push(json!({
        "name": "g48_recursive_subgame_showcase",
        "passed": g48_subgame_ok,
        "detail": g48_subgame_detail,
    }));

    // 127. G48 full CR 613.1-613.11 / CR 613.8 layer dependency solver showcase (15 judge fixtures).
    let g48_layer_val = handle_run_layer_dependency_solver_showcase(&serde_json::Map::new());
    let (g48_layer_ok, g48_layer_detail) = format_g48_layer_dependency_ci_result(&g48_layer_val);
    checks.push(json!({
        "name": "g48_layer_dependency_solver_showcase",
        "passed": g48_layer_ok,
        "detail": g48_layer_detail,
    }));

    // 128. G48 cross-card wild-card Commander permutation matrix showcase (t=2 / t=3, 3 oracles, ratchet).
    let g48_perm_val = handle_run_commander_permutation_matrix_showcase(&serde_json::Map::new());
    let (g48_perm_ok, g48_perm_detail) = format_g48_permutation_matrix_ci_result(&g48_perm_val);
    checks.push(json!({
        "name": "g48_commander_permutation_matrix_showcase",
        "passed": g48_perm_ok,
        "detail": g48_perm_detail,
    }));

    // 129. Aggregated G48 recursive subgames, layer dependency solver & permutation matrix readiness.
    let (g48_readiness_ok, g48_readiness_detail) = match (
        &g48_subgame_val,
        &g48_layer_val,
        &g48_perm_val,
    ) {
        (Ok(subgame), Ok(layer), Ok(perm)) => {
            let readiness = aggregate_g48_readiness(subgame, layer, perm);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "subgame={}, layer={}, perm={}, det={}, blocking={}",
                readiness["recursive_subgame_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["layer_dependency_solver_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["permutation_matrix_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g48 prerequisite failed: subgame_ok={g48_subgame_ok}, layer_ok={g48_layer_ok}, perm_ok={g48_perm_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g48_recursive_layers_permutations_readiness",
        "passed": g48_readiness_ok,
        "detail": g48_readiness_detail,
    }));

    // 130. G49 Divergent Universe 12-Path equations, curios, occurrences & Ascension A0-A20 showcase.
    let g49_divergent_val =
        handle_run_divergent_universe_equations_showcase(&serde_json::Map::new());
    let (g49_divergent_ok, g49_divergent_detail) =
        format_g49_divergent_equations_ci_result(&g49_divergent_val);
    checks.push(json!({
        "name": "g49_divergent_universe_equations_showcase",
        "passed": g49_divergent_ok,
        "detail": g49_divergent_detail,
    }));

    // 131. G49 Currency Wars conserved integer market, Star-Merge, Bonds & blind auction showcase.
    let g49_market_val = handle_run_currency_wars_market_showcase(&serde_json::Map::new());
    let (g49_market_ok, g49_market_detail) = format_g49_currency_market_ci_result(&g49_market_val);
    checks.push(json!({
        "name": "g49_currency_wars_market_showcase",
        "passed": g49_market_ok,
        "detail": g49_market_detail,
    }));

    // 132. G49 Trashy Raccoon 1v3 betrayal director & 200-raid fairness soak showcase.
    let g49_raccoon_val = handle_run_raccoon_betrayal_director_showcase(&serde_json::Map::new());
    let (g49_raccoon_ok, g49_raccoon_detail) =
        format_g49_raccoon_director_ci_result(&g49_raccoon_val);
    checks.push(json!({
        "name": "g49_raccoon_betrayal_director_showcase",
        "passed": g49_raccoon_ok,
        "detail": g49_raccoon_detail,
    }));

    // 133. Aggregated G49 Divergent Universe equations, Currency Wars market & Trashy Raccoon director readiness.
    let (g49_readiness_ok, g49_readiness_detail) = match (
        &g49_divergent_val,
        &g49_market_val,
        &g49_raccoon_val,
    ) {
        (Ok(divergent), Ok(market), Ok(raccoon)) => {
            let readiness = aggregate_g49_readiness(divergent, market, raccoon);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "divergent={}, market={}, raccoon={}, det={}, blocking={}",
                readiness["divergent_equations_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["currency_wars_market_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["raccoon_betrayal_director_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g49 prerequisite failed: divergent_ok={g49_divergent_ok}, market_ok={g49_market_ok}, raccoon_ok={g49_raccoon_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g49_divergent_currency_raccoon_readiness",
        "passed": g49_readiness_ok,
        "detail": g49_readiness_detail,
    }));

    // 134. G50 Formal Proof Ratchet VI (FV6: 38 Kani / 76 Verus / 123 Lean / 15 Loom / 10 async).
    let g50_fv6_val = handle_run_formal_ratchet_vi_showcase(&serde_json::Map::new());
    let (g50_fv6_ok, g50_fv6_detail) = format_g50_fv6_ci_result(&g50_fv6_val);
    checks.push(json!({
        "name": "g50_formal_ratchet_vi_showcase",
        "passed": g50_fv6_ok,
        "detail": g50_fv6_detail,
    }));

    // 135. G50 unified 3-domain differential triad harness (render, gameplay, GUI/AccessKit).
    let g50_triad_val = handle_run_diff_triad_harness_showcase(&serde_json::Map::new());
    let (g50_triad_ok, g50_triad_detail) = format_g50_triad_ci_result(&g50_triad_val);
    checks.push(json!({
        "name": "g50_diff_triad_harness_showcase",
        "passed": g50_triad_ok,
        "detail": g50_triad_detail,
    }));

    // 136. G50 end-to-end live release gate scorecard (counts, FV6, 28k corpus, packaging, voice).
    let g50_gate_val = handle_run_live_release_gate_showcase(&serde_json::Map::new());
    let (g50_gate_ok, g50_gate_detail) = format_g50_release_gate_ci_result(&g50_gate_val);
    checks.push(json!({
        "name": "g50_live_release_gate_showcase",
        "passed": g50_gate_ok,
        "detail": g50_gate_detail,
    }));

    // 137. Aggregated G50 FV6, differential triad harness & live release gate readiness.
    let (g50_readiness_ok, g50_readiness_detail) = match (
        &g50_fv6_val,
        &g50_triad_val,
        &g50_gate_val,
    ) {
        (Ok(fv6), Ok(triad), Ok(gate)) => {
            let readiness = aggregate_g50_readiness(fv6, triad, gate);
            let ok = readiness["passed"].as_bool() == Some(true);
            let detail = format!(
                "fv6={}, triad={}, release_gate={}, det={}, blocking={}",
                readiness["formal_ratchet_vi_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["diff_triad_ready"].as_bool().unwrap_or(false),
                readiness["live_release_gate_ready"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["showcase_deterministic"]
                    .as_bool()
                    .unwrap_or(false),
                readiness["blocking_issues"].as_array().map_or(0, Vec::len),
            );
            (ok, detail)
        }
        _ => (
            false,
            format!(
                "g50 prerequisite failed: fv6_ok={g50_fv6_ok}, triad_ok={g50_triad_ok}, gate_ok={g50_gate_ok}"
            ),
        ),
    };
    checks.push(json!({
        "name": "g50_formal_triad_release_gate_readiness",
        "passed": g50_readiness_ok,
        "detail": g50_readiness_detail,
    }));

    let mut perf_ok = true;
    if let Some(bp) = baseline_path.as_deref() {
        let mut metrics = BTreeMap::new();
        let _ = metrics.insert(
            "judge_20_scenarios_ms".to_owned(),
            judge_report.duration_ms as f64,
        );
        let _ = metrics.insert(
            "corpus_120_games_ms".to_owned(),
            corpus_report.duration_ms as f64,
        );
        let (ok, regs) = check_perf_baseline(bp, &metrics, DEFAULT_MAX_REGRESSION_PCT)?;
        perf_ok = ok;
        checks.push(json!({
            "name": "perf_baseline_ratchet",
            "passed": ok,
            "detail": format!("regressions={}", regs.len()),
        }));
    }

    let passed = cr_ok
        && oracle_ok
        && judge_ok
        && corpus_ok
        && asset_summary.passed
        && scene_report.valid
        && pen_ok
        && importer_lfs_ok
        && pathtrace_ok
        && rig_gizmo_ok
        && render_diff_ok
        && gameplay_diff_ok
        && gui_diff_ok
        && campaign_meta_ok
        && baker_ok
        && bulk_ok
        && lfs_golden_ok
        && tourn_scenarios_ok
        && bot_threat_ok
        && tourn_corpus_ok
        && deck_mull_ok
        && arena_ux_ok
        && match_replay_ok
        && bevy_3d_ok
        && mechanics_ok
        && lobby_ok
        && story_ok
        && audio_dir_ok
        && voice_bridge_ok
        && vfx_choreo_ok
        && roguelike_ok
        && pvpve_ok
        && meta_ok
        && card_factory_ok
        && viewport_plan_ok
        && extended_qa_ok
        && pass_descriptors_ok
        && multiset_ingest_ok
        && spectator_broadcast_ok
        && live_client_loop_ok
        && stage3d_theater_ok
        && commander_ai_playtest_ok
        && hsr_expansion_ok
        && net_session_sync_ok
        && arena_telemetry_hud_ok
        && gpu_arena_lifecycle_ok
        && formal_proofs_ok
        && loom_concurrency_ok
        && proof_ratchet_ok
        && shader_lab_ok
        && bevy_renderer_ok
        && gpu_offscreen_ok
        && g29_readiness_ok
        && ecs_schedule_ok
        && gpu_swarm_soak_ok
        && framestat_audit_ok
        && g33_readiness_ok
        && full_rules_ok
        && playable_slice_ok
        && story_campaign_ok
        && g34_readiness_ok
        && playable_shell_ok
        && exact_dag_ok
        && g35_formal_ok
        && g35_readiness_ok
        && interactive_duel_ok
        && window_bridge_ok
        && gpu_6_scenes_ok
        && g36_readiness_ok
        && catalog_28k_ok
        && release_packager_ok
        && desktop_wasm_runner_ok
        && g38_readiness_ok
        && live_ai_director_ok
        && draft_sealed_ok
        && ranked_season_ops_ok
        && g39_readiness_ok
        && gpu_cloth_hair_ok
        && studio_cli_bridge_ok
        && g40_fv4_ok
        && g40_readiness_ok
        && g41_harvester_ok
        && g41_oracle_ok
        && g41_corpus_ok
        && g41_readiness_ok
        && g42_pod_ok
        && g42_audio_ok
        && g42_replay_ok
        && g42_readiness_ok
        && g43_pathtrace_ok
        && g43_upscaler_ok
        && g43_vrm_ok
        && g43_readiness_ok
        && g44_oracle_ok
        && g44_chaos_ok
        && g44_fv5_ok
        && g44_readiness_ok
        && g45_hud_ok
        && g45_coach_ok
        && g45_corpus_ok
        && g45_readiness_ok
        && g46_hsrmd_ok
        && g46_audio_ok
        && g46_genre_ok
        && g46_readiness_ok
        && g48_subgame_ok
        && g48_layer_ok
        && g48_perm_ok
        && g48_readiness_ok
        && g50_fv6_ok
        && g50_triad_ok
        && g50_gate_ok
        && g50_readiness_ok
        && perf_ok;
    let exit_code = if passed {
        0
    } else if !hash_match {
        2
    } else if !perf_ok {
        3
    } else {
        1
    };

    Ok(json!({
        "passed": passed,
        "status": if passed { "pass" } else { "fail" },
        "exit_code": exit_code,
        "checks": checks,
        "cr_sha256": cr_sha256,
        "showcase_cards": showcase_count,
        "showcase_coverage_pct": avg_coverage,
        "judge_passed": judge_passed,
        "judge_total": judge_total,
        "games_played": corpus_report.games_played,
        "corpus_hash": corpus_report.corpus_hash,
        "corpus_hash_hex": corpus_hash_hex,
        "violations": violations,
    }))
}

pub(super) fn parse_distribution_profile(raw: &str) -> Result<DistributionProfile, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "commercial" => Ok(DistributionProfile::Commercial),
        "non_commercial" | "non-commercial" | "noncommercial" => {
            Ok(DistributionProfile::NonCommercial)
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid distribution_profile '{other}' (expected 'commercial' or 'non-commercial')"
        ))),
    }
}

pub(super) fn handle_validate_asset_manifest(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let manifest: AssetPipelineManifest =
        parse_typed_arg(map, "manifest_json", &["manifest"], "AssetPipelineManifest")?;
    let profile_raw = opt_str(map, "distribution_profile")?
        .or(opt_str(map, "profile")?)
        .unwrap_or("commercial");
    let profile = parse_distribution_profile(profile_raw)?;

    let summary = validate_asset_manifest(&manifest, profile);
    let mesh_ok = summary.mesh_reports.iter().all(|r| r.issues.is_empty());
    let atlas_ok = summary.atlas_error.is_none();
    let materials_ok = summary.material_reports.iter().all(|r| r.issues.is_empty());
    let audio_ok = summary.audio_report.passed;
    let plans_ok = summary.craft_errors.is_empty();

    Ok(json!({
        "passed": summary.passed,
        "valid": summary.passed,
        "mesh_ok": mesh_ok,
        "atlas_ok": atlas_ok,
        "materials_ok": materials_ok,
        "audio_ok": audio_ok,
        "plans_ok": plans_ok,
        "total_issues": summary.total_issues,
        "summary": summary,
    }))
}

pub(super) fn handle_inspect_scene(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let doc: EfSceneDoc = parse_typed_arg(map, "scene_json", &["scene"], "EfSceneDoc")?;
    let report = validate_scene_doc(&doc);
    let digest = compute_scene_digest(&doc);

    Ok(json!({
        "valid": report.valid,
        "schema_version": doc.schema_version,
        "scene_id": doc.scene_id,
        "title": doc.title,
        "node_count": doc.nodes.len(),
        "has_script_graph": doc.script_graph.is_some(),
        "scene_digest": digest,
        "scene_digest_hex": format!("{digest:016x}"),
        "diagnostics": report,
    }))
}

pub(super) fn handle_apply_scene_edit(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let original: EfSceneDoc = parse_typed_arg(map, "scene_json", &["scene"], "EfSceneDoc")?;
    let cmd: SceneEditCommand =
        parse_typed_arg(map, "command_json", &["command"], "SceneEditCommand")?;
    let dry_run = opt_bool(map, "dry_run", false)?;

    let mut working = original.clone();
    let mut history = SceneHistoryStack::new(DEFAULT_MAX_HISTORY_DEPTH);
    let outcome = apply_edit(&mut working, &mut history, cmd)?;
    let returned_scene = if dry_run { original } else { working };

    Ok(json!({
        "applied": !dry_run,
        "dry_run": dry_run,
        "scene_digest_before": outcome.digest_before,
        "scene_digest_before_hex": format!("{:016x}", outcome.digest_before),
        "scene_digest_after": outcome.digest_after,
        "scene_digest_after_hex": format!("{:016x}", outcome.digest_after),
        "outcome": outcome,
        "scene": returned_scene,
    }))
}

pub(super) fn handle_validate_script_graph(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let raw_val: Value = if let Some(s) = opt_str(map, "script_graph_json")? {
        serde_json::from_str(s).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid script_graph_json: {err}"))
        })?
    } else if let Some(v) = map.get("script_graph").filter(|v| !v.is_null()) {
        v.clone()
    } else if let Some(v) = map.get("graph").filter(|v| !v.is_null()) {
        v.clone()
    } else {
        return Err(EngineMcpError::InvalidParams(
            "missing required SceneScriptGraph parameter ('script_graph_json' or 'graph')"
                .to_owned(),
        ));
    };

    let graph: SceneScriptGraph =
        if let Ok(g) = serde_json::from_value::<SceneScriptGraph>(raw_val.clone()) {
            g
        } else {
            let doc: EfSceneDoc = serde_json::from_value(raw_val).map_err(|err| {
                EngineMcpError::InvalidParams(format!(
                    "payload is neither valid SceneScriptGraph nor EfSceneDoc JSON: {err}"
                ))
            })?;
            doc.script_graph.ok_or_else(|| {
                EngineMcpError::InvalidParams(
                    "supplied EfSceneDoc contains no embedded script_graph".to_owned(),
                )
            })?
        };

    let report = validate_script_graph(&graph);
    Ok(json!({
        "valid": report.valid,
        "graph_id": graph.graph_id,
        "node_count": graph.nodes.len(),
        "edge_count": graph.edges.len(),
        "topological_order": report.topo_order,
        "cycle_nodes": report.cycle_nodes,
        "issues": report.issues,
    }))
}

pub(super) fn unique_smoke_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "ef_engine_mcp_{label}_{}_{nanos}",
        std::process::id()
    ))
}
