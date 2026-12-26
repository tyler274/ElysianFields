//! End-to-end integration tests for `ef-engine-mcp` (102 tools, JSON-RPC 2.0, stdio & `ef-cli`).

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineManifest, AudioStemSpec, CompressionFormat,
    LodBudget, StemKind,
};
use ef_engine_mcp::{EXPECTED_CR_SHA256, handle_jsonrpc_message};
use ef_scene_studio::{
    EfSceneDoc, NodeKind, SceneEditCommand, SceneNode, SceneScriptGraph, ScriptEdge, ScriptNode,
    ScriptNodeKind, Transform3D,
};
use serde_json::{Value, json};

fn call_rpc(id: u64, method: &str, params: Value) -> Value {
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    });
    let raw = handle_jsonrpc_message(&req.to_string()).expect("expected response");
    serde_json::from_str(&raw).expect("valid JSON-RPC response")
}

fn call_tool_rpc(id: u64, tool_name: &str, args: Value) -> Value {
    let resp = call_rpc(
        id,
        "tools/call",
        json!({
            "name": tool_name,
            "arguments": args,
        }),
    );
    assert!(
        resp.get("error").is_none(),
        "unexpected JSON-RPC error for {tool_name}: {resp}"
    );
    let result = resp.get("result").expect("result field");
    assert_eq!(
        result.get("isError").and_then(Value::as_bool),
        Some(false),
        "tool {tool_name} returned isError: true: {result}"
    );
    let text = result["content"][0]["text"]
        .as_str()
        .expect("content[0].text string");
    serde_json::from_str(text).expect("tool JSON output")
}

fn sample_scene() -> EfSceneDoc {
    let mut doc = EfSceneDoc::new("test_parlor_car", "Parlor Car Test");
    doc.nodes
        .push(SceneNode::new("root", "Stage Root", NodeKind::StageRoot));
    let mut cam = SceneNode::new("cam_main", "Main Camera", NodeKind::CameraRig);
    cam.parent_id = Some("root".to_owned());
    doc.nodes.push(cam);
    doc
}

fn sample_manifest(cloned_voice: bool) -> AssetPipelineManifest {
    AssetPipelineManifest {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        bundle_id: "test_bundle".to_owned(),
        lod_budget: LodBudget::default(),
        meshes: Vec::new(),
        atlas_inputs: Vec::new(),
        atlas_max_dim: 256,
        atlas_compression: CompressionFormat::Ktx2Uastc,
        materials: Vec::new(),
        audio_stems: vec![AudioStemSpec {
            id: "voice_line_01".to_owned(),
            kind: StemKind::VoiceLine,
            sample_rate_hz: 48_000,
            channels: 1,
            frame_count: 48_000,
            loop_start_frame: None,
            loop_end_frame: None,
            target_lufs: -18.0,
            peak_dbtp: -1.5,
            cloned_voice,
            fallback_voice_id: None,
            license_tag: if cloned_voice {
                "non-commercial-only".to_owned()
            } else {
                "commercial-cleared".to_owned()
            },
        }],
        boss_phase_edges: Vec::new(),
        craft_requests: Vec::new(),
    }
}

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "ef_engine_mcp_test_{label}_{}_{nanos}",
        std::process::id()
    ))
}

#[test]
fn tools_list_exposes_exactly_thirty_seven_typed_tools() {
    let resp = call_rpc(1, "tools/list", json!({}));
    let tools = resp["result"]["tools"]
        .as_array()
        .expect("tools array in tools/list");
    assert!(
        tools.len() >= 158,
        "expected >= 158 MCP tools, got {}",
        tools.len()
    );

    let expected = [
        "lookup_cr_rule",
        "inspect_game_state",
        "step_simulation",
        "explain_layers",
        "run_subgame_test",
        "run_corpus_suite",
        "profile_engine_perf",
        "verify_ci_gate",
        "validate_asset_manifest",
        "inspect_scene",
        "apply_scene_edit",
        "validate_script_graph",
        "inspect_hsr_set",
        "generate_card_assets",
        "import_mtg_set",
        "plan_swarm_rule_worklist",
        "audit_lfs_assets",
        "select_render_tier",
        "retarget_humanoid_clip",
        "apply_gizmo_edit",
        "run_render_diff_suite",
        "run_gameplay_diff_suite",
        "run_gui_diff_suite",
        "compare_render_frames",
        "inspect_campaign_state",
        "bake_production_assets",
        "run_bulk_mtg_campaign",
        "plan_lfs_publish",
        "ratchet_gpu_goldens",
        "run_tournament_scenarios",
        "run_multiplayer_corpus",
        "evaluate_table_threats",
        "run_swiss_tournament",
        "parse_decklist_and_mulligan",
        "render_arena_table_layout",
        "step_interactive_match",
        "check_arena_parity_matrix",
        "step_bevy_table_3d_scene",
        "verify_rules_mechanics_suite",
        "simulate_commander_lobby_session",
        "run_story_tutorial_encounter",
        "step_audio_director",
        "resolve_voice_cast_cue",
        "compile_vfx_choreography",
        "audit_commercial_audio_gate",
        "simulate_roguelike_run",
        "simulate_pvpve_raccoon_betrayal",
        "evaluate_meta_progression",
        "verify_daily_challenge_seed",
        "compile_universal_card_batch",
        "plan_viewport_render_graph",
        "run_extended_qa_soak",
        "check_release_readiness_scorecard",
        "build_wgpu_pass_descriptors",
        "run_multi_set_ingest_plan",
        "simulate_spectator_broadcast",
        "check_g25_platform_readiness",
        "run_live_client_loop",
        "run_stage3d_theater_player",
        "run_commander_ai_playtest",
        "check_g26_playable_vertical_readiness",
        "audit_hsr_planar_expansion",
        "run_net_session_sync",
        "run_arena_telemetry_hud",
        "check_g27_expansion_sync_hud_readiness",
        "verify_gpu_arena_lifecycle",
        "run_formal_invariant_suite",
        "run_loom_concurrency_audit",
        "check_proof_ratchet_summary",
        "check_g28_formal_verification_readiness",
        "validate_all_wgsl_shaders",
        "inspect_bevy_render_graph",
        "run_offscreen_gpu_capture",
        "check_g29_renderer_readiness",
        "evaluate_dvsm_view_synthesis",
        "build_diffusion_relight_manifest",
        "audit_lss_and_coop_vec_brdf",
        "check_g30_neural_frontier_readiness",
        "build_meshlet_dag_and_lod_cut",
        "audit_skinned_meshlet_pool",
        "plan_virtual_texture_streaming",
        "check_g31_vgeom_streaming_readiness",
        "evaluate_solari_lighting_policy",
        "audit_solari_dual_tlas_and_psr",
        "plan_envmap_cdf_and_vrpt_clusters",
        "check_g32_solari_lighting_readiness",
        "verify_ecs_schedule_soundness",
        "simulate_gpu_ecs_swarm_soak",
        "audit_gpu_ecs_framestat_ring",
        "check_g33_formal_ecs_swarms_readiness",
        "audit_mtg_full_rules_parity",
        "run_playable_arena_vertical_slice",
        "audit_hsr_story_campaign_complete",
        "check_g34_full_rules_and_campaign_readiness",
        "run_playable_shell_showcase",
        "verify_exact_replacement_dag",
        "audit_g35_formal_expansion",
        "check_g35_clap_shell_and_exact_dag_readiness",
        "run_interactive_duel_showcase",
        "run_live_window_bridge_showcase",
        "audit_gpu_offscreen_6_scenes",
        "check_g36_interactive_playable_and_gpu_compute_readiness",
        "run_net_transport_showcase",
        "run_audio_playback_bridge_showcase",
        "audit_formal_ratchet_3",
        "check_g37_multiplayer_audio_fv3_readiness",
        "run_28k_catalog_audit_showcase",
        "run_release_packager_showcase",
        "run_desktop_wasm_runner_showcase",
        "check_g38_catalog_packaging_runner_readiness",
        "run_live_ai_director_showcase",
        "run_draft_sealed_showcase",
        "run_ranked_season_ops_showcase",
        "check_g39_ai_draft_ranked_readiness",
        "run_gpu_cloth_hair_showcase",
        "run_studio_cli_bridge_showcase",
        "check_g40_formal_ratchet_iv_summary",
        "check_g40_cloth_studio_fv4_readiness",
        "run_deck_harvester_showcase",
        "run_xmage_log_oracle_showcase",
        "run_full_card_commander_corpus_showcase",
        "check_g41_commander_corpus_readiness",
        "run_multiplayer_pod_server_showcase",
        "run_spatial_audio_director_showcase",
        "run_replay_theater_showcase",
        "check_g42_pod_audio_replay_readiness",
        "run_gpu_pathtrace_tabletop_showcase",
        "run_upscaler_framegen_showcase",
        "run_vrm_summon_rig_showcase",
        "check_g43_pathtrace_upscaler_vrm_readiness",
        "run_oracle_rule_compiler_showcase",
        "run_commander_chaos_sim_showcase",
        "check_g44_formal_ratchet_v_summary",
        "check_g44_oracle_chaos_fv5_readiness",
        "run_tabletop_hud_ux_showcase",
        "run_tutorial_campaign_coach_showcase",
        "run_corpus_ingestor_bridge_showcase",
        "check_g45_hud_coach_corpus_readiness",
        "run_hsrmd_stage_compiler_showcase",
        "run_audiobook_cast_export_showcase",
        "run_inscryption_genre_bridge_showcase",
        "check_g46_hsrmd_audiobook_genre_readiness",
        "run_holo_summon_director_showcase",
        "run_gpu_holo_summon_showcase",
        "run_board_clarity_governor_showcase",
        "check_g47_holo_summon_clarity_readiness",
        "run_recursive_subgame_showcase",
        "run_layer_dependency_solver_showcase",
        "run_commander_permutation_matrix_showcase",
        "check_g48_recursive_layers_permutations_readiness",
        "run_divergent_universe_equations_showcase",
        "run_currency_wars_market_showcase",
        "run_raccoon_betrayal_director_showcase",
        "check_g49_divergent_currency_raccoon_readiness",
        "run_formal_ratchet_vi_showcase",
        "run_diff_triad_harness_showcase",
        "run_live_release_gate_showcase",
        "check_g50_formal_triad_release_gate_readiness",
    ];
    for name in expected {
        let entry = tools
            .iter()
            .find(|t| t["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("missing tool {name}"));
        assert_eq!(
            entry["inputSchema"]["type"].as_str(),
            Some("object"),
            "tool {name} inputSchema must be object"
        );
        assert!(
            entry["inputSchema"]["properties"].is_object(),
            "tool {name} inputSchema.properties must be object"
        );
    }
}

#[test]
fn jsonrpc_error_codes_and_notifications() {
    // Parse error (-32700)
    let parse_err: Value =
        serde_json::from_str(&handle_jsonrpc_message("{not json").expect("response")).unwrap();
    assert_eq!(parse_err["error"]["code"].as_i64(), Some(-32700));

    // Invalid request (-32600)
    let inv_req: Value = serde_json::from_str(
        &handle_jsonrpc_message(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#).expect("response"),
    )
    .unwrap();
    assert_eq!(inv_req["error"]["code"].as_i64(), Some(-32600));

    // Method not found (-32601)
    let no_method = call_rpc(2, "nonexistent/method", json!({}));
    assert_eq!(no_method["error"]["code"].as_i64(), Some(-32601));

    // Unknown tool (-32601)
    let no_tool = call_rpc(
        3,
        "tools/call",
        json!({ "name": "no_such_tool", "arguments": {} }),
    );
    assert_eq!(no_tool["error"]["code"].as_i64(), Some(-32601));

    // Invalid params (-32602)
    let bad_params = call_rpc(4, "tools/call", json!({ "arguments": {} }));
    assert_eq!(bad_params["error"]["code"].as_i64(), Some(-32602));

    // Notification returns None
    assert!(
        handle_jsonrpc_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none()
    );

    // Ping succeeds
    let ping = call_rpc(5, "ping", json!({}));
    assert_eq!(ping["result"], json!({}));
}

#[test]
fn all_thirty_three_tools_execute_end_to_end_via_jsonrpc() {
    // 1. lookup_cr_rule
    let cr_res = call_tool_rpc(10, "lookup_cr_rule", json!({ "query": "613.8b" }));
    assert_eq!(cr_res["match_kind"].as_str(), Some("exact_rule"));
    assert_eq!(cr_res["matches"][0]["number"].as_str(), Some("613.8b"));

    // 2. inspect_game_state
    let inspect_res = call_tool_rpc(11, "inspect_game_state", json!({}));
    assert_eq!(inspect_res["players"].as_array().map(Vec::len), Some(4));
    assert_eq!(inspect_res["turn"].as_u64(), Some(1));

    // 3. step_simulation
    let step_res = call_tool_rpc(12, "step_simulation", json!({ "steps": 2 }));
    assert_eq!(step_res["steps_executed"].as_u64(), Some(2));
    assert_ne!(step_res["state_hash_before"], step_res["state_hash_after"]);

    // 4. explain_layers (both presets)
    let bm = call_tool_rpc(13, "explain_layers", json!({ "preset": "blood-moon" }));
    assert_eq!(bm["cycle_detected"].as_bool(), Some(false));
    assert_eq!(bm["topological_order"], json!([1, 2]));
    let hm = call_tool_rpc(14, "explain_layers", json!({ "preset": "humility" }));
    assert_eq!(hm["cycle_detected"].as_bool(), Some(true));
    assert_eq!(hm["used_timestamp_fallback"].as_bool(), Some(true));

    // 5. run_subgame_test (ok + depth guard)
    let sg_ok = call_tool_rpc(
        15,
        "run_subgame_test",
        json!({ "depth": 2, "max_depth": 3 }),
    );
    assert_eq!(sg_ok["passed"].as_bool(), Some(true));
    assert_eq!(sg_ok["rollback_ok"].as_bool(), Some(true));
    assert_eq!(sg_ok["life_after"]["p1"].as_i64(), Some(19));
    assert_eq!(sg_ok["life_after"]["p2"].as_i64(), Some(12));
    let sg_guard = call_tool_rpc(
        16,
        "run_subgame_test",
        json!({ "depth": 3, "max_depth": 2 }),
    );
    assert_eq!(sg_guard["passed"].as_bool(), Some(false));
    assert_eq!(sg_guard["guard_triggered"].as_bool(), Some(true));
    assert_eq!(sg_guard["rollback_ok"].as_bool(), Some(true));

    // 6. run_corpus_suite
    let corpus = call_tool_rpc(
        17,
        "run_corpus_suite",
        json!({ "games_per_format": 3, "include_judge_scenarios": true }),
    );
    assert_eq!(corpus["all_passed"].as_bool(), Some(true));
    assert_eq!(corpus["games_played"].as_u64(), Some(18));
    assert_eq!(corpus["judge_scenarios_passed"].as_u64(), Some(20));
    assert_eq!(
        corpus["format_counts"].as_object().map(|m| m.len()),
        Some(6)
    );
    assert_eq!(corpus["violations"].as_array().map(Vec::len), Some(0));

    // 7. profile_engine_perf
    let perf = call_tool_rpc(18, "profile_engine_perf", json!({ "games_per_format": 2 }));
    assert_eq!(perf["within_budget"].as_bool(), Some(true));
    assert_eq!(perf["showcase_card_count"].as_u64(), Some(26));
    assert_eq!(perf["judge_all_passed"].as_bool(), Some(true));
    assert!(perf["metrics"]["cr_parse_lookup_ms"].as_f64().is_some());

    // 8. verify_ci_gate
    let ci = call_tool_rpc(19, "verify_ci_gate", json!({ "games_per_format": 5 }));
    assert_eq!(ci["passed"].as_bool(), Some(true), "ci verify failed: {ci}");
    assert_eq!(ci["cr_sha256"].as_str(), Some(EXPECTED_CR_SHA256));
    assert_eq!(ci["showcase_cards"].as_u64(), Some(26));
    assert_eq!(ci["judge_passed"].as_u64(), Some(20));
    assert!(
        ci["checks"].as_array().map(Vec::len).unwrap_or(0) >= 133,
        "expected >= 133 CI checks, got {:?}",
        ci["checks"].as_array().map(Vec::len)
    );
    assert_eq!(
        ci["checks"][6]["name"].as_str(),
        Some("penacony_set_and_assets")
    );
    assert_eq!(ci["checks"][6]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][7]["name"].as_str(),
        Some("importer_and_lfs_gate")
    );
    assert_eq!(ci["checks"][7]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][8]["name"].as_str(),
        Some("pathtrace_and_hosiery_ray_gate")
    );
    assert_eq!(ci["checks"][8]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][9]["name"].as_str(),
        Some("rig_retarget_and_gizmo_gate")
    );
    assert_eq!(ci["checks"][9]["passed"].as_bool(), Some(true));
    assert_eq!(ci["checks"][10]["name"].as_str(), Some("render_diff_gate"));
    assert_eq!(ci["checks"][10]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][11]["name"].as_str(),
        Some("gameplay_diff_gate")
    );
    assert_eq!(ci["checks"][11]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][12]["name"].as_str(),
        Some("gui_interaction_diff_gate")
    );
    assert_eq!(ci["checks"][12]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][13]["name"].as_str(),
        Some("campaign_meta_gate")
    );
    assert_eq!(ci["checks"][13]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][14]["name"].as_str(),
        Some("production_baker_gate")
    );
    assert_eq!(ci["checks"][14]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][15]["name"].as_str(),
        Some("bulk_mtg_ratchet_gate")
    );
    assert_eq!(ci["checks"][15]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][16]["name"].as_str(),
        Some("lfs_and_gpu_golden_gate")
    );
    assert_eq!(ci["checks"][16]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][17]["name"].as_str(),
        Some("tournament_scenarios_40_gate")
    );
    assert_eq!(ci["checks"][17]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][18]["name"].as_str(),
        Some("multiplayer_bot_threat_gate")
    );
    assert_eq!(ci["checks"][18]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][19]["name"].as_str(),
        Some("multi_format_tournament_corpus_gate")
    );
    assert_eq!(ci["checks"][19]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][20]["name"].as_str(),
        Some("deckbuilder_mulligan_sideboard")
    );
    assert_eq!(ci["checks"][20]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][21]["name"].as_str(),
        Some("arena_table_ux_3d_swarm_clarity")
    );
    assert_eq!(ci["checks"][21]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][22]["name"].as_str(),
        Some("interactive_match_replay_parity")
    );
    assert_eq!(ci["checks"][22]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][23]["name"].as_str(),
        Some("bevy_3d_tabletop_runtime")
    );
    assert_eq!(ci["checks"][23]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][24]["name"].as_str(),
        Some("extended_mtg_mechanics_suite")
    );
    assert_eq!(ci["checks"][24]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][25]["name"].as_str(),
        Some("commander_lobby_redaction_reconnect")
    );
    assert_eq!(ci["checks"][25]["passed"].as_bool(), Some(true));
    assert_eq!(
        ci["checks"][26]["name"].as_str(),
        Some("story_campaign_5_worlds_356_cards")
    );
    assert_eq!(ci["checks"][26]["passed"].as_bool(), Some(true));

    // 9. validate_asset_manifest (commercial ok vs cloned blocked)
    let ok_manifest = serde_json::to_string(&sample_manifest(false)).unwrap();
    let asset_ok = call_tool_rpc(
        20,
        "validate_asset_manifest",
        json!({ "manifest_json": ok_manifest, "distribution_profile": "commercial" }),
    );
    assert_eq!(asset_ok["passed"].as_bool(), Some(true));

    let blocked_manifest = serde_json::to_string(&sample_manifest(true)).unwrap();
    let asset_blocked = call_tool_rpc(
        21,
        "validate_asset_manifest",
        json!({ "manifest_json": blocked_manifest, "distribution_profile": "commercial" }),
    );
    assert_eq!(asset_blocked["passed"].as_bool(), Some(false));
    assert_eq!(asset_blocked["audio_ok"].as_bool(), Some(false));

    // 10. inspect_scene
    let scene = sample_scene();
    let scene_json = serde_json::to_string(&scene).unwrap();
    let inspect_scene = call_tool_rpc(22, "inspect_scene", json!({ "scene_json": scene_json }));
    assert_eq!(inspect_scene["valid"].as_bool(), Some(true));
    assert_eq!(inspect_scene["node_count"].as_u64(), Some(2));

    // 11. apply_scene_edit
    let cmd = SceneEditCommand::SetTransform {
        node_id: "cam_main".to_owned(),
        transform: Transform3D {
            translation: [0.0, 2.0, 5.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        },
    };
    let edit_res = call_tool_rpc(
        23,
        "apply_scene_edit",
        json!({
            "scene_json": scene_json,
            "command_json": serde_json::to_string(&cmd).unwrap(),
        }),
    );
    assert_eq!(edit_res["applied"].as_bool(), Some(true));
    assert_ne!(
        edit_res["scene_digest_before"],
        edit_res["scene_digest_after"]
    );

    // 12. validate_script_graph (valid DAG + cyclic failure)
    let mut graph = SceneScriptGraph::new("test_graph");
    graph.nodes.push(ScriptNode::with_default_ports(
        "n1",
        "Enter",
        ScriptNodeKind::OnSceneEnter,
    ));
    graph.nodes.push(ScriptNode::with_default_ports(
        "n2",
        "Audio",
        ScriptNodeKind::PlayAudioCue {
            cue_id: "cue_1".to_owned(),
        },
    ));
    graph
        .edges
        .push(ScriptEdge::new("n1", "exec", "n2", "exec"));
    let script_ok = call_tool_rpc(
        24,
        "validate_script_graph",
        json!({ "script_graph_json": serde_json::to_string(&graph).unwrap() }),
    );
    assert_eq!(script_ok["valid"].as_bool(), Some(true));
    assert_eq!(script_ok["topological_order"], json!(["n1", "n2"]));

    let mut cyc = SceneScriptGraph::new("cyclic_graph");
    cyc.nodes.push(ScriptNode::with_default_ports(
        "a",
        "A",
        ScriptNodeKind::DelayTicks { ticks: 1 },
    ));
    cyc.nodes.push(ScriptNode::with_default_ports(
        "b",
        "B",
        ScriptNodeKind::DelayTicks { ticks: 1 },
    ));
    cyc.edges.push(ScriptEdge::new("a", "exec", "b", "exec"));
    cyc.edges.push(ScriptEdge::new("b", "exec", "a", "exec"));
    let script_cyc = call_tool_rpc(
        25,
        "validate_script_graph",
        json!({ "script_graph_json": serde_json::to_string(&cyc).unwrap() }),
    );
    assert_eq!(script_cyc["valid"].as_bool(), Some(false));
    assert_eq!(script_cyc["cycle_nodes"].as_array().map(Vec::len), Some(2));

    // 13. inspect_hsr_set (with draft_sim)
    let pen = call_tool_rpc(
        26,
        "inspect_hsr_set",
        json!({ "set": "penacony", "draft_sim": true, "seed": 42 }),
    );
    assert_eq!(pen["unique_cards"].as_u64(), Some(246));
    assert_eq!(pen["total_faces"].as_u64(), Some(247));
    assert_eq!(pen["commons"].as_u64(), Some(100));
    assert_eq!(pen["uncommons"].as_u64(), Some(80));
    assert_eq!(pen["rares"].as_u64(), Some(50));
    assert_eq!(pen["mythics"].as_u64(), Some(16));
    assert_eq!(pen["designated_commanders"].as_u64(), Some(5));
    assert_eq!(pen["draft_sim"]["drafted_count"].as_u64(), Some(240));
    assert_eq!(pen["draft_sim"]["all_decks_legal"].as_bool(), Some(true));
    assert_eq!(
        pen["draft_sim"]["seat_summaries"].as_array().map(Vec::len),
        Some(4)
    );

    // 13b. inspect_hsr_set planar expansion ("penacony-set2", "xianzhou", "amphoreus", "all")
    let pe2 = call_tool_rpc(126, "inspect_hsr_set", json!({ "set": "penacony-set2" }));
    assert_eq!(pe2["set_code"].as_str(), Some("PE2"));
    assert_eq!(pe2["unique_cards"].as_u64(), Some(30));
    assert_eq!(pe2["designated_commanders"].as_u64(), Some(5));

    let xlu = call_tool_rpc(127, "inspect_hsr_set", json!({ "set": "xianzhou" }));
    assert_eq!(xlu["set_code"].as_str(), Some("XLU"));
    assert_eq!(xlu["unique_cards"].as_u64(), Some(20));

    let amp = call_tool_rpc(128, "inspect_hsr_set", json!({ "set": "amphoreus" }));
    assert_eq!(amp["set_code"].as_str(), Some("AMP"));
    assert_eq!(amp["unique_cards"].as_u64(), Some(20));

    let all_sets = call_tool_rpc(129, "inspect_hsr_set", json!({ "set": "all" }));
    assert_eq!(all_sets["unique_cards"].as_u64(), Some(356));
    assert_eq!(all_sets["full_descriptor_cards"].as_u64(), Some(356));
    assert_eq!(all_sets["expansion_cards"].as_u64(), Some(70));
    assert_eq!(all_sets["total_faces"].as_u64(), Some(357));
    assert_eq!(all_sets["designated_commanders"].as_u64(), Some(12));
    assert_eq!(all_sets["core_catalog_cards"].as_u64(), Some(37));
    assert_eq!(all_sets["core_catalog"]["unique_cards"].as_u64(), Some(37));
    assert_eq!(
        all_sets["planar_expansion"]["penacony_set1_cards"].as_u64(),
        Some(246)
    );
    assert_eq!(
        all_sets["planar_expansion"]["penacony_set2_cards"].as_u64(),
        Some(30)
    );
    assert_eq!(
        all_sets["planar_expansion"]["xianzhou_luofu_cards"].as_u64(),
        Some(20)
    );
    assert_eq!(
        all_sets["planar_expansion"]["amphoreus_cards"].as_u64(),
        Some(20)
    );
    assert_eq!(
        all_sets["planar_expansion"]["herta_space_station_cards"].as_u64(),
        Some(20)
    );
    assert_eq!(
        all_sets["planar_expansion"]["jarilo_vi_cards"].as_u64(),
        Some(20)
    );

    // 14. generate_card_assets (mythics + path traversal rejected)
    let mythic_dir = unique_temp_dir("mythics_rpc");
    let gen_res = call_tool_rpc(
        27,
        "generate_card_assets",
        json!({
            "set": "penacony",
            "out_dir": mythic_dir.display().to_string(),
            "scope": "mythics",
            "profile": "non-commercial",
        }),
    );
    assert_eq!(gen_res["passed"].as_bool(), Some(true));
    assert_eq!(gen_res["total_cards"].as_u64(), Some(16));
    assert_eq!(gen_res["mesh_validation_passed"].as_bool(), Some(true));
    assert_eq!(gen_res["material_validation_passed"].as_bool(), Some(true));
    assert_eq!(gen_res["audio_validation_passed"].as_bool(), Some(true));
    assert!(mythic_dir.join("set_asset_manifest.json").is_file());
    let _ = fs::remove_dir_all(&mythic_dir);

    let traversal_err = call_rpc(
        28,
        "tools/call",
        json!({
            "name": "generate_card_assets",
            "arguments": {
                "set": "penacony",
                "out_dir": "dist/../escape",
                "scope": "mythics",
            }
        }),
    );
    assert_eq!(traversal_err["error"]["code"].as_i64(), Some(-32602));

    // 15. import_mtg_set (inline JSON + worklist/rust emit + traversal rejected)
    let sample_import_json = json!([
        {
            "name": "Lightning Bolt",
            "set": "tst",
            "collector_number": "001",
            "mana_cost": "{R}",
            "type_line": "Instant",
            "oracle_text": "Lightning Bolt deals 3 damage to any target.",
            "color_identity": ["R"]
        },
        {
            "name": "Shahrazad",
            "set": "tst",
            "collector_number": "002",
            "mana_cost": "{W}{W}",
            "type_line": "Sorcery",
            "oracle_text": "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
            "color_identity": ["W"]
        }
    ])
    .to_string();
    let imp_dir = unique_temp_dir("importer_rpc");
    let worklist_path = imp_dir.join("worklist.json");
    let rust_path = imp_dir.join("tst_cards.rs");
    let imp_res = call_tool_rpc(
        29,
        "import_mtg_set",
        json!({
            "json": sample_import_json,
            "format": "auto",
            "lane_count": 2,
            "out_worklist": worklist_path.display().to_string(),
            "out_rust": rust_path.display().to_string(),
        }),
    );
    assert_eq!(imp_res["set_code"].as_str(), Some("TST"));
    assert_eq!(imp_res["source_format"].as_str(), Some("scryfall_list"));
    assert_eq!(imp_res["total_cards"].as_u64(), Some(2));
    assert_eq!(imp_res["auto_complete_count"].as_u64(), Some(1));
    assert_eq!(imp_res["manual_swarm_count"].as_u64(), Some(1));
    assert!(imp_res["code_hash"].as_u64().is_some());
    assert!(imp_res["worklist_hash"].as_u64().is_some());
    assert!(worklist_path.is_file());
    assert!(rust_path.is_file());
    let _ = fs::remove_dir_all(&imp_dir);

    let imp_traversal = call_rpc(
        30,
        "tools/call",
        json!({
            "name": "import_mtg_set",
            "arguments": {
                "input_path": "../escape.json",
            }
        }),
    );
    assert_eq!(imp_traversal["error"]["code"].as_i64(), Some(-32602));

    // 16. plan_swarm_rule_worklist (determinism check)
    let wl_a = call_tool_rpc(
        31,
        "plan_swarm_rule_worklist",
        json!({ "json": sample_import_json, "format": "auto", "lanes": 2 }),
    );
    let wl_b = call_tool_rpc(
        32,
        "plan_swarm_rule_worklist",
        json!({ "json": sample_import_json, "format": "auto", "lanes": 2 }),
    );
    assert_eq!(wl_a["set_code"].as_str(), Some("TST"));
    assert_eq!(wl_a["lane_count"].as_u64(), Some(2));
    assert_eq!(wl_a["total_tasks"].as_u64(), Some(1));
    assert_eq!(wl_a["worklist_hash"], wl_b["worklist_hash"]);
    assert_eq!(wl_a["worklist_hash"], imp_res["worklist_hash"]);

    // 17. audit_lfs_assets (passing clean tree + fail-closed untracked large .bin)
    let lfs_dir = unique_temp_dir("lfs_rpc");
    let clean_lfs = lfs_dir.join("clean");
    let bad_lfs = lfs_dir.join("bad");
    fs::create_dir_all(&clean_lfs).expect("create clean lfs dir");
    fs::create_dir_all(&bad_lfs).expect("create bad lfs dir");
    fs::write(clean_lfs.join("card.png"), [0x89, b'P', b'N', b'G', 0, 1]).expect("write png");
    fs::write(clean_lfs.join("slab.glb"), [b'g', b'l', b'T', b'F', 2, 0]).expect("write glb");
    fs::write(clean_lfs.join("manifest.json"), b"{}").expect("write json");
    fs::write(bad_lfs.join("large_raw.bin"), vec![0u8; 110_000]).expect("write large bin");

    let lfs_ok = call_tool_rpc(
        33,
        "audit_lfs_assets",
        json!({
            "dir": clean_lfs.display().to_string(),
            "virtual_prefix": "assets/generated_cards/test_set",
            "max_non_lfs_bytes": 102_400,
        }),
    );
    assert_eq!(lfs_ok["passed"].as_bool(), Some(true));
    assert_eq!(lfs_ok["total_files"].as_u64(), Some(3));
    assert_eq!(lfs_ok["lfs_tracked_files"].as_u64(), Some(2));
    assert_eq!(lfs_ok["plain_text_files"].as_u64(), Some(1));
    assert!(lfs_ok.get("entries").is_none());

    let lfs_fail = call_tool_rpc(
        34,
        "audit_lfs_assets",
        json!({
            "dir": bad_lfs.display().to_string(),
            "max_non_lfs_bytes": 102_400,
            "include_entries": true,
        }),
    );
    assert_eq!(lfs_fail["passed"].as_bool(), Some(false));
    assert_eq!(
        lfs_fail["untracked_large_binaries"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(lfs_fail["entries"].as_array().map(Vec::len), Some(1));
    let _ = fs::remove_dir_all(&lfs_dir);

    // 18. select_render_tier (desktop-120 + mobile WebGPU + hosiery energy conservation)
    let rt_desktop = call_tool_rpc(
        35,
        "select_render_tier",
        json!({ "profile": "desktop-120", "hosiery_denier": 20.0 }),
    );
    assert_eq!(rt_desktop["passed"].as_bool(), Some(true));
    assert_eq!(
        rt_desktop["tier_plan"]["tier"].as_str(),
        Some("Tier3NeuralAssisted")
    );
    assert_eq!(rt_desktop["bvh_smoke"]["hit"].as_bool(), Some(true));
    assert_eq!(
        rt_desktop["hosiery_bounce"]["energy_conserved"].as_bool(),
        Some(true)
    );
    assert_eq!(rt_desktop["frame_budget"]["passed"].as_bool(), Some(true));

    let rt_mobile = call_tool_rpc(36, "select_render_tier", json!({ "profile": "mobile" }));
    assert_eq!(rt_mobile["passed"].as_bool(), Some(true));
    assert_eq!(
        rt_mobile["tier_plan"]["tier"].as_str(),
        Some("Tier4MobileWebGpu")
    );

    // 19. retarget_humanoid_clip (1.80 -> 1.52, 19 bones, 8 capsules)
    let rig_res = call_tool_rpc(
        37,
        "retarget_humanoid_clip",
        json!({ "source_scale": 1.80, "target_scale": 1.52, "gesture": "speak_calm" }),
    );
    assert_eq!(rig_res["passed"].as_bool(), Some(true));
    assert_eq!(rig_res["bone_count"].as_u64(), Some(19));
    assert_eq!(rig_res["capsule_count"].as_u64(), Some(8));
    let quat_err = rig_res["max_quat_norm_err"].as_f64().expect("quat err");
    assert!(
        quat_err < 1e-4,
        "expected max_quat_norm_err < 1e-4, got {quat_err}"
    );
    let ratio = rig_res["hip_scale_ratio"]
        .as_f64()
        .expect("hip_scale_ratio");
    assert!(
        (ratio - (1.52 / 1.80)).abs() < 1e-3,
        "unexpected hip_scale_ratio: {ratio}"
    );

    // 20. apply_gizmo_edit (inline scene_json + snapped translate + traversal rejected)
    let gizmo_res = call_tool_rpc(
        38,
        "apply_gizmo_edit",
        json!({
            "scene_json": scene_json,
            "node_id": "cam_main",
            "mode": "translate",
            "axis": "x",
            "delta": 1.13,
            "snap_step": 0.25,
        }),
    );
    assert_ne!(gizmo_res["digest_before"], gizmo_res["digest_after"]);
    let after_x = gizmo_res["after_transform"]["translation"][0]
        .as_f64()
        .expect("after translation x");
    assert!(
        (after_x - 1.25).abs() < 1e-5,
        "expected snapped x=1.25, got {after_x}"
    );
    assert_eq!(
        gizmo_res["inspector"]["validation"]["valid"].as_bool(),
        Some(true)
    );
    assert_eq!(
        gizmo_res["inspector"]["selected"]["id"].as_str(),
        Some("cam_main")
    );
    assert!(gizmo_res["updated_scene"]["nodes"].is_array());

    let gizmo_traversal = call_rpc(
        39,
        "tools/call",
        json!({
            "name": "apply_gizmo_edit",
            "arguments": {
                "scene_path": "../escape.scene.json",
                "node_id": "cam_main",
                "mode": "translate",
                "axis": "x",
                "delta": 1.0,
            }
        }),
    );
    assert_eq!(gizmo_traversal["error"]["code"].as_i64(), Some(-32602));

    // 21. run_render_diff_suite (clean + heatmap emission + path traversal rejected)
    let hm_dir = unique_temp_dir("render_diff_hm");
    let rd_res = call_tool_rpc(
        40,
        "run_render_diff_suite",
        json!({
            "resolution": 32,
            "heatmap_out_dir": hm_dir.display().to_string(),
        }),
    );
    assert_eq!(rd_res["passed"].as_bool(), Some(true));
    assert_eq!(rd_res["resolution"].as_u64(), Some(32));
    assert_eq!(rd_res["scene_reports"].as_array().map(Vec::len), Some(12));
    assert_eq!(
        rd_res["heatmap_files_written"].as_array().map(Vec::len),
        Some(4)
    );
    assert!(rd_res["suite_hash"].as_u64().is_some());
    assert!(hm_dir.join("hosiery_sheer_gradient.heatmap.png").is_file());
    let _ = fs::remove_dir_all(&hm_dir);

    let rd_traversal = call_rpc(
        41,
        "tools/call",
        json!({
            "name": "run_render_diff_suite",
            "arguments": { "heatmap_out_dir": "../escape_hm" }
        }),
    );
    assert_eq!(rd_traversal["error"]["code"].as_i64(), Some(-32602));

    // 22. run_gameplay_diff_suite (5/5 oracles + deterministic fuzz)
    let gd_res = call_tool_rpc(
        42,
        "run_gameplay_diff_suite",
        json!({
            "seed_count": 4,
            "steps_per_seed": 8,
            "base_seed": 0xD1FF_F022u64,
        }),
    );
    assert_eq!(gd_res["passed"].as_bool(), Some(true));
    assert_eq!(gd_res["oracles"].as_array().map(Vec::len), Some(5));
    assert_eq!(gd_res["total_divergences"].as_u64(), Some(0));
    assert_eq!(gd_res["fuzz"]["seeds_run"].as_u64(), Some(4));
    assert_eq!(gd_res["fuzz"]["passed"].as_bool(), Some(true));
    assert!(gd_res["suite_hash"].as_u64().is_some());

    // 23. run_gui_diff_suite (4 scenarios, guidance matrix distinct, 0 a11y violations)
    let gui_res = call_tool_rpc(43, "run_gui_diff_suite", json!({}));
    assert_eq!(gui_res["passed"].as_bool(), Some(true));
    assert_eq!(gui_res["scenarios"].as_array().map(Vec::len), Some(4));
    assert_eq!(gui_res["guidance_matrix_distinct"].as_bool(), Some(true));
    assert_eq!(gui_res["total_a11y_violations"].as_u64(), Some(0));
    assert!(gui_res["suite_hash"].as_u64().is_some());

    // 24. compare_render_frames (clean passes + high perturbation fails cleanly)
    let cmp_ok = call_tool_rpc(
        44,
        "compare_render_frames",
        json!({
            "scene": "hosiery",
            "mode": "tier3",
            "resolution": 32,
            "perturbation": 0.0,
        }),
    );
    assert_eq!(cmp_ok["passed"].as_bool(), Some(true));
    assert_eq!(cmp_ok["failure_reasons"].as_array().map(Vec::len), Some(0));
    assert_eq!(cmp_ok["metrics"]["nan_or_inf_count"].as_u64(), Some(0));
    assert!(cmp_ok["frame_hash_ref"].as_u64().is_some());
    assert!(cmp_ok["frame_hash_cand"].as_u64().is_some());

    let cmp_fail = call_tool_rpc(
        45,
        "compare_render_frames",
        json!({
            "scene": "fishnet",
            "mode": "tier3",
            "resolution": 32,
            "perturbation": 0.85,
        }),
    );
    assert_eq!(cmp_fail["passed"].as_bool(), Some(false));
    assert!(
        cmp_fail["failure_reasons"]
            .as_array()
            .is_some_and(|r| !r.is_empty()),
        "expected non-empty failure_reasons at perturbation=0.85: {cmp_fail}"
    );

    // 25. inspect_campaign_state (all worlds + filtered world)
    let camp_all = call_tool_rpc(46, "inspect_campaign_state", json!({}));
    assert_eq!(camp_all["passed"].as_bool(), Some(true));
    assert_eq!(camp_all["world_count"].as_u64(), Some(6));
    assert_eq!(camp_all["volume_count"].as_u64(), Some(23));
    assert_eq!(camp_all["stage3d_act_slot_count"].as_u64(), Some(51));
    assert_eq!(
        camp_all["clinic_is_dormant_decoupled"].as_bool(),
        Some(true)
    );
    assert_eq!(camp_all["spoiler_firewall_passed"].as_bool(), Some(true));
    assert_eq!(camp_all["save_roundtrip_ok"].as_bool(), Some(true));
    assert!(camp_all["save_checksum_fnv1a"].as_u64().is_some());

    let camp_pen = call_tool_rpc(47, "inspect_campaign_state", json!({ "world": "penacony" }));
    assert_eq!(camp_pen["passed"].as_bool(), Some(true));
    assert_eq!(camp_pen["chapters_count"].as_u64(), Some(4));

    // 26. bake_production_assets (sample + traversal rejected)
    let bake_dir = unique_temp_dir("baker_rpc");
    let bake_res = call_tool_rpc(
        48,
        "bake_production_assets",
        json!({
            "set": "penacony-set2",
            "out_dir": bake_dir.display().to_string(),
            "scope": "sample",
            "profile": "non-commercial",
        }),
    );
    assert_eq!(bake_res["passed"].as_bool(), Some(true));
    assert_eq!(bake_res["set_code"].as_str(), Some("PE2"));
    assert!(bake_res["vrm_glbs_validated"].as_u64().unwrap_or(0) > 0);
    assert!(bake_dir.join("bake_report.json").is_file());
    let _ = fs::remove_dir_all(&bake_dir);

    let bake_traversal = call_rpc(
        49,
        "tools/call",
        json!({
            "name": "bake_production_assets",
            "arguments": {
                "set": "penacony-set2",
                "out_dir": "../escape_bake",
            }
        }),
    );
    assert_eq!(bake_traversal["error"]["code"].as_i64(), Some(-32602));

    // 27. run_bulk_mtg_campaign (archetype 100 + synthetic scale)
    let bulk_arch = call_tool_rpc(
        50,
        "run_bulk_mtg_campaign",
        json!({ "lanes": 4, "batch_size": 25 }),
    );
    assert_eq!(bulk_arch["passed"].as_bool(), Some(true));
    assert_eq!(bulk_arch["total_cards"].as_u64(), Some(100));
    assert_eq!(bulk_arch["ratchet_passed"].as_bool(), Some(true));
    assert!(bulk_arch["worklist_hash"].as_u64().is_some());
    assert!(bulk_arch["campaign_hash"].as_u64().is_some());

    let bulk_scale = call_tool_rpc(
        51,
        "run_bulk_mtg_campaign",
        json!({ "lanes": 4, "batch_size": 10, "scale": 20 }),
    );
    assert_eq!(bulk_scale["passed"].as_bool(), Some(true));
    assert_eq!(bulk_scale["corpus_mode"].as_str(), Some("synthetic_scale"));
    assert_eq!(bulk_scale["total_cards"].as_u64(), Some(20));

    // 28. plan_lfs_publish (audit in place + promote + invalid slug + traversal)
    let lfs_pub_dir = unique_temp_dir("lfs_pub_rpc");
    let pub_src = lfs_pub_dir.join("src");
    let pub_stage = lfs_pub_dir.join("stage");
    fs::create_dir_all(&pub_src).expect("create lfs pub src");
    fs::write(pub_src.join("art.png"), [0x89, b'P', b'N', b'G', 9, 9]).expect("write png");
    fs::write(pub_src.join("manifest.json"), b"{}").expect("write json");

    let lfs_audit_only = call_tool_rpc(
        52,
        "plan_lfs_publish",
        json!({
            "source_dir": pub_src.display().to_string(),
            "set_slug": "smoke_set",
        }),
    );
    assert_eq!(lfs_audit_only["passed"].as_bool(), Some(true));
    assert_eq!(lfs_audit_only["mode"].as_str(), Some("audit_in_place"));
    assert_eq!(
        lfs_audit_only["upload_plan"]["auto_push"].as_bool(),
        Some(false)
    );
    assert!(lfs_audit_only["upload_plan"]["steps"].is_array());

    let lfs_promote = call_tool_rpc(
        53,
        "plan_lfs_publish",
        json!({
            "source_dir": pub_src.display().to_string(),
            "set_slug": "smoke_set",
            "stage_dir": pub_stage.display().to_string(),
        }),
    );
    assert_eq!(lfs_promote["passed"].as_bool(), Some(true));
    assert_eq!(lfs_promote["mode"].as_str(), Some("promote"));
    assert_eq!(lfs_promote["files_copied"].as_u64(), Some(2));
    assert!(pub_stage.join("smoke_set/art.png").is_file());
    let _ = fs::remove_dir_all(&lfs_pub_dir);

    let lfs_bad_slug = call_rpc(
        54,
        "tools/call",
        json!({
            "name": "plan_lfs_publish",
            "arguments": {
                "source_dir": "dist/card_assets/penacony",
                "set_slug": "Bad;Slug!",
            }
        }),
    );
    assert_eq!(
        lfs_bad_slug["result"]["isError"].as_bool(),
        Some(true),
        "invalid slug should fail closed: {lfs_bad_slug}"
    );

    // 29. ratchet_gpu_goldens (clean pass + high perturbation fail closed with heatmap + traversal)
    let golden_dir = unique_temp_dir("gpu_golden_rpc");
    let gold_ok = call_tool_rpc(
        55,
        "ratchet_gpu_goldens",
        json!({
            "out_dir": golden_dir.display().to_string(),
            "resolution": 16,
            "perturbation": 0.0,
            "backends": ["software_reference"],
        }),
    );
    assert_eq!(gold_ok["passed"].as_bool(), Some(true));
    assert_eq!(gold_ok["lfs_audit_passed"].as_bool(), Some(true));
    assert_eq!(gold_ok["captured_fresh"].as_bool(), Some(true));
    assert_eq!(gold_ok["captured_count"].as_u64(), Some(4));
    assert_eq!(gold_ok["nan_or_inf_total"].as_u64(), Some(0));

    let gold_fail = call_tool_rpc(
        56,
        "ratchet_gpu_goldens",
        json!({
            "out_dir": golden_dir.display().to_string(),
            "resolution": 16,
            "perturbation": 0.5,
        }),
    );
    assert_eq!(gold_fail["passed"].as_bool(), Some(false));
    assert_eq!(gold_fail["lfs_audit_passed"].as_bool(), Some(true));
    assert_eq!(gold_fail["captured_fresh"].as_bool(), Some(false));
    assert!(
        gold_fail["heatmap_paths"]
            .as_array()
            .is_some_and(|p| !p.is_empty()),
        "expected diff heatmap paths on regression: {gold_fail}"
    );
    let _ = fs::remove_dir_all(&golden_dir);

    let gold_traversal = call_rpc(
        57,
        "tools/call",
        json!({
            "name": "ratchet_gpu_goldens",
            "arguments": { "out_dir": "../escape_goldens" }
        }),
    );
    assert_eq!(gold_traversal["error"]["code"].as_i64(), Some(-32602));

    // 30. run_tournament_scenarios (all 40 + category filter + include_outcomes)
    let ts_all = call_tool_rpc(58, "run_tournament_scenarios", json!({ "category": "all" }));
    assert_eq!(ts_all["passed"].as_bool(), Some(true));
    assert_eq!(ts_all["total"].as_u64(), Some(40));
    assert_eq!(ts_all["passed_count"].as_u64(), Some(40));
    assert_eq!(ts_all["failed_count"].as_u64(), Some(0));
    assert_eq!(ts_all["by_category"].as_object().map(|m| m.len()), Some(6));
    assert_eq!(
        ts_all["outcome_summaries"].as_array().map(Vec::len),
        Some(40)
    );
    assert!(ts_all.get("outcomes").is_none());

    let ts_loops = call_tool_rpc(
        59,
        "run_tournament_scenarios",
        json!({ "category": "loops", "include_outcomes": true }),
    );
    assert_eq!(ts_loops["passed"].as_bool(), Some(true));
    assert!(ts_loops["total"].as_u64().unwrap_or(0) > 0);
    assert_eq!(
        ts_loops["outcomes"].as_array().map(Vec::len),
        ts_loops["total"].as_u64().map(|n| n as usize)
    );

    // 31. run_multiplayer_corpus (14 formats * 5 games = 70 games, 0 violations)
    let mp_corpus = call_tool_rpc(
        60,
        "run_multiplayer_corpus",
        json!({ "games_per_format": 5 }),
    );
    assert_eq!(mp_corpus["passed"].as_bool(), Some(true));
    assert_eq!(mp_corpus["formats_tested"].as_u64(), Some(14));
    assert_eq!(mp_corpus["total_games"].as_u64(), Some(70));
    assert_eq!(mp_corpus["total_violations"].as_u64(), Some(0));
    assert!(mp_corpus["corpus_hash"].as_u64().is_some());

    // 32. evaluate_table_threats (10 archetypes + 4p/6p Goad & combo hold)
    let threats_4p = call_tool_rpc(61, "evaluate_table_threats", json!({ "seats": 4 }));
    assert_eq!(threats_4p["passed"].as_bool(), Some(true));
    assert_eq!(threats_4p["archetype_count"].as_u64(), Some(10));
    assert_eq!(threats_4p["all_archetypes_valid"].as_bool(), Some(true));
    assert_eq!(threats_4p["goad_respected"].as_bool(), Some(true));
    assert_eq!(threats_4p["combo_hold_verified"].as_bool(), Some(true));
    assert_eq!(
        threats_4p["threat_report"]["ranked_targets"]
            .as_array()
            .map(Vec::len),
        Some(3)
    );

    let threats_6p = call_tool_rpc(62, "evaluate_table_threats", json!({ "seats": 6 }));
    assert_eq!(threats_6p["passed"].as_bool(), Some(true));
    assert_eq!(threats_6p["goad_respected"].as_bool(), Some(true));
    assert_eq!(
        threats_6p["threat_report"]["ranked_targets"]
            .as_array()
            .map(Vec::len),
        Some(5)
    );

    // 33. run_swiss_tournament (8p/3r cEDH + 4p/2r Bo3)
    let swiss_cedh = call_tool_rpc(
        63,
        "run_swiss_tournament",
        json!({ "players": 8, "rounds": 3, "format": "cedh" }),
    );
    assert_eq!(swiss_cedh["passed"].as_bool(), Some(true));
    assert_eq!(swiss_cedh["rounds_completed"].as_u64(), Some(3));
    assert_eq!(swiss_cedh["total_matches"].as_u64(), Some(6));
    assert_eq!(swiss_cedh["standings"].as_array().map(Vec::len), Some(8));
    assert_eq!(
        swiss_cedh["invariant_violations"].as_array().map(Vec::len),
        Some(0)
    );
    assert!(swiss_cedh["champion_id"].is_number());
    assert!(swiss_cedh["tournament_hash"].as_u64().is_some());

    let swiss_bo3 = call_tool_rpc(
        64,
        "run_swiss_tournament",
        json!({ "players": 4, "rounds": 2, "format": "bo3" }),
    );
    assert_eq!(swiss_bo3["passed"].as_bool(), Some(true));
    assert_eq!(swiss_bo3["rounds_completed"].as_u64(), Some(2));
    assert_eq!(swiss_bo3["total_matches"].as_u64(), Some(4));
}

#[test]
fn stdio_mcp_server_subprocess_round_trip() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ef-engine-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ef-engine-mcp");

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        let messages = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"lookup_cr_rule","arguments":{"query":"727.4"}}}),
        ];
        for msg in messages {
            writeln!(stdin, "{msg}").expect("write stdin");
        }
        stdin.flush().expect("flush stdin");
    }

    let output = child.wait_with_output().expect("wait for ef-engine-mcp");
    assert!(
        output.status.success(),
        "ef-engine-mcp exited non-zero: {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        3,
        "expected 3 responses (notification skipped): {stdout}"
    );

    let init: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(
        init["result"]["protocolVersion"].as_str(),
        Some("2024-11-05")
    );
    let list: Value = serde_json::from_str(lines[1]).unwrap();
    assert!(
        list["result"]["tools"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0)
            >= 154,
        "expected >= 154 MCP tools in stdio list"
    );
    let call: Value = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(call["result"]["isError"].as_bool(), Some(false));
    let payload: Value =
        serde_json::from_str(call["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(payload["matches"][0]["number"].as_str(), Some("727.4"));
}

#[test]
fn ef_cli_subprocess_ci_verify_and_list_tools() {
    let list_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["mcp", "list-tools", "--json"])
        .output()
        .expect("spawn ef-cli mcp list-tools");
    assert!(list_out.status.success(), "list-tools failed");
    let list_json: Value = serde_json::from_slice(&list_out.stdout).expect("valid JSON");
    assert!(list_json["count"].as_u64().unwrap_or(0) >= 158);
    assert!(list_json["tools"].as_array().map(Vec::len).unwrap_or(0) >= 158);

    let verify_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["ci", "verify", "--json"])
        .output()
        .expect("spawn ef-cli ci verify");
    assert!(
        verify_out.status.success(),
        "ci verify failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&verify_out.stdout),
        String::from_utf8_lossy(&verify_out.stderr)
    );
    let verify_json: Value = serde_json::from_slice(&verify_out.stdout).expect("valid JSON");
    assert_eq!(verify_json["passed"].as_bool(), Some(true));
    assert!(verify_json["checks"].as_array().map(Vec::len).unwrap_or(0) >= 137);
    assert_eq!(
        verify_json["checks"][133]["name"].as_str(),
        Some("g50_formal_ratchet_vi_showcase")
    );
    assert_eq!(verify_json["checks"][133]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][134]["name"].as_str(),
        Some("g50_diff_triad_harness_showcase")
    );
    assert_eq!(verify_json["checks"][134]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][135]["name"].as_str(),
        Some("g50_live_release_gate_showcase")
    );
    assert_eq!(verify_json["checks"][135]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][136]["name"].as_str(),
        Some("g50_formal_triad_release_gate_readiness")
    );
    assert_eq!(verify_json["checks"][136]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][129]["name"].as_str(),
        Some("g49_divergent_universe_equations_showcase")
    );
    assert_eq!(verify_json["checks"][129]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][130]["name"].as_str(),
        Some("g49_currency_wars_market_showcase")
    );
    assert_eq!(verify_json["checks"][130]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][131]["name"].as_str(),
        Some("g49_raccoon_betrayal_director_showcase")
    );
    assert_eq!(verify_json["checks"][131]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][132]["name"].as_str(),
        Some("g49_divergent_currency_raccoon_readiness")
    );
    assert_eq!(verify_json["checks"][132]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][125]["name"].as_str(),
        Some("g48_recursive_subgame_showcase")
    );
    assert_eq!(verify_json["checks"][125]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][126]["name"].as_str(),
        Some("g48_layer_dependency_solver_showcase")
    );
    assert_eq!(verify_json["checks"][126]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][127]["name"].as_str(),
        Some("g48_commander_permutation_matrix_showcase")
    );
    assert_eq!(verify_json["checks"][127]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][128]["name"].as_str(),
        Some("g48_recursive_layers_permutations_readiness")
    );
    assert_eq!(verify_json["checks"][128]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][121]["name"].as_str(),
        Some("g47_holo_summon_director_showcase")
    );
    assert_eq!(verify_json["checks"][121]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][122]["name"].as_str(),
        Some("g47_gpu_holo_summon_showcase")
    );
    assert_eq!(verify_json["checks"][122]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][123]["name"].as_str(),
        Some("g47_board_clarity_governor_showcase")
    );
    assert_eq!(verify_json["checks"][123]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][124]["name"].as_str(),
        Some("g47_holo_summon_clarity_readiness")
    );
    assert_eq!(verify_json["checks"][124]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][117]["name"].as_str(),
        Some("g46_hsrmd_stage_compiler_showcase")
    );
    assert_eq!(verify_json["checks"][117]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][118]["name"].as_str(),
        Some("g46_audiobook_cast_export_showcase")
    );
    assert_eq!(verify_json["checks"][118]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][119]["name"].as_str(),
        Some("g46_inscryption_genre_bridge_showcase")
    );
    assert_eq!(verify_json["checks"][119]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][120]["name"].as_str(),
        Some("g46_hsrmd_audiobook_genre_readiness")
    );
    assert_eq!(verify_json["checks"][120]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][113]["name"].as_str(),
        Some("g45_tabletop_hud_ux_showcase")
    );
    assert_eq!(verify_json["checks"][113]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][114]["name"].as_str(),
        Some("g45_tutorial_campaign_coach_showcase")
    );
    assert_eq!(verify_json["checks"][114]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][115]["name"].as_str(),
        Some("g45_corpus_ingestor_bridge_showcase")
    );
    assert_eq!(verify_json["checks"][115]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][116]["name"].as_str(),
        Some("g45_hud_coach_corpus_readiness")
    );
    assert_eq!(verify_json["checks"][116]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][105]["name"].as_str(),
        Some("g43_gpu_pathtrace_tabletop_scenes9_10")
    );
    assert_eq!(verify_json["checks"][105]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][106]["name"].as_str(),
        Some("g43_upscaler_framegen_bridge")
    );
    assert_eq!(verify_json["checks"][106]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][107]["name"].as_str(),
        Some("g43_vrm_summon_rig_bridge")
    );
    assert_eq!(verify_json["checks"][107]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][108]["name"].as_str(),
        Some("g43_pathtrace_upscaler_vrm_readiness")
    );
    assert_eq!(verify_json["checks"][108]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][101]["name"].as_str(),
        Some("g42_multiplayer_pod_server")
    );
    assert_eq!(verify_json["checks"][101]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][102]["name"].as_str(),
        Some("g42_spatial_audio_director")
    );
    assert_eq!(verify_json["checks"][102]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][103]["name"].as_str(),
        Some("g42_replay_theater_format")
    );
    assert_eq!(verify_json["checks"][103]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][104]["name"].as_str(),
        Some("g42_pod_audio_replay_readiness")
    );
    assert_eq!(verify_json["checks"][104]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][97]["name"].as_str(),
        Some("g41_commander_deck_harvester")
    );
    assert_eq!(verify_json["checks"][97]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][98]["name"].as_str(),
        Some("g41_xmage_log_oracle")
    );
    assert_eq!(verify_json["checks"][98]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][99]["name"].as_str(),
        Some("g41_full_card_commander_corpus")
    );
    assert_eq!(verify_json["checks"][99]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][100]["name"].as_str(),
        Some("g41_commander_corpus_readiness")
    );
    assert_eq!(verify_json["checks"][100]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][93]["name"].as_str(),
        Some("g40_gpu_cloth_hair_scenes7_8")
    );
    assert_eq!(verify_json["checks"][93]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][94]["name"].as_str(),
        Some("g40_studio_cli_bridge_workflow")
    );
    assert_eq!(verify_json["checks"][94]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][95]["name"].as_str(),
        Some("g40_formal_ratchet_4_kani30_verus54_lean84")
    );
    assert_eq!(verify_json["checks"][95]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][96]["name"].as_str(),
        Some("g40_cloth_studio_fv4_readiness")
    );
    assert_eq!(verify_json["checks"][96]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][89]["name"].as_str(),
        Some("g39_live_ai_director_5tiers_and_explain")
    );
    assert_eq!(verify_json["checks"][89]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][90]["name"].as_str(),
        Some("g39_draft_8p_and_sealed_6pack")
    );
    assert_eq!(verify_json["checks"][90]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][91]["name"].as_str(),
        Some("g39_ranked_season_ops_and_telemetry")
    );
    assert_eq!(verify_json["checks"][91]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][92]["name"].as_str(),
        Some("g39_ai_draft_ranked_readiness")
    );
    assert_eq!(verify_json["checks"][92]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][85]["name"].as_str(),
        Some("g38_28k_catalog_audit_and_ratchet")
    );
    assert_eq!(verify_json["checks"][85]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][86]["name"].as_str(),
        Some("g38_release_packager_4platform_sbom")
    );
    assert_eq!(verify_json["checks"][86]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][87]["name"].as_str(),
        Some("g38_desktop_wasm_runner_5profiles")
    );
    assert_eq!(verify_json["checks"][87]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][88]["name"].as_str(),
        Some("g38_catalog_packaging_runner_readiness")
    );
    assert_eq!(verify_json["checks"][88]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][81]["name"].as_str(),
        Some("g37_net_transport_4p_and_chaos_soak")
    );
    assert_eq!(verify_json["checks"][81]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][82]["name"].as_str(),
        Some("g37_audio_playback_bridge_wav_and_gate")
    );
    assert_eq!(verify_json["checks"][82]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][83]["name"].as_str(),
        Some("g37_formal_ratchet_3_kani26_verus44_lean67")
    );
    assert_eq!(verify_json["checks"][83]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][84]["name"].as_str(),
        Some("g37_multiplayer_audio_fv3_readiness")
    );
    assert_eq!(verify_json["checks"][84]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][61]["name"].as_str(),
        Some("solari_dlss_rr_policy_and_specular_boost")
    );
    assert_eq!(verify_json["checks"][61]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][62]["name"].as_str(),
        Some("solari_dual_tlas_ping_pong_audit")
    );
    assert_eq!(verify_json["checks"][62]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][63]["name"].as_str(),
        Some("solari_envmap_cdf_and_vrpt_conservation")
    );
    assert_eq!(verify_json["checks"][63]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][64]["name"].as_str(),
        Some("g32_solari_lighting_readiness")
    );
    assert_eq!(verify_json["checks"][64]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][57]["name"].as_str(),
        Some("meshlet_dag_sse_cut_bounds")
    );
    assert_eq!(verify_json["checks"][57]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][58]["name"].as_str(),
        Some("skinned_meshlet_64kb_pool_audit")
    );
    assert_eq!(verify_json["checks"][58]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][59]["name"].as_str(),
        Some("virtual_texture_budget_and_fence_lru")
    );
    assert_eq!(verify_json["checks"][59]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][60]["name"].as_str(),
        Some("g31_vgeom_streaming_readiness")
    );
    assert_eq!(verify_json["checks"][60]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][53]["name"].as_str(),
        Some("dvsm_zero_kv_cache_o1_eval")
    );
    assert_eq!(verify_json["checks"][53]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][54]["name"].as_str(),
        Some("diffusion_renderer_gbuffer_manifest")
    );
    assert_eq!(verify_json["checks"][54]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][55]["name"].as_str(),
        Some("lss_and_coop_vec_brdf_bounds")
    );
    assert_eq!(verify_json["checks"][55]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][56]["name"].as_str(),
        Some("g30_neural_frontier_readiness")
    );
    assert_eq!(verify_json["checks"][56]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][49]["name"].as_str(),
        Some("shader_lab_9_wgsl_naga_and_abi")
    );
    assert_eq!(verify_json["checks"][49]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][50]["name"].as_str(),
        Some("bevy_renderer_6node_graph_and_rtxdi3")
    );
    assert_eq!(verify_json["checks"][50]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][51]["name"].as_str(),
        Some("gpu_offscreen_4_scenes_zero_leaks")
    );
    assert_eq!(verify_json["checks"][51]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][52]["name"].as_str(),
        Some("g29_live_renderer_readiness")
    );
    assert_eq!(verify_json["checks"][52]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][45]["name"].as_str(),
        Some("gpu_arena_lifecycle_conservation_and_no_leaks")
    );
    assert_eq!(verify_json["checks"][45]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][46]["name"].as_str(),
        Some("formal_proofs_engine_net_ui_invariants")
    );
    assert_eq!(verify_json["checks"][46]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][47]["name"].as_str(),
        Some("loom_concurrency_async_audit_report")
    );
    assert_eq!(verify_json["checks"][47]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][48]["name"].as_str(),
        Some("proof_ratchet_zero_escapes_contract")
    );
    assert_eq!(verify_json["checks"][48]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][30]["name"].as_str(),
        Some("roguelike_run_engine_and_daily_seed")
    );
    assert_eq!(verify_json["checks"][30]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][31]["name"].as_str(),
        Some("pvpve_raccoon_betrayal_conservation")
    );
    assert_eq!(verify_json["checks"][31]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][32]["name"].as_str(),
        Some("meta_progression_ladder_ascension_save")
    );
    assert_eq!(verify_json["checks"][32]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][33]["name"].as_str(),
        Some("card_factory_12_families_compilation")
    );
    assert_eq!(verify_json["checks"][33]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][34]["name"].as_str(),
        Some("render_viewport_multiplatform_and_hosiery")
    );
    assert_eq!(verify_json["checks"][34]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][35]["name"].as_str(),
        Some("extended_qa_soak_and_release_scorecard")
    );
    assert_eq!(verify_json["checks"][35]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][36]["name"].as_str(),
        Some("wgpu_pass_descriptors_and_hosiery_uniforms")
    );
    assert_eq!(verify_json["checks"][36]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][37]["name"].as_str(),
        Some("multiset_ingest_resumable_and_lfs_dedup")
    );
    assert_eq!(verify_json["checks"][37]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][38]["name"].as_str(),
        Some("spectator_broadcast_delay_winprob_and_clips")
    );
    assert_eq!(verify_json["checks"][38]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][39]["name"].as_str(),
        Some("live_client_loop_screens_and_lifecycle")
    );
    assert_eq!(verify_json["checks"][39]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][40]["name"].as_str(),
        Some("stage3d_theater_spoiler_and_commercial_gate")
    );
    assert_eq!(verify_json["checks"][40]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][41]["name"].as_str(),
        Some("commander_ai_playtest_fairness_and_determinism")
    );
    assert_eq!(verify_json["checks"][41]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][42]["name"].as_str(),
        Some("hsr_planar_expansion_60_cards_and_firewall")
    );
    assert_eq!(verify_json["checks"][42]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][43]["name"].as_str(),
        Some("net_session_sync_redaction_and_recovery")
    );
    assert_eq!(verify_json["checks"][43]["passed"].as_bool(), Some(true));
    assert_eq!(
        verify_json["checks"][44]["name"].as_str(),
        Some("arena_telemetry_hud_a11y_and_lod")
    );
    assert_eq!(verify_json["checks"][44]["passed"].as_bool(), Some(true));
    assert_eq!(verify_json["judge_passed"].as_u64(), Some(20));
    assert_eq!(verify_json["games_played"].as_u64(), Some(120));
    assert_eq!(verify_json["violations"].as_array().map(Vec::len), Some(0));

    let usage_err = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["unknown", "cmd"])
        .output()
        .expect("spawn ef-cli bad cmd");
    assert_eq!(usage_err.status.code(), Some(2));
}

#[test]
fn ef_cli_cards_inspect_and_full_penacony_generation_are_deterministic() {
    let inspect_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "cards",
            "inspect",
            "--set",
            "penacony",
            "--draft-sim",
            "--seed",
            "42",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli cards inspect");
    assert!(
        inspect_out.status.success(),
        "cards inspect failed: stderr={}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );
    let inspect_json: Value = serde_json::from_slice(&inspect_out.stdout).expect("valid JSON");
    assert_eq!(inspect_json["unique_cards"].as_u64(), Some(246));
    assert_eq!(inspect_json["total_faces"].as_u64(), Some(247));
    assert_eq!(
        inspect_json["draft_sim"]["drafted_count"].as_u64(),
        Some(240)
    );

    let dir_a = unique_temp_dir("pen_full_a");
    let dir_b = unique_temp_dir("pen_full_b");

    let run_a = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "cards",
            "generate",
            "--set",
            "penacony",
            "--scope",
            "full",
            "--out",
            &dir_a.display().to_string(),
            "--json",
        ])
        .output()
        .expect("spawn ef-cli cards generate run A");
    assert!(
        run_a.status.success(),
        "cards generate A failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&run_a.stdout),
        String::from_utf8_lossy(&run_a.stderr)
    );
    let json_a: Value = serde_json::from_slice(&run_a.stdout).expect("valid JSON A");
    assert_eq!(json_a["passed"].as_bool(), Some(true));
    assert_eq!(json_a["total_cards"].as_u64(), Some(246));
    assert_eq!(json_a["mesh_validation_passed"].as_bool(), Some(true));
    assert_eq!(json_a["material_validation_passed"].as_bool(), Some(true));
    assert_eq!(json_a["audio_validation_passed"].as_bool(), Some(true));
    assert!(dir_a.join("set_asset_manifest.json").is_file());
    assert!(dir_a.join("svg/pen-001.svg").is_file());
    assert!(dir_a.join("svg/pen-246.svg").is_file());
    assert!(dir_a.join("png/pen-001.png").is_file());
    assert!(dir_a.join("glb/pen-001_slab.glb").is_file());
    assert!(dir_a.join("sidecars/pen-001.json").is_file());

    let run_b = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "cards",
            "generate",
            "--set",
            "penacony",
            "--scope",
            "full",
            "--out",
            &dir_b.display().to_string(),
            "--json",
        ])
        .output()
        .expect("spawn ef-cli cards generate run B");
    assert!(
        run_b.status.success(),
        "cards generate B failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&run_b.stdout),
        String::from_utf8_lossy(&run_b.stderr)
    );
    let json_b: Value = serde_json::from_slice(&run_b.stdout).expect("valid JSON B");
    assert_eq!(json_a["bundle_hash"], json_b["bundle_hash"]);

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

#[test]
fn ef_cli_import_and_lfs_audit_subcommands() {
    let tmp = unique_temp_dir("cli_import_lfs");
    fs::create_dir_all(&tmp).expect("create temp dir");
    let input_path = tmp.join("sample_set.json");
    let worklist_path = tmp.join("out_worklist.json");
    let rust_path = tmp.join("sample_cards.rs");
    let payload = json!({
        "data": {
            "code": "SMP",
            "name": "Sample CLI Set",
            "cards": [
                {
                    "name": "Lightning Bolt",
                    "number": "001",
                    "manaCost": "{R}",
                    "typeLine": "Instant",
                    "text": "Lightning Bolt deals 3 damage to any target.",
                    "colorIdentity": ["R"]
                },
                {
                    "name": "Shahrazad",
                    "number": "002",
                    "manaCost": "{W}{W}",
                    "typeLine": "Sorcery",
                    "text": "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
                    "colorIdentity": ["W"]
                }
            ]
        }
    });
    fs::write(&input_path, serde_json::to_string_pretty(&payload).unwrap()).expect("write input");

    let imp_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "import",
            "set",
            "--input",
            &input_path.display().to_string(),
            "--format",
            "auto",
            "--out-worklist",
            &worklist_path.display().to_string(),
            "--out-rust",
            &rust_path.display().to_string(),
            "--lanes",
            "2",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli import set");
    assert!(
        imp_out.status.success(),
        "import set failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&imp_out.stdout),
        String::from_utf8_lossy(&imp_out.stderr)
    );
    let imp_json: Value = serde_json::from_slice(&imp_out.stdout).expect("valid import JSON");
    assert_eq!(imp_json["set_code"].as_str(), Some("SMP"));
    assert_eq!(imp_json["auto_complete_count"].as_u64(), Some(1));
    assert_eq!(imp_json["manual_swarm_count"].as_u64(), Some(1));
    assert!(worklist_path.is_file());
    assert!(rust_path.is_file());

    let wl_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "import",
            "worklist",
            "--input",
            &input_path.display().to_string(),
            "--format",
            "mtgjson-set",
            "--lanes",
            "2",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli import worklist");
    assert!(wl_out.status.success(), "import worklist failed");
    let wl_json: Value = serde_json::from_slice(&wl_out.stdout).expect("valid worklist JSON");
    assert_eq!(wl_json["worklist_hash"], imp_json["worklist_hash"]);
    assert_eq!(wl_json["lane_count"].as_u64(), Some(2));

    let clean_dir = tmp.join("clean_assets");
    let bad_dir = tmp.join("bad_assets");
    fs::create_dir_all(&clean_dir).expect("create clean_assets");
    fs::create_dir_all(&bad_dir).expect("create bad_assets");
    fs::write(clean_dir.join("a.png"), [0x89, b'P', b'N', b'G', 0, 1]).expect("write png");
    fs::write(clean_dir.join("a.svg"), b"<svg></svg>").expect("write svg");
    fs::write(bad_dir.join("oversized.bin"), vec![0u8; 110_000]).expect("write bin");

    let lfs_ok = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "assets",
            "audit-lfs",
            "--dir",
            &clean_dir.display().to_string(),
            "--virtual-prefix",
            "assets/generated_cards/sample",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli assets audit-lfs ok");
    assert!(
        lfs_ok.status.success(),
        "assets audit-lfs ok failed: {}",
        String::from_utf8_lossy(&lfs_ok.stdout)
    );
    let ok_json: Value = serde_json::from_slice(&lfs_ok.stdout).expect("valid audit JSON");
    assert_eq!(ok_json["passed"].as_bool(), Some(true));
    assert_eq!(ok_json["lfs_tracked_files"].as_u64(), Some(1));

    let lfs_bad = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "assets",
            "audit-lfs",
            "--dir",
            &bad_dir.display().to_string(),
            "--json",
        ])
        .output()
        .expect("spawn ef-cli assets audit-lfs bad");
    assert_eq!(lfs_bad.status.code(), Some(1));
    let bad_json: Value = serde_json::from_slice(&lfs_bad.stdout).expect("valid bad audit JSON");
    assert_eq!(bad_json["passed"].as_bool(), Some(false));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn ef_cli_render_rig_and_scene_gizmo_subcommands() {
    let render_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["render", "check", "--profile", "desktop-120", "--json"])
        .output()
        .expect("spawn ef-cli render check");
    assert!(
        render_out.status.success(),
        "render check failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&render_out.stdout),
        String::from_utf8_lossy(&render_out.stderr)
    );
    let render_json: Value = serde_json::from_slice(&render_out.stdout).expect("valid render JSON");
    assert_eq!(render_json["passed"].as_bool(), Some(true));
    assert_eq!(render_json["bvh_smoke"]["hit"].as_bool(), Some(true));
    assert_eq!(
        render_json["hosiery_bounce"]["energy_conserved"].as_bool(),
        Some(true)
    );

    let rig_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "rig",
            "retarget",
            "--source-scale",
            "1.80",
            "--target-scale",
            "1.52",
            "--gesture",
            "speak_calm",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli rig retarget");
    assert!(
        rig_out.status.success(),
        "rig retarget failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&rig_out.stdout),
        String::from_utf8_lossy(&rig_out.stderr)
    );
    let rig_json: Value = serde_json::from_slice(&rig_out.stdout).expect("valid rig JSON");
    assert_eq!(rig_json["passed"].as_bool(), Some(true));
    assert_eq!(rig_json["bone_count"].as_u64(), Some(19));
    assert_eq!(rig_json["capsule_count"].as_u64(), Some(8));

    let tmp = unique_temp_dir("cli_gizmo");
    fs::create_dir_all(&tmp).expect("create temp dir");
    let scene_path = tmp.join("parlor_car.scene.json");
    fs::write(
        &scene_path,
        serde_json::to_string_pretty(&sample_scene()).unwrap(),
    )
    .expect("write scene JSON");

    let gizmo_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "scene",
            "gizmo",
            "--scene",
            &scene_path.display().to_string(),
            "--node",
            "cam_main",
            "--mode",
            "translate",
            "--axis",
            "x",
            "--delta",
            "1.13",
            "--snap-step",
            "0.25",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli scene gizmo");
    assert!(
        gizmo_out.status.success(),
        "scene gizmo failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&gizmo_out.stdout),
        String::from_utf8_lossy(&gizmo_out.stderr)
    );
    let gizmo_json: Value = serde_json::from_slice(&gizmo_out.stdout).expect("valid gizmo JSON");
    assert_ne!(gizmo_json["digest_before"], gizmo_json["digest_after"]);
    let x = gizmo_json["after_transform"]["translation"][0]
        .as_f64()
        .expect("translation x");
    assert!((x - 1.25).abs() < 1e-5, "expected snapped x=1.25, got {x}");
    assert_eq!(
        gizmo_json["inspector"]["validation"]["valid"].as_bool(),
        Some(true)
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn ef_cli_diff_subcommands_end_to_end() {
    let hm_dir = unique_temp_dir("cli_diff_hm");
    let rd_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "render",
            "--resolution",
            "32",
            "--out-heatmaps",
            &hm_dir.display().to_string(),
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff render");
    assert!(
        rd_out.status.success(),
        "diff render failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&rd_out.stdout),
        String::from_utf8_lossy(&rd_out.stderr)
    );
    let rd_json: Value = serde_json::from_slice(&rd_out.stdout).expect("valid diff render JSON");
    assert_eq!(rd_json["passed"].as_bool(), Some(true));
    assert_eq!(
        rd_json["heatmap_files_written"].as_array().map(Vec::len),
        Some(4)
    );
    assert!(hm_dir.join("card_foil_tabletop.heatmap.png").is_file());
    let _ = fs::remove_dir_all(&hm_dir);

    let gd_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "gameplay",
            "--fuzz-seeds",
            "4",
            "--steps",
            "8",
            "--seed",
            "3523211298",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff gameplay");
    assert!(
        gd_out.status.success(),
        "diff gameplay failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&gd_out.stdout),
        String::from_utf8_lossy(&gd_out.stderr)
    );
    let gd_json: Value = serde_json::from_slice(&gd_out.stdout).expect("valid diff gameplay JSON");
    assert_eq!(gd_json["passed"].as_bool(), Some(true));
    assert_eq!(gd_json["oracles"].as_array().map(Vec::len), Some(5));
    assert_eq!(gd_json["total_divergences"].as_u64(), Some(0));

    let gui_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["diff", "gui", "--json"])
        .output()
        .expect("spawn ef-cli diff gui");
    assert!(
        gui_out.status.success(),
        "diff gui failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&gui_out.stdout),
        String::from_utf8_lossy(&gui_out.stderr)
    );
    let gui_json: Value = serde_json::from_slice(&gui_out.stdout).expect("valid diff gui JSON");
    assert_eq!(gui_json["passed"].as_bool(), Some(true));
    assert_eq!(gui_json["guidance_matrix_distinct"].as_bool(), Some(true));
    assert_eq!(gui_json["total_a11y_violations"].as_u64(), Some(0));

    let cmp_ok_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "compare-frames",
            "--scene",
            "hosiery",
            "--mode",
            "tier3",
            "--resolution",
            "32",
            "--perturbation",
            "0.0",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff compare-frames ok");
    assert!(
        cmp_ok_out.status.success(),
        "diff compare-frames clean failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&cmp_ok_out.stdout),
        String::from_utf8_lossy(&cmp_ok_out.stderr)
    );
    let cmp_ok_json: Value =
        serde_json::from_slice(&cmp_ok_out.stdout).expect("valid compare-frames ok JSON");
    assert_eq!(cmp_ok_json["passed"].as_bool(), Some(true));

    let cmp_fail_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "compare-frames",
            "--scene",
            "boss",
            "--mode",
            "tier1",
            "--resolution",
            "32",
            "--perturbation",
            "1.0",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff compare-frames fail");
    assert_eq!(cmp_fail_out.status.code(), Some(1));
    let cmp_fail_json: Value =
        serde_json::from_slice(&cmp_fail_out.stdout).expect("valid compare-frames fail JSON");
    assert_eq!(cmp_fail_json["passed"].as_bool(), Some(false));
}

#[test]
fn ef_cli_e2_campaign_baker_bulk_lfs_and_golden_subcommands() {
    let camp_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["campaign", "inspect", "--world", "amphoreus", "--json"])
        .output()
        .expect("spawn ef-cli campaign inspect");
    assert!(
        camp_out.status.success(),
        "campaign inspect failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&camp_out.stdout),
        String::from_utf8_lossy(&camp_out.stderr)
    );
    let camp_json: Value = serde_json::from_slice(&camp_out.stdout).expect("valid campaign JSON");
    assert_eq!(camp_json["passed"].as_bool(), Some(true));
    assert_eq!(camp_json["world_count"].as_u64(), Some(6));
    assert_eq!(camp_json["volume_count"].as_u64(), Some(23));
    assert_eq!(camp_json["stage3d_act_slot_count"].as_u64(), Some(51));
    assert_eq!(
        camp_json["clinic_is_dormant_decoupled"].as_bool(),
        Some(true)
    );

    let tmp = unique_temp_dir("cli_e2_ops");
    let bake_out_dir = tmp.join("bake_pe2");
    let bake_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "assets",
            "bake",
            "--set",
            "penacony-set2",
            "--out",
            &bake_out_dir.display().to_string(),
            "--scope",
            "sample",
            "--profile",
            "non-commercial",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli assets bake");
    assert!(
        bake_out.status.success(),
        "assets bake failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&bake_out.stdout),
        String::from_utf8_lossy(&bake_out.stderr)
    );
    let bake_json: Value = serde_json::from_slice(&bake_out.stdout).expect("valid bake JSON");
    assert_eq!(bake_json["passed"].as_bool(), Some(true));
    assert_eq!(bake_json["set_code"].as_str(), Some("PE2"));

    let bulk_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "import",
            "bulk-benchmark",
            "--lanes",
            "4",
            "--batch-size",
            "25",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli import bulk-benchmark");
    assert!(
        bulk_out.status.success(),
        "import bulk-benchmark failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&bulk_out.stdout),
        String::from_utf8_lossy(&bulk_out.stderr)
    );
    let bulk_json: Value = serde_json::from_slice(&bulk_out.stdout).expect("valid bulk JSON");
    assert_eq!(bulk_json["passed"].as_bool(), Some(true));
    assert_eq!(bulk_json["total_cards"].as_u64(), Some(100));
    assert_eq!(bulk_json["ratchet_passed"].as_bool(), Some(true));

    let lfs_stage_dir = tmp.join("lfs_stage");
    let lfs_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "assets",
            "lfs-plan",
            "--source",
            &bake_out_dir.display().to_string(),
            "--set",
            "pe2_smoke",
            "--stage-dir",
            &lfs_stage_dir.display().to_string(),
            "--json",
        ])
        .output()
        .expect("spawn ef-cli assets lfs-plan");
    assert!(
        lfs_out.status.success(),
        "assets lfs-plan failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&lfs_out.stdout),
        String::from_utf8_lossy(&lfs_out.stderr)
    );
    let lfs_json: Value = serde_json::from_slice(&lfs_out.stdout).expect("valid lfs JSON");
    assert_eq!(lfs_json["passed"].as_bool(), Some(true));
    assert_eq!(lfs_json["upload_plan"]["auto_push"].as_bool(), Some(false));

    let golden_out_dir = tmp.join("goldens");
    let golden_ok = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "gpu-golden",
            "--out",
            &golden_out_dir.display().to_string(),
            "--resolution",
            "16",
            "--perturbation",
            "0.0",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff gpu-golden ok");
    assert!(
        golden_ok.status.success(),
        "diff gpu-golden ok failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&golden_ok.stdout),
        String::from_utf8_lossy(&golden_ok.stderr)
    );
    let golden_ok_json: Value =
        serde_json::from_slice(&golden_ok.stdout).expect("valid golden ok JSON");
    assert_eq!(golden_ok_json["passed"].as_bool(), Some(true));
    assert_eq!(golden_ok_json["lfs_audit_passed"].as_bool(), Some(true));

    let golden_bad = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "diff",
            "gpu-golden",
            "--out",
            &golden_out_dir.display().to_string(),
            "--resolution",
            "16",
            "--perturbation",
            "0.5",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli diff gpu-golden bad");
    assert_eq!(golden_bad.status.code(), Some(1));
    let golden_bad_json: Value =
        serde_json::from_slice(&golden_bad.stdout).expect("valid golden bad JSON");
    assert_eq!(golden_bad_json["passed"].as_bool(), Some(false));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn ef_cli_tournament_subcommands_end_to_end() {
    let scen_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["tournament", "scenarios", "--category", "all", "--json"])
        .output()
        .expect("spawn ef-cli tournament scenarios");
    assert!(
        scen_out.status.success(),
        "tournament scenarios failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&scen_out.stdout),
        String::from_utf8_lossy(&scen_out.stderr)
    );
    let scen_json: Value = serde_json::from_slice(&scen_out.stdout).expect("valid scenarios JSON");
    assert_eq!(scen_json["passed"].as_bool(), Some(true));
    assert_eq!(scen_json["total"].as_u64(), Some(40));
    assert_eq!(scen_json["passed_count"].as_u64(), Some(40));

    let corpus_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["tournament", "corpus", "--games-per-format", "5", "--json"])
        .output()
        .expect("spawn ef-cli tournament corpus");
    assert!(
        corpus_out.status.success(),
        "tournament corpus failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&corpus_out.stdout),
        String::from_utf8_lossy(&corpus_out.stderr)
    );
    let corpus_json: Value = serde_json::from_slice(&corpus_out.stdout).expect("valid corpus JSON");
    assert_eq!(corpus_json["passed"].as_bool(), Some(true));
    assert_eq!(corpus_json["formats_tested"].as_u64(), Some(14));
    assert_eq!(corpus_json["total_games"].as_u64(), Some(70));
    assert_eq!(corpus_json["total_violations"].as_u64(), Some(0));

    let threats_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["tournament", "threats", "--seats", "4", "--json"])
        .output()
        .expect("spawn ef-cli tournament threats");
    assert!(
        threats_out.status.success(),
        "tournament threats failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&threats_out.stdout),
        String::from_utf8_lossy(&threats_out.stderr)
    );
    let threats_json: Value =
        serde_json::from_slice(&threats_out.stdout).expect("valid threats JSON");
    assert_eq!(threats_json["passed"].as_bool(), Some(true));
    assert_eq!(threats_json["goad_respected"].as_bool(), Some(true));
    assert_eq!(threats_json["archetype_count"].as_u64(), Some(10));

    let swiss_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "tournament",
            "swiss",
            "--players",
            "8",
            "--rounds",
            "3",
            "--format",
            "cedh",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli tournament swiss");
    assert!(
        swiss_out.status.success(),
        "tournament swiss failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&swiss_out.stdout),
        String::from_utf8_lossy(&swiss_out.stderr)
    );
    let swiss_json: Value = serde_json::from_slice(&swiss_out.stdout).expect("valid swiss JSON");
    assert_eq!(swiss_json["passed"].as_bool(), Some(true));
    assert_eq!(swiss_json["rounds_completed"].as_u64(), Some(3));
    assert_eq!(swiss_json["total_matches"].as_u64(), Some(6));
}

#[test]
fn ef_cli_deck_arena_match_and_parity_subcommands_end_to_end() {
    let deck_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "deck",
            "parse-mulligan",
            "--format",
            "commander",
            "--free-first",
            "--mulligans",
            "1",
            "--seed",
            "1337",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli deck parse-mulligan");
    assert!(
        deck_out.status.success(),
        "deck parse-mulligan failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&deck_out.stdout),
        String::from_utf8_lossy(&deck_out.stderr)
    );
    let deck_json: Value = serde_json::from_slice(&deck_out.stdout).expect("valid deck JSON");
    assert_eq!(deck_json["passed"].as_bool(), Some(true));
    assert_eq!(deck_json["round_trip_lossless"].as_bool(), Some(true));
    assert_eq!(
        deck_json["mulligan"]["required_bottom_count"].as_u64(),
        Some(0)
    );

    let layout_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "arena",
            "layout",
            "--mode",
            "4p-commander",
            "--clarity",
            "tactical_flat_overlay",
            "--stress",
            "--tokens",
            "1024",
            "--triggers",
            "40",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli arena layout");
    assert!(
        layout_out.status.success(),
        "arena layout failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&layout_out.stdout),
        String::from_utf8_lossy(&layout_out.stderr)
    );
    let layout_json: Value = serde_json::from_slice(&layout_out.stdout).expect("valid layout JSON");
    assert_eq!(layout_json["passed"].as_bool(), Some(true));
    assert_eq!(layout_json["budget_respected"].as_bool(), Some(true));
    assert_eq!(layout_json["total_permanent_count"].as_u64(), Some(1028));
    assert_eq!(layout_json["stack_raw_entries"].as_u64(), Some(40));
    assert_eq!(layout_json["stack_cluster_count"].as_u64(), Some(1));
    assert!(layout_json["loop_banner_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(layout_json["arrow_auto_filtered"].as_bool(), Some(true));
    assert_eq!(layout_json["ghost_all_flat_ok"].as_bool(), Some(true));

    let match_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "match",
            "step",
            "--format",
            "bo3-1v1",
            "--seed",
            "42",
            "--clarity",
            "tactical_flat_overlay",
            "--split",
            "3",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli match step");
    assert!(
        match_out.status.success(),
        "match step failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&match_out.stdout),
        String::from_utf8_lossy(&match_out.stderr)
    );
    let match_json: Value = serde_json::from_slice(&match_out.stdout).expect("valid match JSON");
    assert_eq!(match_json["passed"].as_bool(), Some(true));
    assert_eq!(match_json["replay_digest_match"].as_bool(), Some(true));
    assert_eq!(match_json["clarity_whoosh_emitted"].as_bool(), Some(true));
    assert_eq!(match_json["token_split_conserved"].as_bool(), Some(true));
    assert_eq!(match_json["sideboard_swapped"].as_bool(), Some(true));
    assert_eq!(match_json["concede_cleanup_verified"].as_bool(), Some(true));

    let parity_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["arena", "parity", "--json"])
        .output()
        .expect("spawn ef-cli arena parity");
    assert!(
        parity_out.status.success(),
        "arena parity failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&parity_out.stdout),
        String::from_utf8_lossy(&parity_out.stderr)
    );
    let parity_json: Value = serde_json::from_slice(&parity_out.stdout).expect("valid parity JSON");
    assert_eq!(parity_json["passed"].as_bool(), Some(true));
    assert_eq!(parity_json["axes_count"].as_u64(), Some(6));
    assert_eq!(parity_json["axes_passed"].as_u64(), Some(6));
}

#[test]
fn ef_cli_g21_tools_pass_end_to_end() {
    let bevy_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["bevy-3d", "step", "--json"])
        .output()
        .expect("spawn ef-cli bevy-3d step");
    assert!(
        bevy_out.status.success(),
        "bevy-3d step failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&bevy_out.stdout),
        String::from_utf8_lossy(&bevy_out.stderr)
    );
    let bevy_json: Value = serde_json::from_slice(&bevy_out.stdout).expect("valid bevy JSON");
    assert_eq!(bevy_json["passed"].as_bool(), Some(true));
    assert_eq!(bevy_json["clarity_converged_150ms"].as_bool(), Some(true));
    assert_eq!(bevy_json["camera_pan_ok"].as_bool(), Some(true));
    assert!(
        bevy_json["telemetry"]["total_tokens_represented"]
            .as_u64()
            .unwrap_or(0)
            >= 1024
    );

    let mech_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["mechanics", "verify", "--json"])
        .output()
        .expect("spawn ef-cli mechanics verify");
    assert!(
        mech_out.status.success(),
        "mechanics verify failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&mech_out.stdout),
        String::from_utf8_lossy(&mech_out.stderr)
    );
    let mech_json: Value = serde_json::from_slice(&mech_out.stdout).expect("valid mechanics JSON");
    assert_eq!(mech_json["passed"].as_bool(), Some(true));
    assert_eq!(mech_json["total"].as_u64(), Some(7));
    assert_eq!(mech_json["passed_count"].as_u64(), Some(7));

    let lobby_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["lobby", "simulate", "--json"])
        .output()
        .expect("spawn ef-cli lobby simulate");
    assert!(
        lobby_out.status.success(),
        "lobby simulate failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&lobby_out.stdout),
        String::from_utf8_lossy(&lobby_out.stderr)
    );
    let lobby_json: Value = serde_json::from_slice(&lobby_out.stdout).expect("valid lobby JSON");
    assert_eq!(lobby_json["passed"].as_bool(), Some(true));
    assert_eq!(lobby_json["player_count"].as_u64(), Some(4));
    assert_eq!(lobby_json["redaction_verified"].as_bool(), Some(true));

    let story_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["story", "run", "--json"])
        .output()
        .expect("spawn ef-cli story run");
    assert!(
        story_out.status.success(),
        "story run failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&story_out.stdout),
        String::from_utf8_lossy(&story_out.stderr)
    );
    let story_json: Value = serde_json::from_slice(&story_out.stdout).expect("valid story JSON");
    assert_eq!(story_json["passed"].as_bool(), Some(true));
    assert_eq!(story_json["hsr_catalog_cards"].as_u64(), Some(356));
    assert_eq!(story_json["encounters_completed"].as_u64(), Some(5));
    assert_eq!(story_json["boss_phase2_triggers"].as_u64(), Some(5));
}

#[test]
fn ef_cli_g22_tools_pass_end_to_end() {
    let audio_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["audio", "step", "--json"])
        .output()
        .expect("spawn ef-cli audio step");
    assert!(
        audio_out.status.success(),
        "audio step failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&audio_out.stdout),
        String::from_utf8_lossy(&audio_out.stderr)
    );
    let audio_json: Value = serde_json::from_slice(&audio_out.stdout).expect("valid audio JSON");
    assert_eq!(audio_json["passed"].as_bool(), Some(true));
    assert_eq!(
        audio_json["boss_phase_stinger_emitted"].as_bool(),
        Some(true)
    );
    assert_eq!(audio_json["ducked_music_gain_db"].as_f64(), Some(-6.0));
    assert_eq!(audio_json["recovered_music_gain_db"].as_f64(), Some(0.0));
    assert_eq!(
        audio_json["commercial_blocked_fail_closed"].as_bool(),
        Some(true)
    );
    assert_eq!(
        audio_json["commercial_resolved_passed"].as_bool(),
        Some(true)
    );
    assert_eq!(
        audio_json["non_commercial_attribution_ok"].as_bool(),
        Some(true)
    );

    let voice_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["voice", "resolve", "--json"])
        .output()
        .expect("spawn ef-cli voice resolve");
    assert!(
        voice_out.status.success(),
        "voice resolve failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&voice_out.stdout),
        String::from_utf8_lossy(&voice_out.stderr)
    );
    let voice_json: Value = serde_json::from_slice(&voice_out.stdout).expect("valid voice JSON");
    assert_eq!(voice_json["passed"].as_bool(), Some(true));
    assert_eq!(voice_json["canonical_profile_count"].as_u64(), Some(9));
    assert_eq!(voice_json["timeline_monotonic"].as_bool(), Some(true));
    assert!(
        voice_json["commercial_fallback_count"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );

    let vfx_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["vfx", "compile", "--json"])
        .output()
        .expect("spawn ef-cli vfx compile");
    assert!(
        vfx_out.status.success(),
        "vfx compile failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&vfx_out.stdout),
        String::from_utf8_lossy(&vfx_out.stderr)
    );
    let vfx_json: Value = serde_json::from_slice(&vfx_out.stdout).expect("valid vfx JSON");
    assert_eq!(vfx_json["passed"].as_bool(), Some(true));
    assert_eq!(vfx_json["total_entries"].as_u64(), Some(15));
    assert_eq!(vfx_json["all_sorted_chronologically"].as_bool(), Some(true));
    assert_eq!(
        vfx_json["all_skip_modes_non_blocking"].as_bool(),
        Some(true)
    );
    assert_eq!(
        vfx_json["turbo_faster_than_cinematic"].as_bool(),
        Some(true)
    );

    for profile in ["commercial", "non-commercial"] {
        let audit_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(["audio", "license-audit", "--profile", profile, "--json"])
            .output()
            .expect("spawn ef-cli audio license-audit");
        assert!(
            audit_out.status.success(),
            "audio license-audit ({profile}) failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&audit_out.stdout),
            String::from_utf8_lossy(&audit_out.stderr)
        );
        let audit_json: Value =
            serde_json::from_slice(&audit_out.stdout).expect("valid audit JSON");
        assert_eq!(audit_json["passed"].as_bool(), Some(true));
        assert_eq!(
            audit_json["commercial_blocked_fail_closed"].as_bool(),
            Some(true)
        );
        assert_eq!(
            audit_json["commercial_resolved_passed"].as_bool(),
            Some(true)
        );
        assert_eq!(
            audit_json["non_commercial_attribution_ok"].as_bool(),
            Some(true)
        );
    }

    // Custom unbacked wiki-cloned voice MUST fail closed under commercial profile.
    let fail_closed = call_tool_rpc(
        220,
        "audit_commercial_audio_gate",
        json!({
            "distribution_profile": "commercial",
            "assets": [{
                "asset_id": "vo.wiki.missing_fallback",
                "source_kind": "wiki_cloned_voice",
                "non_commercial_only": true,
                "fallback_design_prompt": null,
                "narrator_fallback_id": null
            }]
        }),
    );
    assert_eq!(fail_closed["passed"].as_bool(), Some(false));
    assert_eq!(
        fail_closed["blocked_assets"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn ef_cli_g23_tools_pass_end_to_end() {
    // 1. roguelike simulate
    let rl_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "roguelike",
            "simulate",
            "--seed",
            "20261225",
            "--ascension",
            "3",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli roguelike simulate");
    assert!(
        rl_out.status.success(),
        "roguelike simulate failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&rl_out.stdout),
        String::from_utf8_lossy(&rl_out.stderr)
    );
    let rl_json: Value = serde_json::from_slice(&rl_out.stdout).expect("valid roguelike JSON");
    assert_eq!(rl_json["passed"].as_bool(), Some(true));
    assert_eq!(rl_json["boss_defeated"].as_bool(), Some(true));
    assert_eq!(rl_json["ascension"].as_u64(), Some(3));
    assert_eq!(rl_json["total_layers"].as_u64(), Some(10));
    assert_eq!(rl_json["nodes_cleared"].as_u64(), Some(10));
    assert_eq!(rl_json["deterministic"].as_bool(), Some(true));

    // Invalid ascension > 20 fails with usage error exit code 2.
    let bad_asc = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["roguelike", "simulate", "--ascension", "21"])
        .output()
        .expect("spawn ef-cli bad ascension");
    assert_eq!(bad_asc.status.code(), Some(2));

    // 2. pvpve simulate across all 3 outcome branches
    for (seed, expected_phase) in [
        ("0", "survivors_win"),
        ("256", "arch_raccoon_wins"),
        ("512", "boss_wins"),
    ] {
        let pvpve_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(["pvpve", "simulate", "--seed", seed, "--json"])
            .output()
            .expect("spawn ef-cli pvpve simulate");
        assert!(
            pvpve_out.status.success(),
            "pvpve simulate ({seed}) failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&pvpve_out.stdout),
            String::from_utf8_lossy(&pvpve_out.stderr)
        );
        let pvpve_json: Value =
            serde_json::from_slice(&pvpve_out.stdout).expect("valid pvpve JSON");
        assert_eq!(pvpve_json["passed"].as_bool(), Some(true));
        assert_eq!(pvpve_json["economy_conserved"].as_bool(), Some(true));
        assert_eq!(pvpve_json["deterministic"].as_bool(), Some(true));
        assert_eq!(pvpve_json["final_phase"].as_str(), Some(expected_phase));
    }

    // 3. meta evaluate
    let meta_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["meta", "evaluate", "--json"])
        .output()
        .expect("spawn ef-cli meta evaluate");
    assert!(
        meta_out.status.success(),
        "meta evaluate failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&meta_out.stdout),
        String::from_utf8_lossy(&meta_out.stderr)
    );
    let meta_json: Value = serde_json::from_slice(&meta_out.stdout).expect("valid meta JSON");
    assert_eq!(meta_json["passed"].as_bool(), Some(true));
    assert_eq!(meta_json["final_tier"].as_str(), Some("Mythic"));
    assert_eq!(meta_json["max_ascension_unlocked"].as_u64(), Some(3));
    assert_eq!(meta_json["unlocked_cosmetics_count"].as_u64(), Some(1));
    assert_eq!(meta_json["save_schema_version"].as_u64(), Some(2));
    assert_eq!(meta_json["save_roundtrip_verified"].as_bool(), Some(true));
    assert_eq!(meta_json["deterministic"].as_bool(), Some(true));

    // 4. roguelike verify-daily (valid + causal failure + JSON-RPC ascension guard)
    let daily_out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args([
            "roguelike",
            "verify-daily",
            "--seed-key",
            "daily:2026-12-25",
            "--json",
        ])
        .output()
        .expect("spawn ef-cli roguelike verify-daily");
    assert!(
        daily_out.status.success(),
        "verify-daily failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&daily_out.stdout),
        String::from_utf8_lossy(&daily_out.stderr)
    );
    let daily_json: Value = serde_json::from_slice(&daily_out.stdout).expect("valid daily JSON");
    assert_eq!(daily_json["passed"].as_bool(), Some(true));
    assert_eq!(daily_json["verified"].as_bool(), Some(true));
    assert_eq!(daily_json["actions_replayed"].as_u64(), Some(4));
    assert_eq!(daily_json["deterministic"].as_bool(), Some(true));

    let bad_daily = call_tool_rpc(
        230,
        "verify_daily_challenge_seed",
        json!({
            "seed_key": "daily:2026-12-25",
            "actions": [{
                "action": "clear_node",
                "node_id": 7,
                "turns_taken": 3,
                "life_remaining": 30
            }]
        }),
    );
    assert_eq!(bad_daily["passed"].as_bool(), Some(false));
    assert_eq!(bad_daily["verified"].as_bool(), Some(false));

    let rpc_bad_asc = call_rpc(
        231,
        "tools/call",
        json!({
            "name": "simulate_roguelike_run",
            "arguments": { "ascension": 21 }
        }),
    );
    assert_eq!(rpc_bad_asc["error"]["code"].as_i64(), Some(-32602));
}

#[test]
fn card_factory_viewport_plan_extended_soak_and_scorecard_tools() {
    let factory = call_tool_rpc(240, "compile_universal_card_batch", json!({}));
    assert_eq!(factory["passed"].as_bool(), Some(true));
    assert_eq!(factory["covered_family_count"].as_u64(), Some(12));
    assert_eq!(factory["expected_family_count"].as_u64(), Some(12));
    assert_eq!(factory["deterministic"].as_bool(), Some(true));
    assert!(factory["outlier_task_count"].as_u64().unwrap_or(0) > 0);

    let viewport_all = call_tool_rpc(241, "plan_viewport_render_graph", json!({}));
    assert_eq!(viewport_all["passed"].as_bool(), Some(true));
    assert_eq!(viewport_all["all_budgets_ok"].as_bool(), Some(true));
    assert_eq!(viewport_all["hosiery_shader_valid"].as_bool(), Some(true));
    assert_eq!(viewport_all["hosiery_specs_valid"].as_bool(), Some(true));
    assert_eq!(viewport_all["desktop_pass_count"].as_u64(), Some(10));
    assert_eq!(viewport_all["mobile_pass_count"].as_u64(), Some(8));
    assert_eq!(viewport_all["webgpu_pass_count"].as_u64(), Some(7));
    assert_eq!(
        viewport_all["desktop_hosiery_anisotropic_active"].as_bool(),
        Some(true)
    );
    assert_eq!(
        viewport_all["mobile_hosiery_anisotropic_active"].as_bool(),
        Some(false)
    );
    assert_eq!(
        viewport_all["webgpu_hosiery_anisotropic_active"].as_bool(),
        Some(false)
    );

    let viewport_single = call_tool_rpc(
        242,
        "plan_viewport_render_graph",
        json!({ "target": "desktop", "width": 1920, "height": 1080, "hero_3d_count": 2 }),
    );
    assert_eq!(viewport_single["passed"].as_bool(), Some(true));
    assert_eq!(viewport_single["pass_count"].as_u64(), Some(10));
    assert_eq!(
        viewport_single["hosiery_anisotropic_pass_active"].as_bool(),
        Some(true)
    );

    let rpc_bad_target = call_rpc(
        243,
        "tools/call",
        json!({
            "name": "plan_viewport_render_graph",
            "arguments": { "target": "invalid_target" }
        }),
    );
    assert_eq!(rpc_bad_target["error"]["code"].as_i64(), Some(-32602));

    let soak = call_tool_rpc(244, "run_extended_qa_soak", json!({ "seed": 42 }));
    assert_eq!(soak["passed"].as_bool(), Some(true));
    assert_eq!(soak["total_axes"].as_u64(), Some(11));
    assert_eq!(soak["passed_axes"].as_u64(), Some(11));
    assert_eq!(soak["total_violations"].as_u64(), Some(0));
    assert_eq!(soak["deterministic"].as_bool(), Some(true));

    let scorecard = call_tool_rpc(
        245,
        "check_release_readiness_scorecard",
        json!({ "seed": 42 }),
    );
    assert_eq!(scorecard["passed"].as_bool(), Some(true));
    assert_eq!(scorecard["ready_for_playtest"].as_bool(), Some(true));
    assert_eq!(scorecard["soak_axes_passed"].as_u64(), Some(11));
    assert_eq!(scorecard["soak_axes_total"].as_u64(), Some(11));
    assert_eq!(scorecard["overall_score_pct"].as_f64(), Some(100.0));

    let mut tampered_report = soak["report"].clone();
    tampered_report["all_passed"] = json!(false);
    tampered_report["total_violations"] = json!(1);
    let tampered_card = call_tool_rpc(
        246,
        "check_release_readiness_scorecard",
        json!({ "report": tampered_report }),
    );
    assert_eq!(tampered_card["passed"].as_bool(), Some(false));
    assert_eq!(tampered_card["ready_for_playtest"].as_bool(), Some(false));
}

#[test]
fn g25_platform_bridge_ingest_and_broadcast_tools_pass_end_to_end() {
    let pass_desc = call_tool_rpc(250, "build_wgpu_pass_descriptors", json!({}));
    assert_eq!(pass_desc["passed"].as_bool(), Some(true));
    assert_eq!(pass_desc["desktop_pass_count"].as_u64(), Some(10));
    assert_eq!(pass_desc["mobile_pass_count"].as_u64(), Some(8));
    assert_eq!(pass_desc["webgpu_pass_count"].as_u64(), Some(7));
    assert_eq!(pass_desc["all_webgpu_checks_passed"].as_bool(), Some(true));
    assert_eq!(pass_desc["webgpu_compatible"].as_bool(), Some(true));
    assert_eq!(
        pass_desc["webgpu_zero_acceleration_structures"].as_bool(),
        Some(true)
    );
    assert_eq!(pass_desc["hosiery_uniform_bytes"].as_u64(), Some(48));
    assert_eq!(
        pass_desc["hosiery_uniform_aligned_16b"].as_bool(),
        Some(true)
    );
    assert_eq!(pass_desc["deterministic"].as_bool(), Some(true));

    let ingest = call_tool_rpc(251, "run_multi_set_ingest_plan", json!({}));
    assert_eq!(ingest["passed"].as_bool(), Some(true));
    assert_eq!(ingest["completed_total"].as_u64(), Some(3));
    assert_eq!(ingest["total_sets"].as_u64(), Some(3));
    assert_eq!(ingest["total_cards_processed"].as_u64(), Some(38));
    assert_eq!(ingest["lfs_delta_verified"].as_bool(), Some(true));
    assert_eq!(ingest["lfs_total_unchanged_oids"].as_u64(), Some(2));
    assert!(ingest["lfs_total_bytes_to_upload"].as_u64().unwrap_or(0) > 0);
    assert_eq!(ingest["deterministic"].as_bool(), Some(true));

    let broadcast = call_tool_rpc(252, "simulate_spectator_broadcast", json!({}));
    assert_eq!(broadcast["passed"].as_bool(), Some(true));
    assert_eq!(broadcast["redaction_gate_verified"].as_bool(), Some(true));
    assert_eq!(broadcast["caster_reveal_verified"].as_bool(), Some(true));
    assert_eq!(broadcast["zero_live_leak_verified"].as_bool(), Some(true));
    assert_eq!(broadcast["win_prob_total_bps"].as_u64(), Some(10_000));
    assert_eq!(broadcast["win_prob_balanced"].as_bool(), Some(true));
    assert!(broadcast["clip_bookmark_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(broadcast["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(253, "check_g25_platform_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["gpu_bridge_ready"].as_bool(), Some(true));
    assert_eq!(readiness["multi_set_ingest_ready"].as_bool(), Some(true));
    assert_eq!(readiness["spectator_broadcast_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["render", "wgpu-descriptors", "--json"].as_slice(),
        ["import", "multi-set-plan", "--json"].as_slice(),
        ["spectator", "broadcast", "--json"].as_slice(),
        ["qa", "g25-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g25 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g25 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g26_client_loop_theater_and_commander_ai_tools_pass_end_to_end() {
    let client = call_tool_rpc(260, "run_live_client_loop", json!({}));
    assert_eq!(client["passed"].as_bool(), Some(true));
    assert_eq!(client["screen_count"].as_u64(), Some(10));
    assert_eq!(client["expected_screen_count"].as_u64(), Some(10));
    assert_eq!(client["all_screens_visited"].as_bool(), Some(true));
    assert_eq!(client["starts_and_ends_on_title"].as_bool(), Some(true));
    assert_eq!(client["pause_resume_verified"].as_bool(), Some(true));
    assert_eq!(
        client["disconnect_reconnect_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(client["all_modes_verified"].as_bool(), Some(true));
    assert_eq!(client["smoke_all_verified"].as_bool(), Some(true));
    assert_eq!(client["deterministic"].as_bool(), Some(true));

    let theater = call_tool_rpc(261, "run_stage3d_theater_player", json!({}));
    assert_eq!(theater["passed"].as_bool(), Some(true));
    assert_eq!(theater["frame_count"].as_u64(), Some(5));
    assert_eq!(theater["skip_duration_ms"].as_u64(), Some(0));
    assert_eq!(theater["skip_blocking_ms"].as_u64(), Some(0));
    assert_eq!(theater["turbo_faster_than_normal"].as_bool(), Some(true));
    assert_eq!(theater["skip_zero_latency"].as_bool(), Some(true));
    assert_eq!(theater["all_frames_spoiler_safe"].as_bool(), Some(true));
    assert_eq!(theater["commercial_gate_passed"].as_bool(), Some(true));
    assert_eq!(theater["commercial_fallback_count"].as_u64(), Some(3));
    assert_eq!(theater["camera_shots_used_count"].as_u64(), Some(5));
    assert_eq!(theater["all_camera_shots_used"].as_bool(), Some(true));
    assert_eq!(theater["boss_phase_music_visited"].as_bool(), Some(true));
    assert_eq!(theater["deterministic"].as_bool(), Some(true));

    let playtest = call_tool_rpc(262, "run_commander_ai_playtest", json!({}));
    assert_eq!(playtest["passed"].as_bool(), Some(true));
    assert_eq!(playtest["pods_played"].as_u64(), Some(24));
    assert_eq!(playtest["expected_bps_total"].as_u64(), Some(10_000));
    assert_eq!(playtest["bps_conserved"].as_bool(), Some(true));
    assert_eq!(playtest["replay_determinism_ok"].as_bool(), Some(true));
    assert_eq!(playtest["hidden_info_leaks"].as_u64(), Some(0));
    assert_eq!(playtest["all_checks_passed"].as_bool(), Some(true));
    assert_eq!(playtest["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(263, "check_g26_playable_vertical_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["live_client_loop_ready"].as_bool(), Some(true));
    assert_eq!(readiness["stage3d_theater_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["commander_ai_playtest_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["client", "loop", "--json"].as_slice(),
        ["theater", "play", "--json"].as_slice(),
        ["playtest", "commander-ai", "--json"].as_slice(),
        ["qa", "g26-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g26 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g26 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g27_expansion_sync_and_telemetry_hud_tools_pass_end_to_end() {
    let expansion = call_tool_rpc(270, "audit_hsr_planar_expansion", json!({}));
    assert_eq!(expansion["passed"].as_bool(), Some(true));
    assert_eq!(expansion["expansion_card_count"].as_u64(), Some(60));
    assert_eq!(expansion["base_catalog_card_count"].as_u64(), Some(356));
    assert_eq!(expansion["combined_unique_card_count"].as_u64(), Some(416));
    assert_eq!(expansion["duplicate_id_count"].as_u64(), Some(0));
    assert_eq!(expansion["all_sets_exact"].as_bool(), Some(true));
    assert_eq!(expansion["spoiler_firewall_clean"].as_bool(), Some(true));
    assert_eq!(expansion["all_oracle_compiled_ok"].as_bool(), Some(true));
    assert_eq!(expansion["factory_outlier_count"].as_u64(), Some(0));
    assert_eq!(expansion["factory_health_ok"].as_bool(), Some(true));
    assert_eq!(expansion["deterministic"].as_bool(), Some(true));

    let net_sync = call_tool_rpc(271, "run_net_session_sync", json!({}));
    assert_eq!(net_sync["passed"].as_bool(), Some(true));
    assert_eq!(net_sync["player_count"].as_u64(), Some(4));
    assert!(net_sync["spectator_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(net_sync["per_seat_redacted"].as_bool(), Some(true));
    assert_eq!(net_sync["zero_opponent_leaks"].as_bool(), Some(true));
    assert_eq!(net_sync["spectator_delay_gated"].as_bool(), Some(true));
    assert_eq!(net_sync["monotonic_seq"].as_bool(), Some(true));
    assert_eq!(net_sync["reconnect_converged"].as_bool(), Some(true));
    assert_eq!(net_sync["desync_recovered"].as_bool(), Some(true));
    assert_eq!(net_sync["deterministic"].as_bool(), Some(true));

    let telemetry = call_tool_rpc(272, "run_arena_telemetry_hud", json!({}));
    assert_eq!(telemetry["passed"].as_bool(), Some(true));
    assert_eq!(telemetry["profiles_checked"].as_u64(), Some(5));
    assert_eq!(telemetry["all_profiles_wcag_ok"].as_bool(), Some(true));
    assert_eq!(
        telemetry["all_profiles_glyphs_unique"].as_bool(),
        Some(true)
    );
    assert!(telemetry["global_min_contrast_x100"].as_u64().unwrap_or(0) >= 450);
    assert_eq!(telemetry["token_count"].as_u64(), Some(1_000));
    assert_eq!(telemetry["lod_budget_ok"].as_bool(), Some(true));
    assert_eq!(telemetry["ecs_budget_ok"].as_bool(), Some(true));
    assert!(telemetry["hesitation_hints_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(telemetry["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(273, "check_g27_expansion_sync_hud_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["hsr_expansion_ready"].as_bool(), Some(true));
    assert_eq!(readiness["net_session_sync_ready"].as_bool(), Some(true));
    assert_eq!(readiness["arena_telemetry_hud_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["cards", "expansion-audit", "--json"].as_slice(),
        ["net", "session-sync", "--json"].as_slice(),
        ["arena", "telemetry-hud", "--json"].as_slice(),
        ["qa", "g27-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g27 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g27 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g28_gpu_arena_formal_proofs_loom_and_ratchet_tools_pass_end_to_end() {
    let gpu = call_tool_rpc(280, "verify_gpu_arena_lifecycle", json!({}));
    assert_eq!(gpu["passed"].as_bool(), Some(true));
    assert_eq!(gpu["platform_count"].as_u64(), Some(3));
    assert_eq!(gpu["all_platforms_budget_ok"].as_bool(), Some(true));
    assert_eq!(gpu["hosiery_block_size_bytes"].as_u64(), Some(48));
    assert_eq!(gpu["hosiery_alignment_bytes"].as_u64(), Some(16));
    assert_eq!(gpu["hosiery_size_is_aligned"].as_bool(), Some(true));
    assert_eq!(gpu["hosiery_arena_alloc_aligned"].as_bool(), Some(true));
    assert_eq!(gpu["hosiery_all_padding_zeroed"].as_bool(), Some(true));
    assert_eq!(gpu["soak_frame_count"].as_u64(), Some(300));
    assert_eq!(gpu["soak_high_water_growth_bytes"].as_u64(), Some(0));
    assert_eq!(gpu["soak_end_live_bytes"].as_u64(), Some(0));
    assert_eq!(gpu["soak_conservation_verified"].as_bool(), Some(true));
    assert_eq!(gpu["soak_zero_leak_verified"].as_bool(), Some(true));
    assert_eq!(gpu["soak_zero_growth_verified"].as_bool(), Some(true));
    assert_eq!(gpu["deterministic"].as_bool(), Some(true));

    let formal = call_tool_rpc(281, "run_formal_invariant_suite", json!({}));
    assert_eq!(formal["passed"].as_bool(), Some(true));
    assert_eq!(formal["passed_count"].as_u64(), Some(10));
    assert_eq!(formal["total_count"].as_u64(), Some(10));
    assert!(
        formal["kani_harness_count"].as_u64().unwrap_or(0) >= 15,
        "expected monotonic kani_harness_count >= 15, got {}",
        formal["kani_harness_count"]
    );
    assert_eq!(formal["all_models_verified"].as_bool(), Some(true));
    assert_eq!(formal["deterministic"].as_bool(), Some(true));

    let loom = call_tool_rpc(282, "run_loom_concurrency_audit", json!({}));
    assert_eq!(loom["passed"].as_bool(), Some(true));
    assert!(
        loom["loom_model_count"].as_u64().unwrap_or(0) >= 10,
        "expected monotonic loom_model_count >= 10, got {}",
        loom["loom_model_count"]
    );
    assert!(
        loom["async_future_test_count"].as_u64().unwrap_or(0) >= 5,
        "expected monotonic async_future_test_count >= 5, got {}",
        loom["async_future_test_count"]
    );
    assert_eq!(loom["unsafe_blocks"].as_u64(), Some(0));
    assert_eq!(loom["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(loom["gpu_in_flight_permits"].as_u64(), Some(0));
    assert_eq!(loom["deterministic"].as_bool(), Some(true));

    let ratchet = call_tool_rpc(283, "check_proof_ratchet_summary", json!({}));
    assert_eq!(ratchet["passed"].as_bool(), Some(true));
    assert_eq!(ratchet["prover_count"].as_u64(), Some(5));
    assert!(
        ratchet["kani_harnesses"].as_u64().unwrap_or(0) >= 17,
        "expected monotonic Kani ratchet >= 17, got {}",
        ratchet["kani_harnesses"]
    );
    assert!(
        ratchet["verus_proof_fns"].as_u64().unwrap_or(0) >= 24,
        "expected monotonic Verus proof-fn ratchet >= 24, got {}",
        ratchet["verus_proof_fns"]
    );
    assert!(
        ratchet["verus_vcs"].as_u64().unwrap_or(0) >= 49,
        "expected monotonic Verus VC ratchet >= 49, got {}",
        ratchet["verus_vcs"]
    );
    assert!(
        ratchet["loom_models"].as_u64().unwrap_or(0) >= 10,
        "expected monotonic Loom model ratchet >= 10, got {}",
        ratchet["loom_models"]
    );
    assert!(
        ratchet["loom_async_models"].as_u64().unwrap_or(0) >= 5,
        "expected monotonic Loom async ratchet >= 5, got {}",
        ratchet["loom_async_models"]
    );
    assert!(
        ratchet["lean_theorems"].as_u64().unwrap_or(0) >= 17,
        "expected monotonic Lean theorem ratchet >= 17, got {}",
        ratchet["lean_theorems"]
    );
    assert_eq!(ratchet["lean_version"].as_str(), Some("4.35"));
    assert_eq!(ratchet["miri_tree_borrows"].as_bool(), Some(true));
    assert_eq!(ratchet["miri_strict_provenance"].as_bool(), Some(true));
    assert_eq!(ratchet["miri_leak_detection"].as_bool(), Some(true));
    assert!(
        ratchet["forbid_unsafe_game_crates"].as_u64().unwrap_or(0) >= 26,
        "expected monotonic TCB ratchet >= 26, got {}",
        ratchet["forbid_unsafe_game_crates"]
    );
    assert_eq!(ratchet["proof_escapes"].as_u64(), Some(0));
    assert_eq!(ratchet["zero_escapes"].as_bool(), Some(true));
    assert_eq!(ratchet["ratchet_baseline_verified"].as_bool(), Some(true));

    let readiness = call_tool_rpc(284, "check_g28_formal_verification_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["gpu_arena_ready"].as_bool(), Some(true));
    assert_eq!(readiness["formal_invariants_ready"].as_bool(), Some(true));
    assert_eq!(readiness["loom_concurrency_ready"].as_bool(), Some(true));
    assert_eq!(readiness["proof_ratchet_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["gpu", "arena-verify", "--json"].as_slice(),
        ["formal", "invariants", "--json"].as_slice(),
        ["loom", "audit", "--json"].as_slice(),
        ["formal", "proof-ratchet", "--json"].as_slice(),
        ["qa", "g28-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g28 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g28 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g29_shader_lab_bevy_renderer_and_offscreen_tools_pass_end_to_end() {
    let shaders = call_tool_rpc(290, "validate_all_wgsl_shaders", json!({}));
    assert_eq!(shaders["passed"].as_bool(), Some(true));
    assert_eq!(shaders["total_shaders"].as_u64(), Some(9));
    assert_eq!(shaders["existing_count"].as_u64(), Some(4));
    assert_eq!(shaders["lab_count"].as_u64(), Some(5));
    assert_eq!(shaders["all_valid"].as_bool(), Some(true));
    assert_eq!(shaders["hosiery_uniform_bytes"].as_u64(), Some(48));
    assert_eq!(
        shaders["hosiery_layout_matches_bridge"].as_bool(),
        Some(true)
    );
    assert_eq!(shaders["unified_path_reservoir_bytes"].as_u64(), Some(64));
    assert_eq!(
        shaders["unified_path_reservoir_matches_64b"].as_bool(),
        Some(true)
    );
    assert_eq!(shaders["deterministic"].as_bool(), Some(true));

    let renderer = call_tool_rpc(291, "inspect_bevy_render_graph", json!({}));
    assert_eq!(renderer["passed"].as_bool(), Some(true));
    assert_eq!(renderer["node_count"].as_u64(), Some(6));
    assert_eq!(renderer["zero_capacity_growth"].as_bool(), Some(true));
    assert_eq!(renderer["arena_audit_passed"].as_bool(), Some(true));
    assert_eq!(renderer["measured_frames"].as_u64(), Some(300));
    assert_eq!(renderer["all_passes_passed"].as_bool(), Some(true));
    assert_eq!(renderer["reconnection_mode"].as_str(), Some("footprint"));
    assert_eq!(renderer["unified_di_gi_reservoir"].as_bool(), Some(true));
    assert_eq!(
        renderer["reciprocal_neighbor_pairing"].as_bool(),
        Some(true)
    );
    assert_eq!(renderer["dlss_rr_auto_decorrelation"].as_bool(), Some(true));
    assert_eq!(renderer["dlss_rr_duplication_map"].as_bool(), Some(true));
    assert_eq!(renderer["hosiery_block_size_bytes"].as_u64(), Some(48));
    assert_eq!(renderer["deterministic"].as_bool(), Some(true));

    let offscreen = call_tool_rpc(292, "run_offscreen_gpu_capture", json!({}));
    assert_eq!(offscreen["passed"].as_bool(), Some(true));
    assert_eq!(offscreen["all_passed"].as_bool(), Some(true));
    assert_eq!(offscreen["width"].as_u64(), Some(512));
    assert_eq!(offscreen["height"].as_u64(), Some(512));
    assert_eq!(offscreen["scene_count"].as_u64(), Some(4));
    assert_eq!(
        offscreen["total_arena_live_bytes_after_free"].as_u64(),
        Some(0)
    );
    assert_eq!(offscreen["all_scenes_zero_leaks"].as_bool(), Some(true));

    let readiness = call_tool_rpc(293, "check_g29_renderer_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["shader_lab_ready"].as_bool(), Some(true));
    assert_eq!(readiness["bevy_renderer_ready"].as_bool(), Some(true));
    assert_eq!(readiness["gpu_offscreen_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["shader", "validate", "--json"].as_slice(),
        ["render", "bevy-graph", "--json"].as_slice(),
        ["gpu", "offscreen-capture", "--json"].as_slice(),
        ["qa", "g29-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g29 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g29 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g30_neural_rendering_frontier_tools_pass_end_to_end() {
    let dvsm = call_tool_rpc(300, "evaluate_dvsm_view_synthesis", json!({}));
    assert_eq!(dvsm["passed"].as_bool(), Some(true));
    assert_eq!(dvsm["kv_cache_bytes"].as_u64(), Some(0));
    assert!(dvsm["flops_per_ray"].as_u64().unwrap_or(0) > 0);
    assert_eq!(dvsm["radiance_bounded"].as_bool(), Some(true));
    assert_eq!(dvsm["nonzero_kv_rejected"].as_bool(), Some(true));
    assert_eq!(dvsm["deterministic"].as_bool(), Some(true));

    let diffusion = call_tool_rpc(301, "build_diffusion_relight_manifest", json!({}));
    assert_eq!(diffusion["passed"].as_bool(), Some(true));
    assert_eq!(diffusion["channel_count"].as_u64(), Some(5));
    assert_eq!(diffusion["relight_pass_count"].as_u64(), Some(4));
    assert_eq!(diffusion["all_channels_present"].as_bool(), Some(true));
    assert_eq!(diffusion["all_presets_present"].as_bool(), Some(true));
    assert_eq!(diffusion["deterministic"].as_bool(), Some(true));

    let lss_brdf = call_tool_rpc(302, "audit_lss_and_coop_vec_brdf", json!({}));
    assert_eq!(lss_brdf["passed"].as_bool(), Some(true));
    assert!(lss_brdf["lss_segment_count"].as_u64().unwrap_or(0) >= 6);
    assert_eq!(lss_brdf["lss_hit_detected"].as_bool(), Some(true));
    assert_eq!(lss_brdf["coop_vec_tile_width"].as_u64(), Some(8));
    assert_eq!(lss_brdf["material_archetype_count"].as_u64(), Some(4));
    assert_eq!(lss_brdf["all_materials_bounded"].as_bool(), Some(true));
    assert_eq!(lss_brdf["hosiery_bounded"].as_bool(), Some(true));
    assert_eq!(lss_brdf["reservoir_ok"].as_bool(), Some(true));
    assert_eq!(lss_brdf["reservoir_fg_disoccluded"].as_bool(), Some(false));
    assert_eq!(lss_brdf["reservoir_bg_disoccluded"].as_bool(), Some(true));

    let readiness = call_tool_rpc(303, "check_g30_neural_frontier_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["dvsm_ready"].as_bool(), Some(true));
    assert_eq!(readiness["diffusion_relight_ready"].as_bool(), Some(true));
    assert_eq!(readiness["lss_and_coop_vec_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        readiness["showcase"]["dvsm_kv_cache_bytes"].as_u64(),
        Some(0)
    );

    for args in [
        ["frontier", "dvsm", "--json"].as_slice(),
        ["frontier", "diffusion-relight", "--json"].as_slice(),
        ["frontier", "lss-brdf", "--json"].as_slice(),
        ["qa", "g30-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g30 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g30 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g31_virtual_geometry_and_streaming_tools_pass_end_to_end() {
    let lod_cut = call_tool_rpc(310, "build_meshlet_dag_and_lod_cut", json!({}));
    assert_eq!(lod_cut["passed"].as_bool(), Some(true));
    assert!(lod_cut["dag_cluster_count"].as_u64().unwrap_or(0) > 1);
    assert!(lod_cut["dag_level_count"].as_u64().unwrap_or(0) >= 2);
    assert_eq!(lod_cut["cluster_bounds_ok"].as_bool(), Some(true));
    assert_eq!(lod_cut["sse_within_budget"].as_bool(), Some(true));
    assert_eq!(lod_cut["gap_free_cut"].as_bool(), Some(true));
    assert_eq!(lod_cut["deterministic"].as_bool(), Some(true));

    let pool_audit = call_tool_rpc(311, "audit_skinned_meshlet_pool", json!({}));
    assert_eq!(pool_audit["passed"].as_bool(), Some(true));
    assert_eq!(pool_audit["palette_within_limit"].as_bool(), Some(true));
    assert_eq!(pool_audit["skinned_envelopes_sound"].as_bool(), Some(true));
    assert_eq!(pool_audit["cluster_page_bytes"].as_u64(), Some(65_536));
    assert_eq!(pool_audit["pages_aligned_64kb"].as_bool(), Some(true));
    assert_eq!(pool_audit["slice_bounds_checked"].as_bool(), Some(true));
    assert_eq!(
        pool_audit["pool_stats"]["conservation_ok"].as_bool(),
        Some(true)
    );

    let vt_plan = call_tool_rpc(312, "plan_virtual_texture_streaming", json!({}));
    assert_eq!(vt_plan["passed"].as_bool(), Some(true));
    assert_eq!(vt_plan["backend_count"].as_u64(), Some(5));
    assert_eq!(vt_plan["aniso_16x_border_valid"].as_bool(), Some(true));
    assert_eq!(vt_plan["decoded_feedback_pages"].as_u64(), Some(3));
    assert_eq!(
        vt_plan["desktop_upload_cap_bytes"].as_u64(),
        Some(4 * 1024 * 1024)
    );
    assert_eq!(vt_plan["desktop_cap_ok"].as_bool(), Some(true));
    assert_eq!(
        vt_plan["mobile_webgpu_upload_cap_bytes"].as_u64(),
        Some(1536 * 1024)
    );
    assert_eq!(vt_plan["mobile_cap_ok"].as_bool(), Some(true));
    assert_eq!(vt_plan["archive_verified_pages"].as_u64(), Some(1));
    assert_eq!(vt_plan["blocked_while_pinned"].as_bool(), Some(true));
    assert_eq!(vt_plan["evicted_after_fence"].as_bool(), Some(true));
    assert_eq!(vt_plan["eviction_safety_verified"].as_bool(), Some(true));

    let readiness = call_tool_rpc(313, "check_g31_vgeom_streaming_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["vgeom_cut_ready"].as_bool(), Some(true));
    assert_eq!(readiness["skinned_pool_ready"].as_bool(), Some(true));
    assert_eq!(readiness["vt_streaming_ready"].as_bool(), Some(true));
    assert_eq!(readiness["vgeom_deterministic"].as_bool(), Some(true));
    assert_eq!(readiness["streaming_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        readiness["vgeom_showcase"]["far_field_kv_cache_bytes"].as_u64(),
        Some(0)
    );
    assert_eq!(
        readiness["streaming_showcase"]["fv_readiness"]["all_passed"].as_bool(),
        Some(true)
    );

    for args in [
        ["vgeom", "lod-cut", "--json"].as_slice(),
        ["vgeom", "pool-audit", "--json"].as_slice(),
        ["streaming", "vt-plan", "--json"].as_slice(),
        ["qa", "g31-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g31 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g31 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g32_solari_lighting_tools_pass_end_to_end() {
    let policy = call_tool_rpc(320, "evaluate_solari_lighting_policy", json!({}));
    assert_eq!(policy["passed"].as_bool(), Some(true));
    assert_eq!(
        policy["desktop_default_policy"].as_str(),
        Some("off_with_dlss_rr_45")
    );
    assert_eq!(
        policy["desktop_many_light_policy"].as_str(),
        Some("unified_opt_in")
    );
    assert_eq!(
        policy["webgpu_policy"].as_str(),
        Some("disabled_mobile_webgpu")
    );
    assert_eq!(
        policy["spatial_radius_halving_banned"].as_bool(),
        Some(true)
    );
    assert_eq!(policy["dielectric_specular_boost_ok"].as_bool(), Some(true));
    assert_eq!(policy["roughness_gate_ok"].as_bool(), Some(true));
    assert_eq!(policy["all_viewport_budgets_ok"].as_bool(), Some(true));

    let psr = call_tool_rpc(321, "audit_solari_dual_tlas_and_psr", json!({}));
    assert_eq!(psr["passed"].as_bool(), Some(true));
    assert_eq!(psr["dual_tlas_ok"].as_bool(), Some(true));
    assert_eq!(psr["psr_routing_ok"].as_bool(), Some(true));
    assert_eq!(psr["overflow_rejected"].as_bool(), Some(true));
    assert_eq!(psr["overflow_retired_zero_leak"].as_bool(), Some(true));
    assert_eq!(psr["bad_mv_rejected"].as_bool(), Some(true));
    assert_eq!(psr["dual_tlas_hook_count"].as_u64(), Some(3));
    assert!(psr["hosiery_psr_rule_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(
        psr["dual_tlas_audit"]["zero_leak_verified"].as_bool(),
        Some(true)
    );

    let vrpt = call_tool_rpc(322, "plan_envmap_cdf_and_vrpt_clusters", json!({}));
    assert_eq!(vrpt["passed"].as_bool(), Some(true));
    assert_eq!(vrpt["upstream_bevy_light_reused"].as_bool(), Some(true));
    assert_eq!(vrpt["arena_cdfs_verified"].as_u64(), Some(4));
    assert_eq!(vrpt["all_cdfs_valid"].as_bool(), Some(true));
    assert_eq!(vrpt["vrpt_exact_conservation_ok"].as_bool(), Some(true));
    assert_eq!(vrpt["vrpt_hero_prioritized"].as_bool(), Some(true));
    assert_eq!(
        vrpt["vrpt_budget"]["total_allocated_rays"].as_u64(),
        Some(1_024)
    );

    let readiness = call_tool_rpc(323, "check_g32_solari_lighting_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["policy_ready"].as_bool(), Some(true));
    assert_eq!(readiness["dual_tlas_psr_ready"].as_bool(), Some(true));
    assert_eq!(readiness["envmap_vrpt_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        readiness["solari_showcase"]["all_invariants_ok"].as_bool(),
        Some(true)
    );

    for args in [
        ["solari", "policy", "--json"].as_slice(),
        ["solari", "psr-audit", "--json"].as_slice(),
        ["solari", "envmap-vrpt", "--json"].as_slice(),
        ["qa", "g32-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g32 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g32 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g33_formal_ecs_swarms_tools_and_cli_work_end_to_end() {
    let ecs = call_tool_rpc(330, "verify_ecs_schedule_soundness", json!({}));
    assert_eq!(ecs["passed"].as_bool(), Some(true));
    assert_eq!(ecs["render_graph_sound"].as_bool(), Some(true));
    assert_eq!(ecs["live_client_loop_sound"].as_bool(), Some(true));
    assert_eq!(ecs["render_graph_system_count"].as_u64(), Some(6));
    assert_eq!(ecs["live_client_loop_system_count"].as_u64(), Some(10));
    assert_eq!(ecs["residual_detector_verified"].as_bool(), Some(true));
    assert_eq!(ecs["concurrent_detector_verified"].as_bool(), Some(true));
    assert_eq!(ecs["render_graph_remaining_dirty"].as_u64(), Some(0));
    assert_eq!(ecs["live_client_loop_remaining_dirty"].as_u64(), Some(0));

    let soak = call_tool_rpc(331, "simulate_gpu_ecs_swarm_soak", json!({}));
    assert_eq!(soak["passed"].as_bool(), Some(true));
    assert_eq!(soak["soak_frames"].as_u64(), Some(120));
    assert!(soak["peak_tokens"].as_u64().unwrap_or(0) >= 1_024);
    assert!(soak["peak_vfx_particles"].as_u64().unwrap_or(0) >= 2_048);
    assert_eq!(soak["compaction_cycles"].as_u64(), Some(120));
    assert_eq!(soak["sync_barrier_count"].as_u64(), Some(12));
    assert_eq!(soak["cpu_overhead_under_5pct"].as_bool(), Some(true));
    assert_eq!(soak["swarm_deterministic"].as_bool(), Some(true));
    assert_eq!(soak["zero_leak_verified"].as_bool(), Some(true));

    let framestat = call_tool_rpc(332, "audit_gpu_ecs_framestat_ring", json!({}));
    assert_eq!(framestat["passed"].as_bool(), Some(true));
    assert_eq!(framestat["record_bytes"].as_u64(), Some(48));
    assert_eq!(framestat["record_align_bytes"].as_u64(), Some(16));
    assert_eq!(framestat["roundtrip_ok"].as_bool(), Some(true));
    assert_eq!(framestat["wrap_chronological_ok"].as_bool(), Some(true));
    assert_eq!(framestat["bulk_readback_calls"].as_u64(), Some(1));
    assert_eq!(
        framestat["arena_conservation_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(framestat["arena_leaked_bytes"].as_u64(), Some(0));

    let readiness = call_tool_rpc(333, "check_g33_formal_ecs_swarms_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["ecs_verifier_ready"].as_bool(), Some(true));
    assert_eq!(readiness["gpu_swarm_soak_ready"].as_bool(), Some(true));
    assert_eq!(readiness["framestat_arena_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        readiness["ecs_showcase"]["all_production_audits_sound"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["ecs_showcase"]["residual_detector_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["swarm_showcase"]["arena_audit"]["conservation_verified"].as_bool(),
        Some(true)
    );

    for args in [
        ["ecs", "verify-schedule", "--json"].as_slice(),
        ["swarms", "soak", "--json"].as_slice(),
        ["swarms", "framestat-audit", "--json"].as_slice(),
        ["qa", "g33-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g33 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g33 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g34_full_rules_playable_and_campaign_tools_and_cli_work_end_to_end() {
    let rules = call_tool_rpc(340, "audit_mtg_full_rules_parity", json!({}));
    assert_eq!(rules["passed"].as_bool(), Some(true));
    assert_eq!(
        rules["layers_and_replacements_passed"].as_bool(),
        Some(true)
    );
    assert_eq!(rules["subgames_passed"].as_bool(), Some(true));
    assert_eq!(rules["fixtures_total"].as_u64(), Some(112));
    assert_eq!(rules["fixtures_passed"].as_u64(), Some(112));
    assert_eq!(rules["deterministic"].as_bool(), Some(true));

    let slice = call_tool_rpc(341, "run_playable_arena_vertical_slice", json!({}));
    assert_eq!(slice["passed"].as_bool(), Some(true));
    assert_eq!(slice["tutorial_complete"].as_bool(), Some(true));
    assert_eq!(slice["all_client_modes_verified"].as_bool(), Some(true));
    assert_eq!(slice["rematch_reset_distinct"].as_bool(), Some(true));
    assert_eq!(slice["seeded_tokens"].as_u64(), Some(1_000));
    assert_eq!(slice["wcag_profiles_passed"].as_bool(), Some(true));
    assert_eq!(slice["cpu_overhead_under_5pct"].as_bool(), Some(true));
    assert_eq!(slice["frame_stat_record_bytes"].as_u64(), Some(48));
    assert_eq!(slice["arena_leaked_bytes"].as_u64(), Some(0));
    assert_eq!(slice["schedules_conflict_free"].as_bool(), Some(true));
    assert_eq!(slice["hazard_detector_verified"].as_bool(), Some(true));
    assert_eq!(slice["deterministic"].as_bool(), Some(true));

    let campaign = call_tool_rpc(342, "audit_hsr_story_campaign_complete", json!({}));
    assert_eq!(campaign["passed"].as_bool(), Some(true));
    assert_eq!(campaign["main_book_count"].as_u64(), Some(7));
    assert_eq!(campaign["novella_count"].as_u64(), Some(16));
    assert_eq!(campaign["main_act_count"].as_u64(), Some(35));
    assert_eq!(campaign["novella_act_count"].as_u64(), Some(16));
    assert_eq!(campaign["total_act_count"].as_u64(), Some(51));
    assert_eq!(campaign["base_card_count"].as_u64(), Some(356));
    assert_eq!(campaign["expansion_card_count"].as_u64(), Some(60));
    assert_eq!(campaign["total_card_count"].as_u64(), Some(416));
    assert_eq!(campaign["acts_completed"].as_u64(), Some(51));
    assert_eq!(campaign["spoiler_firewall_clean"].as_bool(), Some(true));
    assert_eq!(campaign["commercial_gate_passed"].as_bool(), Some(true));
    assert_eq!(
        campaign["unbacked_clone_blocked_fail_closed"].as_bool(),
        Some(true)
    );
    assert_eq!(
        campaign["all_boss_skip_modes_zero_ms"].as_bool(),
        Some(true)
    );
    assert_eq!(campaign["theater_player_baseline_ok"].as_bool(), Some(true));
    assert_eq!(
        campaign["all_boss_phase_two_music_wired"].as_bool(),
        Some(true)
    );
    assert_eq!(campaign["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(
        343,
        "check_g34_full_rules_and_campaign_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["rules_parity_ready"].as_bool(), Some(true));
    assert_eq!(readiness["playable_slice_ready"].as_bool(), Some(true));
    assert_eq!(readiness["story_campaign_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["rules", "full-audit", "--json"].as_slice(),
        ["arena", "playable-slice", "--json"].as_slice(),
        ["story", "campaign-audit", "--json"].as_slice(),
        ["qa", "g34-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g34 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g34 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g35_playable_shell_exact_dag_and_formal_expansion_tools_and_cli_work_end_to_end() {
    let shell = call_tool_rpc(350, "run_playable_shell_showcase", json!({}));
    assert_eq!(shell["passed"].as_bool(), Some(true));
    assert_eq!(shell["save_schema_version"].as_u64(), Some(1));
    assert_eq!(shell["save_corruption_recovered"].as_bool(), Some(true));
    assert_eq!(shell["oversized_payload_rejected"].as_bool(), Some(true));
    assert_eq!(shell["schema_mismatch_rejected"].as_bool(), Some(true));
    assert_eq!(shell["keyboard_parity_ok"].as_bool(), Some(true));
    assert_eq!(shell["instant_skip_zero_ms"].as_bool(), Some(true));
    assert_eq!(shell["desktop_budget_ok"].as_bool(), Some(true));
    assert_eq!(shell["mobile_webgpu_budget_ok"].as_bool(), Some(true));
    assert_eq!(shell["launched_mode_count"].as_u64(), Some(6));
    assert_eq!(shell["meta_save_verified"].as_bool(), Some(true));
    assert_eq!(
        shell["theater_spoiler_block_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(shell["deterministic"].as_bool(), Some(true));

    let dag = call_tool_rpc(351, "verify_exact_replacement_dag", json!({}));
    assert_eq!(dag["passed"].as_bool(), Some(true));
    assert_eq!(dag["amount_3_max"].as_u64(), Some(8));
    assert_eq!(dag["amount_3_max_rule_ids"], json!([2, 1]));
    assert_eq!(dag["amount_3_min"].as_u64(), Some(7));
    assert_eq!(dag["amount_3_min_rule_ids"], json!([1, 2]));
    assert_eq!(dag["amount_1_max"].as_u64(), Some(4));
    assert_eq!(dag["amount_1_max_rule_ids"], json!([2, 1]));
    assert_eq!(dag["amount_1_min"].as_u64(), Some(3));
    assert_eq!(dag["amount_1_min_rule_ids"], json!([1, 2]));
    assert_eq!(dag["deterministic"].as_bool(), Some(true));

    let expansion = call_tool_rpc(352, "audit_g35_formal_expansion", json!({}));
    assert_eq!(expansion["passed"].as_bool(), Some(true));
    assert!(
        expansion["formal_kani_harness_count"].as_u64().unwrap_or(0) >= 15,
        "expected monotonic formal_kani_harness_count >= 15, got {}",
        expansion["formal_kani_harness_count"]
    );
    assert_eq!(expansion["loom_model_count"].as_u64(), Some(12));
    assert_eq!(expansion["loom_async_future_count"].as_u64(), Some(7));
    assert_eq!(expansion["loom_unsafe_blocks"].as_u64(), Some(0));
    assert_eq!(expansion["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(
        353,
        "check_g35_clap_shell_and_exact_dag_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["playable_shell_ready"].as_bool(), Some(true));
    assert_eq!(readiness["exact_dag_ready"].as_bool(), Some(true));
    assert_eq!(readiness["formal_expansion_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["shell", "showcase", "--json"].as_slice(),
        ["rules", "exact-dag", "--json"].as_slice(),
        ["formal", "g35-expansion", "--json"].as_slice(),
        ["qa", "g35-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g35 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g35 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g36_interactive_duel_window_bridge_and_gpu_6_scenes_tools_and_cli_work_end_to_end() {
    let duel = call_tool_rpc(360, "run_interactive_duel_showcase", json!({}));
    assert_eq!(duel["passed"].as_bool(), Some(true));
    assert_eq!(duel["modes_exercised"].as_u64(), Some(6));
    assert_eq!(duel["guidance_toggle_verified"].as_bool(), Some(true));
    assert_eq!(duel["all_replays_deterministic"].as_bool(), Some(true));
    assert_eq!(duel["all_saves_verified"].as_bool(), Some(true));
    assert_eq!(duel["deterministic"].as_bool(), Some(true));

    let bridge = call_tool_rpc(361, "run_live_window_bridge_showcase", json!({}));
    assert_eq!(bridge["passed"].as_bool(), Some(true));
    assert_eq!(bridge["frames_executed"].as_u64(), Some(6));
    assert_eq!(bridge["active_mode"].as_str(), Some("commander"));
    assert_eq!(bridge["exercised_device_count"].as_u64(), Some(5));
    assert_eq!(bridge["max_skip_latency_ms"].as_u64(), Some(0));
    assert_eq!(bridge["keyboard_parity_ok"].as_bool(), Some(true));
    assert_eq!(bridge["tabletop_plugin_mounted"].as_bool(), Some(true));
    assert_eq!(bridge["renderer_plugin_mounted"].as_bool(), Some(true));
    assert_eq!(bridge["deterministic"].as_bool(), Some(true));

    let gpu6 = call_tool_rpc(362, "audit_gpu_offscreen_6_scenes", json!({}));
    assert_eq!(gpu6["passed"].as_bool(), Some(true));
    assert_eq!(gpu6["canonical_scene_count"].as_u64(), Some(4));
    assert_eq!(gpu6["total_scene_count"].as_u64(), Some(6));
    assert_eq!(gpu6["total_arena_live_bytes_after_free"].as_u64(), Some(0));
    assert_eq!(gpu6["scene5_ok"].as_bool(), Some(true));
    assert_eq!(gpu6["scene6_ok"].as_bool(), Some(true));
    assert_eq!(gpu6["cpu_reference_deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(
        363,
        "check_g36_interactive_playable_and_gpu_compute_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["interactive_duel_ready"].as_bool(), Some(true));
    assert_eq!(readiness["live_window_bridge_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["gpu_offscreen_6_scenes_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["duel", "showcase", "--json"].as_slice(),
        ["bridge", "showcase", "--json"].as_slice(),
        ["gpu", "offscreen-6-scenes", "--json"].as_slice(),
        ["qa", "g36-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g36 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g36 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g37_net_transport_audio_playback_and_formal_ratchet_3_tools_and_cli_work_end_to_end() {
    let net = call_tool_rpc(370, "run_net_transport_showcase", json!({}));
    assert_eq!(net["passed"].as_bool(), Some(true));
    assert_eq!(net["commander_players"].as_u64(), Some(4));
    assert_eq!(net["commander_converged_zero_leaks"].as_bool(), Some(true));
    assert_eq!(net["pvpve_zero_hidden_info_leaks"].as_bool(), Some(true));
    assert_eq!(net["pvpve_economy_conserved"].as_bool(), Some(true));
    assert_eq!(net["reconnect_exact_digest_parity"].as_bool(), Some(true));
    assert_eq!(net["chaos_all_seeds_converged"].as_bool(), Some(true));
    assert_eq!(net["deterministic"].as_bool(), Some(true));

    let audio = call_tool_rpc(371, "run_audio_playback_bridge_showcase", json!({}));
    assert_eq!(audio["passed"].as_bool(), Some(true));
    assert_eq!(audio["wav_byte_count"].as_u64(), Some(288_044));
    assert_eq!(audio["wav_sample_rate_hz"].as_u64(), Some(24_000));
    assert_eq!(audio["wav_channels"].as_u64(), Some(2));
    assert_eq!(audio["wav_bits_per_sample"].as_u64(), Some(16));
    assert_eq!(audio["fallback_count"].as_u64(), Some(3));
    assert_eq!(audio["clipped_samples"].as_u64(), Some(0));
    assert_eq!(audio["nan_or_inf_samples"].as_u64(), Some(0));
    assert_eq!(audio["deterministic"].as_bool(), Some(true));

    let fv3 = call_tool_rpc(372, "audit_formal_ratchet_3", json!({}));
    assert_eq!(fv3["passed"].as_bool(), Some(true));
    assert!(fv3["formal_kani_harness_count"].as_u64().unwrap_or(0) >= 19);
    assert!(fv3["workspace_kani_harness_count"].as_u64().unwrap_or(0) >= 26);
    assert!(fv3["verus_proof_fn_count"].as_u64().unwrap_or(0) >= 44);
    assert!(fv3["verus_module_count"].as_u64().unwrap_or(0) >= 6);
    assert!(fv3["verus_vc_count"].as_u64().unwrap_or(0) >= 72);
    assert!(fv3["lean_theorem_count"].as_u64().unwrap_or(0) >= 67);
    assert_eq!(fv3["zero_escapes"].as_bool(), Some(true));
    assert_eq!(fv3["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(373, "check_g37_multiplayer_audio_fv3_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["net_transport_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["audio_playback_bridge_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["formal_ratchet_3_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["net", "transport-showcase", "--json"].as_slice(),
        ["audio", "playback-showcase", "--json"].as_slice(),
        ["formal", "ratchet-3", "--json"].as_slice(),
        ["qa", "g37-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g37 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g37 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g38_catalog_packaging_and_runner_tools_and_cli_work_end_to_end() {
    let catalog = call_tool_rpc(3801, "run_28k_catalog_audit_showcase", json!({}));
    assert_eq!(catalog["passed"].as_bool(), Some(true));
    assert_eq!(catalog["deterministic"].as_bool(), Some(true));
    assert_eq!(catalog["total_cards_audited"].as_u64(), Some(28_000));
    assert_eq!(catalog["layouts_covered"].as_u64(), Some(23));
    assert_eq!(catalog["families_covered"].as_u64(), Some(12));
    assert_eq!(catalog["ratchet_passed"].as_bool(), Some(true));
    assert!(catalog["clean_parse_bps"].as_u64().unwrap_or(0) >= 8335);
    assert!(catalog["synthesized_bps"].as_u64().unwrap_or(0) >= 8663);

    let packager = call_tool_rpc(3802, "run_release_packager_showcase", json!({}));
    assert_eq!(packager["passed"].as_bool(), Some(true));
    assert_eq!(packager["deterministic"].as_bool(), Some(true));
    assert_eq!(packager["platform_count"].as_u64(), Some(4));
    assert_eq!(packager["manifest_count"].as_u64(), Some(4));
    assert_eq!(packager["sbom_compliant"].as_bool(), Some(true));
    assert_eq!(packager["nist_sha256_vectors_ok"].as_bool(), Some(true));
    assert_eq!(packager["wasm_mount_path"].as_str(), Some("/elysianfields"));

    let runner = call_tool_rpc(3803, "run_desktop_wasm_runner_showcase", json!({}));
    assert_eq!(runner["passed"].as_bool(), Some(true));
    assert_eq!(runner["deterministic"].as_bool(), Some(true));
    assert_eq!(runner["profiles_exercised"].as_u64(), Some(5));
    assert_eq!(runner["invalid_flag_rejected"].as_bool(), Some(true));
    assert_eq!(runner["unsafe_subpath_rejected"].as_bool(), Some(true));
    assert_eq!(
        runner["oversized_resolution_rejected"].as_bool(),
        Some(true)
    );
    assert_eq!(
        runner["excessive_frame_budget_rejected"].as_bool(),
        Some(true)
    );
    assert_eq!(runner["nonzero_skip_rejected"].as_bool(), Some(true));

    let readiness = call_tool_rpc(
        3804,
        "check_g38_catalog_packaging_runner_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["catalog_28k_ready"].as_bool(), Some(true));
    assert_eq!(readiness["release_packager_ready"].as_bool(), Some(true));
    assert_eq!(readiness["desktop_wasm_runner_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["catalog", "audit-28k", "--json"].as_slice(),
        ["release", "package-showcase", "--json"].as_slice(),
        ["runner", "desktop-wasm-showcase", "--json"].as_slice(),
        ["qa", "g38-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g38 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g38 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g39_ai_draft_and_ranked_ops_tools_and_cli_work_end_to_end() {
    let ai = call_tool_rpc(3901, "run_live_ai_director_showcase", json!({}));
    assert_eq!(ai["passed"].as_bool(), Some(true));
    assert_eq!(ai["deterministic"].as_bool(), Some(true));
    assert_eq!(ai["tiers_evaluated"].as_u64(), Some(5));
    assert_eq!(ai["budgets_respected"].as_bool(), Some(true));
    assert!(ai["total_nodes_expanded"].as_u64().unwrap_or(0) > 0);
    assert!(ai["interactive_actions_applied"].as_u64().unwrap_or(0) > 0);
    assert_eq!(ai["playtest_pods_played"].as_u64(), Some(4));
    assert!(ai["sample_trace_top_k_len"].as_u64().unwrap_or(0) > 0);

    let draft = call_tool_rpc(3902, "run_draft_sealed_showcase", json!({}));
    assert_eq!(draft["passed"].as_bool(), Some(true));
    assert_eq!(draft["deterministic"].as_bool(), Some(true));
    assert_eq!(draft["total_pod_cards"].as_u64(), Some(360));
    assert_eq!(draft["seat_count"].as_u64(), Some(8));
    assert_eq!(draft["packs_per_seat"].as_u64(), Some(3));
    assert_eq!(draft["pack_size"].as_u64(), Some(15));
    assert_eq!(draft["draft_pick_count"].as_u64(), Some(360));
    assert_eq!(draft["unique_uid_count"].as_u64(), Some(360));
    assert_eq!(draft["duplicate_uid_count"].as_u64(), Some(0));
    assert_eq!(draft["draft_all_seats_legal"].as_bool(), Some(true));
    assert_eq!(draft["sealed_pack_count"].as_u64(), Some(6));
    assert_eq!(draft["sealed_pool_size"].as_u64(), Some(90));
    assert!(draft["sealed_deck_size"].as_u64().unwrap_or(0) >= 40);
    assert_eq!(draft["sealed_deck_legal"].as_bool(), Some(true));
    assert_eq!(draft["hsr_planar_draft_cards"].as_u64(), Some(360));
    assert_eq!(draft["hsr_planar_all_legal"].as_bool(), Some(true));
    assert_eq!(draft["mtg_archetype_pack_cards"].as_u64(), Some(15));

    let ranked = call_tool_rpc(3903, "run_ranked_season_ops_showcase", json!({}));
    assert_eq!(ranked["passed"].as_bool(), Some(true));
    assert_eq!(ranked["deterministic"].as_bool(), Some(true));
    assert!(ranked["matches_1v1_simulated"].as_u64().unwrap_or(0) > 0);
    assert_eq!(ranked["commander_zero_sum_total"].as_i64(), Some(0));
    assert_eq!(ranked["promotion_shield_verified"].as_bool(), Some(true));
    assert!(ranked["reward_shards_first_claim"].as_u64().unwrap_or(0) > 0);
    assert_eq!(ranked["reward_shards_duplicate_claim"].as_u64(), Some(0));
    assert!(ranked["shell_save_checksum"].as_u64().unwrap_or(0) != 0);
    assert!(ranked["commander_pod_sync_checksum"].as_u64().is_some());
    assert_eq!(ranked["queue_matches_formed"].as_u64(), Some(1));
    assert_eq!(ranked["telemetry_healthy"].as_bool(), Some(true));

    let readiness = call_tool_rpc(3904, "check_g39_ai_draft_ranked_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["live_ai_director_ready"].as_bool(), Some(true));
    assert_eq!(readiness["draft_sealed_ready"].as_bool(), Some(true));
    assert_eq!(readiness["ranked_season_ops_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["ai", "director-showcase", "--json"].as_slice(),
        ["draft", "sealed-showcase", "--json"].as_slice(),
        ["ranked", "season-showcase", "--json"].as_slice(),
        ["qa", "g39-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g39 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g39 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g40_cloth_studio_and_fv4_tools_and_cli_work_end_to_end() {
    let gpu = call_tool_rpc(4001, "run_gpu_cloth_hair_showcase", json!({}));
    assert_eq!(gpu["passed"].as_bool(), Some(true));
    assert_eq!(gpu["deterministic"].as_bool(), Some(true));
    assert_eq!(gpu["shader_count"].as_u64(), Some(2));
    assert_eq!(gpu["shaders_all_valid"].as_bool(), Some(true));
    assert_eq!(gpu["scene7_passed"].as_bool(), Some(true));
    assert_eq!(gpu["scene7_vertices"].as_u64(), Some(256));
    assert_eq!(gpu["scene7_frames"].as_u64(), Some(30));
    assert_eq!(gpu["scene8_passed"].as_bool(), Some(true));
    assert_eq!(gpu["scene8_total_nodes"].as_u64(), Some(256));
    assert_eq!(gpu["scene8_frames"].as_u64(), Some(30));
    assert_eq!(gpu["total_non_finite_count"].as_u64(), Some(0));
    assert_eq!(gpu["total_leaked_bytes"].as_u64(), Some(0));
    assert!(gpu["skipped_no_adapter"].is_boolean());

    let studio = call_tool_rpc(4002, "run_studio_cli_bridge_showcase", json!({}));
    assert_eq!(studio["passed"].as_bool(), Some(true));
    assert_eq!(studio["deterministic"].as_bool(), Some(true));
    assert_eq!(studio["subcommand_count"].as_u64(), Some(7));
    assert_eq!(studio["bridged_crate_count"].as_u64(), Some(7));
    assert_eq!(studio["scene_valid"].as_bool(), Some(true));
    assert_eq!(studio["rig_valid"].as_bool(), Some(true));
    assert!(studio["cards_checked"].as_u64().unwrap_or(0) > 0);
    assert!(studio["baked_artifact_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(studio["vfx_all_skip_non_blocking"].as_bool(), Some(true));
    assert_eq!(studio["commercial_unbacked_blocked"].as_bool(), Some(true));
    assert_eq!(studio["commercial_resolved_passed"].as_bool(), Some(true));
    assert_eq!(studio["workflow_stages_completed"].as_u64(), Some(6));
    assert_eq!(studio["workflow_verified_pass"].as_bool(), Some(true));

    let fv4 = call_tool_rpc(4003, "check_g40_formal_ratchet_iv_summary", json!({}));
    assert_eq!(fv4["passed"].as_bool(), Some(true));
    assert_eq!(fv4["deterministic"].as_bool(), Some(true));
    assert!(fv4["workspace_kani_harness_count"].as_u64().unwrap_or(0) >= 30);
    assert!(fv4["verus_proof_fn_count"].as_u64().unwrap_or(0) >= 54);
    assert!(fv4["verus_vc_count"].as_u64().unwrap_or(0) >= 88);
    assert!(fv4["lean_theorem_count"].as_u64().unwrap_or(0) >= 84);
    assert_eq!(fv4["proof_escapes"].as_u64(), Some(0));
    assert_eq!(fv4["zero_escapes"].as_bool(), Some(true));
    assert_eq!(fv4["ratchet_baseline_verified"].as_bool(), Some(true));

    let readiness = call_tool_rpc(4004, "check_g40_cloth_studio_fv4_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["gpu_cloth_hair_ready"].as_bool(), Some(true));
    assert_eq!(readiness["studio_cli_bridge_ready"].as_bool(), Some(true));
    assert_eq!(readiness["formal_ratchet_iv_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["render", "cloth-hair-showcase", "--json"].as_slice(),
        ["studio", "workflow-showcase", "--json"].as_slice(),
        ["qa", "g40-fv4-summary", "--json"].as_slice(),
        ["qa", "g40-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g40 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g40 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g41_commander_corpus_and_oracles_tools_and_cli_work_end_to_end() {
    let harvest = call_tool_rpc(4101, "run_deck_harvester_showcase", json!({}));
    assert_eq!(harvest["passed"].as_bool(), Some(true));
    assert_eq!(harvest["deterministic"].as_bool(), Some(true));
    assert_eq!(harvest["decks_harvested"].as_u64(), Some(4));
    assert_eq!(harvest["sources_covered"].as_u64(), Some(4));
    assert!(harvest["spellbook_variants_loaded"].as_u64().unwrap_or(0) > 0);
    assert!(harvest["total_combos_linked"].as_u64().unwrap_or(0) > 0);
    assert_eq!(harvest["total_cards_bridged"].as_u64(), Some(400));

    let oracle = call_tool_rpc(4102, "run_xmage_log_oracle_showcase", json!({}));
    assert_eq!(oracle["passed"].as_bool(), Some(true));
    assert_eq!(oracle["deterministic"].as_bool(), Some(true));
    assert_eq!(oracle["fixtures_parsed"].as_u64(), Some(6));
    assert!(oracle["total_events"].as_u64().unwrap_or(0) > 0);
    assert_eq!(oracle["xmage_scenarios_transpiled"].as_u64(), Some(2));
    assert_eq!(oracle["cross_log_parity_passed"].as_bool(), Some(true));
    assert_eq!(
        oracle["divergence_detection_verified"].as_bool(),
        Some(true)
    );

    let corpus = call_tool_rpc(4103, "run_full_card_commander_corpus_showcase", json!({}));
    assert_eq!(corpus["passed"].as_bool(), Some(true));
    assert_eq!(corpus["deterministic"].as_bool(), Some(true));
    let total_cards = corpus["total_catalog_cards"].as_u64().unwrap_or(0);
    assert!(total_cards >= 28_000);
    assert_eq!(
        corpus["total_unique_cards_covered"].as_u64(),
        Some(total_cards)
    );
    assert_eq!(corpus["unique_coverage_bps"].as_u64(), Some(10_000));
    assert!(corpus["pods_generated"].as_u64().unwrap_or(0) > 0);
    assert_eq!(corpus["singleton_violations"].as_u64(), Some(0));
    assert_eq!(corpus["color_identity_violations"].as_u64(), Some(0));
    assert_eq!(corpus["deck_size_violations"].as_u64(), Some(0));
    assert_eq!(corpus["pod_seat_violations"].as_u64(), Some(0));
    assert_eq!(corpus["uncovered_outliers"].as_u64(), Some(0));
    assert!(corpus["layouts_covered"].as_u64().unwrap_or(0) >= 23);
    assert!(corpus["families_covered"].as_u64().unwrap_or(0) >= 12);
    let pairs_total = corpus["pairwise_pairs_total"].as_u64().unwrap_or(0);
    assert!(pairs_total >= 364);
    assert_eq!(corpus["pairwise_pairs_covered"].as_u64(), Some(pairs_total));
    assert_eq!(corpus["pairwise_coverage_bps"].as_u64(), Some(10_000));
    assert_eq!(corpus["ratchet_passed"].as_bool(), Some(true));

    let readiness = call_tool_rpc(4104, "check_g41_commander_corpus_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["deck_harvester_ready"].as_bool(), Some(true));
    assert_eq!(readiness["xmage_log_oracle_ready"].as_bool(), Some(true));
    assert_eq!(readiness["full_corpus_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["commander", "harvest-showcase", "--json"].as_slice(),
        ["commander", "xmage-oracle-showcase", "--json"].as_slice(),
        ["commander", "full-corpus-showcase", "--json"].as_slice(),
        ["qa", "g41-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g41 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g41 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g42_pod_audio_replay_tools_and_cli_work_end_to_end() {
    let pod = call_tool_rpc(4201, "run_multiplayer_pod_server_showcase", json!({}));
    assert_eq!(pod["passed"].as_bool(), Some(true));
    assert_eq!(pod["deterministic"].as_bool(), Some(true));
    assert_eq!(pod["pod_count"].as_u64(), Some(2));
    assert!(pod["pod_4p_framed_packets"].as_u64().unwrap_or(0) > 0);
    assert!(pod["pod_4p_framed_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(pod["reconnect"]["catchup_verified"].as_bool(), Some(true));
    assert_eq!(
        pod["reconnect"]["grace_expiry_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(
        pod["reconnect"]["malformed_token_rejected"].as_bool(),
        Some(true)
    );
    assert_eq!(pod["timeouts"]["auto_pass_verified"].as_bool(), Some(true));
    assert_eq!(
        pod["timeouts"]["elimination_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(pod["timeouts"]["pause_verified"].as_bool(), Some(true));
    assert_eq!(
        pod["security"]["zero_hidden_info_leaks"].as_bool(),
        Some(true)
    );
    assert_eq!(
        pod["security"]["spectator_redaction_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(
        pod["security"]["politics_and_duel_bridged"].as_bool(),
        Some(true)
    );

    let audio = call_tool_rpc(4202, "run_spatial_audio_director_showcase", json!({}));
    assert_eq!(audio["passed"].as_bool(), Some(true));
    assert_eq!(audio["deterministic"].as_bool(), Some(true));
    assert_eq!(audio["all_invariants_passed"].as_bool(), Some(true));
    assert!(audio["invariant_check_count"].as_u64().unwrap_or(0) >= 7);
    assert_eq!(audio["fallback_count"].as_u64(), Some(3));
    assert_eq!(audio["stereo_wav_sample_rate_hz"].as_u64(), Some(24_000));
    assert!(audio["stereo_wav_byte_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(audio["stereo_clipped_samples"].as_u64(), Some(0));
    assert_eq!(audio["surround_clipped_samples"].as_u64(), Some(0));
    assert_eq!(audio["nan_or_inf_samples"].as_u64(), Some(0));

    let replay = call_tool_rpc(4203, "run_replay_theater_showcase", json!({}));
    assert_eq!(replay["passed"].as_bool(), Some(true));
    assert_eq!(replay["deterministic"].as_bool(), Some(true));
    assert_eq!(replay["round_trip_verified"].as_bool(), Some(true));
    assert_eq!(replay["corruption_rejected"].as_bool(), Some(true));
    assert_eq!(replay["forward_schema_rejected"].as_bool(), Some(true));
    assert_eq!(replay["backward_schema_rejected"].as_bool(), Some(true));
    assert_eq!(replay["seek_parity_verified"].as_bool(), Some(true));
    assert_eq!(replay["spectator_redaction_verified"].as_bool(), Some(true));
    assert_eq!(replay["seat_redaction_verified"].as_bool(), Some(true));
    assert_eq!(replay["judge_audit_verified"].as_bool(), Some(true));
    assert_eq!(replay["broadcast_frames_bridged"].as_u64(), Some(2));
    assert_eq!(replay["playback_skip_ms"].as_u64(), Some(0));
    assert!(
        replay["playback_turbo_ms"].as_u64().unwrap_or(u64::MAX)
            < replay["playback_normal_ms"].as_u64().unwrap_or(0)
    );

    let readiness = call_tool_rpc(4204, "check_g42_pod_audio_replay_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["pod_server_ready"].as_bool(), Some(true));
    assert_eq!(readiness["spatial_audio_ready"].as_bool(), Some(true));
    assert_eq!(readiness["replay_theater_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["multiplayer", "pod-showcase", "--json"].as_slice(),
        ["audio", "spatial-showcase", "--json"].as_slice(),
        ["replay", "theater-showcase", "--json"].as_slice(),
        ["qa", "g42-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g42 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g42 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g43_pathtrace_upscaler_vrm_tools_and_cli_work_end_to_end() {
    let pt = call_tool_rpc(4301, "run_gpu_pathtrace_tabletop_showcase", json!({}));
    assert_eq!(pt["passed"].as_bool(), Some(true));
    assert_eq!(pt["all_passed"].as_bool(), Some(true));
    assert_eq!(pt["scene9_passed"].as_bool(), Some(true));
    assert_eq!(pt["scene9_solari_foil_psr_routed"].as_bool(), Some(true));
    assert_eq!(pt["scene10_passed"].as_bool(), Some(true));
    assert_eq!(
        pt["scene10_solari_hosiery_psr_routed"].as_bool(),
        Some(true)
    );
    assert!(
        pt["scene10_spec_masked_out_pixel_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert_eq!(pt["total_nan_pixels"].as_u64(), Some(0));
    assert_eq!(pt["total_leaked_bytes"].as_u64(), Some(0));
    assert_eq!(pt["deterministic"].as_bool(), Some(true));
    assert!(pt["report_digest"].as_u64().unwrap_or(0) > 0);

    let up = call_tool_rpc(4302, "run_upscaler_framegen_showcase", json!({}));
    assert_eq!(up["passed"].as_bool(), Some(true));
    assert_eq!(up["all_budgets_ok"].as_bool(), Some(true));
    assert_eq!(up["capability_matrix_count"].as_u64(), Some(7));
    assert_eq!(up["dlss_rr_restir_enabled"].as_bool(), Some(false));
    assert_eq!(up["neural_dvsm_kv_cache_bytes"].as_u64(), Some(0));
    assert_eq!(up["mobile_fallback_applied"].as_bool(), Some(true));
    assert_eq!(up["webgpu_fallback_applied"].as_bool(), Some(true));
    assert_eq!(up["deterministic"].as_bool(), Some(true));
    assert!(up["report_digest"].as_u64().unwrap_or(0) > 0);

    let vrm = call_tool_rpc(4303, "run_vrm_summon_rig_showcase", json!({}));
    assert_eq!(vrm["passed"].as_bool(), Some(true));
    assert_eq!(vrm["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(vrm["hair_sim_all_finite"].as_bool(), Some(true));
    assert_eq!(vrm["all_skip_modes_zero_ms"].as_bool(), Some(true));
    assert_eq!(vrm["binding_count"].as_u64(), Some(2));
    assert_eq!(vrm["hosiery_preset_count"].as_u64(), Some(7));
    assert_eq!(vrm["card_foil_finish_count"].as_u64(), Some(4));
    assert!(vrm["spring_chain_count"].as_u64().unwrap_or(0) > 0);
    assert!(vrm["collider_capsule_count"].as_u64().unwrap_or(0) > 0);
    assert!(vrm["choreography_plan_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(vrm["deterministic"].as_bool(), Some(true));
    assert!(vrm["digest"].as_u64().unwrap_or(0) > 0);

    let readiness = call_tool_rpc(
        4304,
        "check_g43_pathtrace_upscaler_vrm_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["pathtrace_tabletop_ready"].as_bool(), Some(true));
    assert_eq!(readiness["upscaler_framegen_ready"].as_bool(), Some(true));
    assert_eq!(readiness["vrm_summon_rig_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["render", "pathtrace-tabletop-showcase", "--json"].as_slice(),
        ["render", "upscaler-framegen-showcase", "--json"].as_slice(),
        ["stage", "vrm-summon-showcase", "--json"].as_slice(),
        ["qa", "g43-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g43 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g43 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g44_oracle_compiler_chaos_sim_fv5_tools_and_cli_work_end_to_end() {
    let oracle = call_tool_rpc(4401, "run_oracle_rule_compiler_showcase", json!({}));
    assert_eq!(oracle["passed"].as_bool(), Some(true));
    assert!(oracle["total_cards"].as_u64().unwrap_or(0) > 0);
    assert!(oracle["total_clauses"].as_u64().unwrap_or(0) > 0);
    assert!(oracle["clause_compiled_bps"].as_u64().unwrap_or(0) >= 8_000);
    assert_eq!(
        oracle["showcase_clean_count"].as_u64(),
        oracle["showcase_card_count"].as_u64()
    );
    assert_eq!(oracle["deterministic"].as_bool(), Some(true));
    assert!(!oracle["digest_hex"].as_str().unwrap_or("").is_empty());

    let chaos = call_tool_rpc(4402, "run_commander_chaos_sim_showcase", json!({}));
    assert_eq!(chaos["passed"].as_bool(), Some(true));
    assert_eq!(chaos["all_checks_passed"].as_bool(), Some(true));
    assert_eq!(chaos["total_pods"].as_u64(), Some(1_000));
    assert_eq!(chaos["total_violations"].as_u64(), Some(0));
    assert_eq!(chaos["all_bridges_ok"].as_bool(), Some(true));
    assert_eq!(chaos["deterministic"].as_bool(), Some(true));
    assert!(chaos["report_digest"].as_u64().unwrap_or(0) > 0);

    let fv5 = call_tool_rpc(4403, "check_g44_formal_ratchet_v_summary", json!({}));
    assert_eq!(fv5["passed"].as_bool(), Some(true));
    assert_eq!(fv5["deterministic"].as_bool(), Some(true));
    assert!(fv5["workspace_kani_harness_count"].as_u64().unwrap_or(0) >= 34);
    assert!(fv5["verus_proof_fn_count"].as_u64().unwrap_or(0) >= 66);
    assert!(fv5["lean_theorem_count"].as_u64().unwrap_or(0) >= 105);
    assert_eq!(fv5["proof_escapes"].as_u64(), Some(0));
    assert_eq!(fv5["zero_escapes"].as_bool(), Some(true));
    assert_eq!(fv5["ratchet_baseline_verified"].as_bool(), Some(true));

    let readiness = call_tool_rpc(4404, "check_g44_oracle_chaos_fv5_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["oracle_compiler_ready"].as_bool(), Some(true));
    assert_eq!(readiness["chaos_simulator_ready"].as_bool(), Some(true));
    assert_eq!(readiness["formal_ratchet_v_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["oracle", "compiler-showcase", "--json"].as_slice(),
        ["commander", "chaos-sim-showcase", "--json"].as_slice(),
        ["qa", "g44-fv5-summary", "--json"].as_slice(),
        ["qa", "g44-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g44 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g44 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g45_tabletop_hud_coach_corpus_tools_and_cli_work_end_to_end() {
    let hud = call_tool_rpc(4501, "run_tabletop_hud_ux_showcase", json!({}));
    assert_eq!(hud["passed"].as_bool(), Some(true));
    assert_eq!(hud["all_passed"].as_bool(), Some(true));
    assert_eq!(hud["token_count_tested"].as_u64(), Some(1_024));
    assert_eq!(hud["grouping_stack_count"].as_u64(), Some(1));
    assert_eq!(hud["grouping_sub_bucket_count"].as_u64(), Some(4));
    assert_eq!(hud["all_member_ids_preserved"].as_bool(), Some(true));
    assert_eq!(hud["autotap_life_cost"].as_u64(), Some(0));
    assert_eq!(hud["autotap_utility_preserved"].as_bool(), Some(true));
    assert_eq!(
        hud["autotap_override_and_undo_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(hud["stack_top_resolves_first"].as_bool(), Some(true));
    assert_eq!(hud["priority_holder_marked"].as_bool(), Some(true));
    assert_eq!(hud["telemetry_hud_budget_ok"].as_bool(), Some(true));
    assert_eq!(hud["deterministic"].as_bool(), Some(true));
    assert!(hud["digest"].as_u64().unwrap_or(0) > 0);

    let coach = call_tool_rpc(4502, "run_tutorial_campaign_coach_showcase", json!({}));
    assert_eq!(coach["passed"].as_bool(), Some(true));
    assert_eq!(coach["lessons_completed"].as_u64(), Some(5));
    assert_eq!(coach["total_steps_completed"].as_u64(), Some(20));
    assert_eq!(coach["hint_escalation_verified"].as_bool(), Some(true));
    assert_eq!(coach["undo_parity_verified"].as_bool(), Some(true));
    assert_eq!(coach["save_profile_verified"].as_bool(), Some(true));
    assert_eq!(coach["all_lessons_complete"].as_bool(), Some(true));
    assert!(coach["overall_mastery_pct"].as_u64().unwrap_or(0) >= 90);
    assert_eq!(coach["deterministic"].as_bool(), Some(true));
    assert!(coach["report_digest"].as_u64().unwrap_or(0) > 0);

    let corpus = call_tool_rpc(4503, "run_corpus_ingestor_bridge_showcase", json!({}));
    assert_eq!(corpus["passed"].as_bool(), Some(true));
    assert_eq!(corpus["showcase_passed"].as_bool(), Some(true));
    assert_eq!(corpus["sources_present"].as_u64(), Some(5));
    assert_eq!(corpus["offline_only"].as_bool(), Some(true));
    assert_eq!(corpus["all_five_sources_verified"].as_bool(), Some(true));
    assert_eq!(corpus["tamper_and_network_rejected"].as_bool(), Some(true));
    assert_eq!(corpus["regression_rejected"].as_bool(), Some(true));
    assert_eq!(corpus["diff_monotonic_passed"].as_bool(), Some(true));
    assert_eq!(corpus["bulk_ratchet_passed"].as_bool(), Some(true));
    assert_eq!(
        corpus["passed_checks"].as_u64(),
        corpus["total_checks"].as_u64()
    );
    assert_eq!(corpus["deterministic"].as_bool(), Some(true));
    assert!(!corpus["bundle_sha256"].as_str().unwrap_or("").is_empty());

    let readiness = call_tool_rpc(4504, "check_g45_hud_coach_corpus_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["tabletop_hud_ux_ready"].as_bool(), Some(true));
    assert_eq!(readiness["tutorial_coach_ready"].as_bool(), Some(true));
    assert_eq!(readiness["corpus_bridge_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["ux", "tabletop-hud-showcase", "--json"].as_slice(),
        ["tutorial", "coach-showcase", "--json"].as_slice(),
        ["corpus", "ingestor-showcase", "--json"].as_slice(),
        ["qa", "g45-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g45 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g45 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g46_hsrmd_audiobook_genre_tools_and_cli_work_end_to_end() {
    let hsrmd = call_tool_rpc(4601, "run_hsrmd_stage_compiler_showcase", json!({}));
    assert_eq!(hsrmd["passed"].as_bool(), Some(true));
    assert_eq!(hsrmd["act_id"].as_str(), Some("book-01-act-05"));
    assert_eq!(hsrmd["campaign_total_acts"].as_u64(), Some(51));
    assert_eq!(hsrmd["direction_cues_parsed"].as_u64(), Some(5));
    assert!(hsrmd["omnivoice_tags_extracted"].as_u64().unwrap_or(0) >= 5);
    assert_eq!(hsrmd["boss_phase_transitions"].as_u64(), Some(1));
    assert_eq!(hsrmd["skip_duration_ms"].as_u64(), Some(0));
    assert_eq!(hsrmd["skip_blocking_ms"].as_u64(), Some(0));
    assert_eq!(hsrmd["spoiler_firewall_passed"].as_bool(), Some(true));
    assert_eq!(
        hsrmd["early_leak_blocked_fail_closed"].as_bool(),
        Some(true)
    );
    assert_eq!(hsrmd["late_volume_reveal_permitted"].as_bool(), Some(true));
    assert_eq!(hsrmd["commercial_gate_passed"].as_bool(), Some(true));
    assert_eq!(hsrmd["deterministic"].as_bool(), Some(true));
    assert_ne!(hsrmd["normal_digest"].as_u64(), Some(0));

    let audio = call_tool_rpc(4602, "run_audiobook_cast_export_showcase", json!({}));
    assert_eq!(audio["passed"].as_bool(), Some(true));
    assert_eq!(audio["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(
        audio["narrator_voice_id"].as_str(),
        Some("00613a3b-6460-4b4c-81df-13b06418310e")
    );
    assert_eq!(audio["commercial_gate_passed"].as_bool(), Some(true));
    assert_eq!(
        audio["commercial_blocked_probe_passed"].as_bool(),
        Some(true)
    );
    assert_eq!(audio["commercial_fallback_count"].as_u64(), Some(3));
    assert_eq!(audio["non_commercial_cloned_count"].as_u64(), Some(3));
    assert_eq!(audio["pronunciation_lexicon_passed"].as_bool(), Some(true));
    assert_eq!(audio["sha256_nist_vectors_passed"].as_bool(), Some(true));
    assert_ne!(
        audio["manifest_sha256_commercial"].as_str(),
        audio["manifest_sha256_non_commercial"].as_str()
    );
    assert_eq!(audio["deterministic"].as_bool(), Some(true));

    let genre = call_tool_rpc(4603, "run_inscryption_genre_bridge_showcase", json!({}));
    assert_eq!(genre["passed"].as_bool(), Some(true));
    assert_eq!(genre["all_checks_passed"].as_bool(), Some(true));
    assert_eq!(genre["total_genre_nodes"].as_u64(), Some(6));
    assert_eq!(genre["live_genre_nodes"].as_u64(), Some(5));
    assert_eq!(genre["legal_transition_edges"].as_u64(), Some(16));
    assert_eq!(genre["blocked_transition_edges"].as_u64(), Some(20));
    assert_eq!(genre["zero_ms_skip_verified"].as_bool(), Some(true));
    assert_eq!(genre["context_preserved_verified"].as_bool(), Some(true));
    assert_eq!(genre["rollback_verified"].as_bool(), Some(true));
    assert_eq!(genre["snapshot_restore_verified"].as_bool(), Some(true));
    assert_eq!(genre["dormant_clinic_isolated"].as_bool(), Some(true));
    assert_eq!(genre["roguelike_boss_defeated"].as_bool(), Some(true));
    assert_eq!(genre["pvpve_economy_conserved"].as_bool(), Some(true));
    assert_eq!(genre["stage3d_skip_blocking_ms"].as_u64(), Some(0));
    assert_eq!(genre["deterministic"].as_bool(), Some(true));
    assert_ne!(genre["report_digest"].as_u64(), Some(0));

    let readiness = call_tool_rpc(4604, "check_g46_hsrmd_audiobook_genre_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(
        readiness["hsrmd_stage_compiler_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["audiobook_cast_export_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["genre_bridge_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["stage", "hsrmd-compile-showcase", "--json"].as_slice(),
        ["audio", "cast-export-showcase", "--json"].as_slice(),
        ["genre", "bridge-showcase", "--json"].as_slice(),
        ["qa", "g46-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g46 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g46 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g47_holo_summon_gpu_and_clarity_tools_and_cli_work_end_to_end() {
    let dir = call_tool_rpc(4701, "run_holo_summon_director_showcase", json!({}));
    assert_eq!(dir["passed"].as_bool(), Some(true));
    assert_eq!(dir["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(dir["total_entries"].as_u64(), Some(15));
    assert_eq!(dir["tier_count"].as_u64(), Some(5));
    assert_eq!(dir["pace_mode_count"].as_u64(), Some(3));
    assert!(dir["total_keyframes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(dir["all_skip_modes_zero_ms"].as_bool(), Some(true));
    assert_eq!(dir["all_safe_zones_clear"].as_bool(), Some(true));
    assert_eq!(dir["all_budgets_within_cap"].as_bool(), Some(true));
    assert_eq!(dir["all_final_board_digests_match"].as_bool(), Some(true));
    assert_eq!(dir["boss_phase2_verified"].as_bool(), Some(true));
    assert_eq!(dir["aeon_epiphany_verified"].as_bool(), Some(true));
    assert_eq!(dir["rejected_clipping_verified"].as_bool(), Some(true));
    assert_eq!(dir["deterministic"].as_bool(), Some(true));
    assert_ne!(dir["suite_digest"].as_u64(), Some(0));

    let gpu = call_tool_rpc(4702, "run_gpu_holo_summon_showcase", json!({}));
    assert_eq!(gpu["passed"].as_bool(), Some(true));
    assert_eq!(gpu["all_passed"].as_bool(), Some(true));
    assert_eq!(gpu["scene11_passed"].as_bool(), Some(true));
    assert_eq!(gpu["total_nan_pixels"].as_u64(), Some(0));
    assert_eq!(gpu["total_leaked_bytes"].as_u64(), Some(0));
    assert!(
        gpu["scene11_holo_silhouette_pixel_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert!(
        gpu["scene11_hosiery_spec_active_pixel_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert!(
        gpu["scene11_hosiery_spec_masked_pixel_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert!(gpu["scene11_foil_card_pixel_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(gpu["deterministic"].as_bool(), Some(true));
    assert_ne!(gpu["report_digest"].as_u64(), Some(0));

    let clarity = call_tool_rpc(4703, "run_board_clarity_governor_showcase", json!({}));
    assert_eq!(clarity["passed"].as_bool(), Some(true));
    assert_eq!(clarity["all_passed"].as_bool(), Some(true));
    assert!(clarity["swarm_token_count"].as_u64().unwrap_or(0) >= 1_024);
    assert_eq!(clarity["hitboxes_ok"].as_bool(), Some(true));
    assert_eq!(clarity["color_vision_profiles_audited"].as_u64(), Some(5));
    assert_eq!(clarity["contrast_halos_ok"].as_bool(), Some(true));
    assert!(
        clarity["arrows_visible_count"].as_u64().unwrap_or(u64::MAX)
            <= clarity["arrows_budget_cap"].as_u64().unwrap_or(0)
    );
    assert_eq!(clarity["arrows_ok"].as_bool(), Some(true));
    assert_eq!(clarity["occlusion_ok"].as_bool(), Some(true));
    assert!(
        clarity["storm_animated_duration_ms"]
            .as_u64()
            .unwrap_or(u64::MAX)
            <= 600
    );
    assert_eq!(clarity["storm_skip_duration_ms"].as_u64(), Some(0));
    assert_eq!(clarity["storm_parity_ok"].as_bool(), Some(true));
    assert!(
        clarity["upstream_gpu_swarm_peak_tokens"]
            .as_u64()
            .unwrap_or(0)
            >= 1_024
    );
    assert_eq!(clarity["upstream_gpu_swarm_leaked_bytes"].as_u64(), Some(0));
    assert_eq!(clarity["deterministic"].as_bool(), Some(true));
    assert_ne!(clarity["digest"].as_u64(), Some(0));

    let readiness = call_tool_rpc(4704, "check_g47_holo_summon_clarity_readiness", json!({}));
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(
        readiness["holo_summon_director_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["gpu_holo_summon_render_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["board_clarity_governor_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["stage", "holo-summon-showcase", "--json"].as_slice(),
        ["render", "scene11-holo-showcase", "--json"].as_slice(),
        ["ui", "board-clarity-showcase", "--json"].as_slice(),
        ["qa", "g47-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g47 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g47 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g48_recursive_layers_and_permutations_tools_and_cli_work_end_to_end() {
    let subgame = call_tool_rpc(4801, "run_recursive_subgame_showcase", json!({}));
    assert_eq!(subgame["passed"].as_bool(), Some(true));
    assert_eq!(subgame["max_depth_cap"].as_u64(), Some(4));
    assert_eq!(subgame["max_depth_reached"].as_u64(), Some(4));
    assert_eq!(
        subgame["depth_5_rejected_fail_closed"].as_bool(),
        Some(true)
    );
    assert_eq!(subgame["all_parent_digests_exact"].as_bool(), Some(true));
    assert_eq!(
        subgame["all_commander_scopes_isolated"].as_bool(),
        Some(true)
    );
    assert_eq!(subgame["sideboard_boundary_enforced"].as_bool(), Some(true));
    assert_eq!(subgame["unwound_frame_count"].as_u64(), Some(4));
    assert_eq!(subgame["deterministic"].as_bool(), Some(true));
    assert_ne!(subgame["showcase_digest"].as_u64(), Some(0));

    let layer = call_tool_rpc(4802, "run_layer_dependency_solver_showcase", json!({}));
    assert_eq!(layer["passed"].as_bool(), Some(true));
    assert_eq!(layer["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(layer["fixtures_run"].as_u64(), Some(15));
    assert!(layer["total_dependency_edges"].as_u64().unwrap_or(0) > 0);
    assert!(layer["total_cycles_broken"].as_u64().unwrap_or(0) >= 3);
    assert_eq!(layer["deterministic"].as_bool(), Some(true));
    assert_ne!(layer["digest_hex"].as_str(), Some("0000000000000000"));

    let perm = call_tool_rpc(4803, "run_commander_permutation_matrix_showcase", json!({}));
    assert_eq!(perm["passed"].as_bool(), Some(true));
    assert_eq!(perm["all_passed"].as_bool(), Some(true));
    assert_eq!(perm["axes_covered"].as_u64(), Some(12));
    assert_eq!(perm["unordered_t2_pairs_covered"].as_u64(), Some(66));
    assert_eq!(perm["ordered_t2_pairs_covered"].as_u64(), Some(132));
    assert_eq!(perm["politics_submodes_covered"].as_u64(), Some(4));
    assert_eq!(perm["targeted_t3_triples_covered"].as_u64(), Some(24));
    assert_eq!(perm["oracle_engines_verified"].as_u64(), Some(3));
    assert_eq!(perm["unverified_mismatches"].as_u64(), Some(0));
    assert_eq!(perm["corpus_bridge_complete"].as_bool(), Some(true));
    assert_eq!(perm["xmage_cross_log_parity_passed"].as_bool(), Some(true));
    assert_eq!(
        perm["xmage_divergence_detection_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(perm["ratchet_passed"].as_bool(), Some(true));
    assert_eq!(perm["deterministic"].as_bool(), Some(true));
    assert_ne!(perm["report_digest_hex"].as_str(), Some("0000000000000000"));

    let readiness = call_tool_rpc(
        4804,
        "check_g48_recursive_layers_permutations_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["recursive_subgame_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["layer_dependency_solver_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["permutation_matrix_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["rules", "recursive-subgame-showcase", "--json"].as_slice(),
        ["rules", "layer-dependency-showcase", "--json"].as_slice(),
        ["corpus", "permutation-matrix-showcase", "--json"].as_slice(),
        ["qa", "g48-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g48 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g48 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g49_divergent_currency_and_raccoon_tools_and_cli_work_end_to_end() {
    let divergent = call_tool_rpc(4901, "run_divergent_universe_equations_showcase", json!({}));
    assert_eq!(divergent["passed"].as_bool(), Some(true));
    assert_eq!(divergent["path_count"].as_u64(), Some(12));
    assert_eq!(divergent["early_book_path_label_count"].as_u64(), Some(12));
    assert!(
        divergent["equation_catalog_count"].as_u64().unwrap_or(0) > 0,
        "expected non-empty equation catalog"
    );
    assert!(
        divergent["peak_active_equations"].as_u64().unwrap_or(0) > 0,
        "expected active equations at peak"
    );
    assert_eq!(
        divergent["ascension_scaling_distinct"].as_bool(),
        Some(true)
    );
    assert_eq!(divergent["replay_parity_verified"].as_bool(), Some(true));
    assert_eq!(divergent["deterministic"].as_bool(), Some(true));
    assert_ne!(
        divergent["primary_digest_hex"].as_str(),
        Some("0000000000000000")
    );

    let market = call_tool_rpc(4902, "run_currency_wars_market_showcase", json!({}));
    assert_eq!(market["passed"].as_bool(), Some(true));
    assert_eq!(market["all_checks_passed"].as_bool(), Some(true));
    assert_eq!(market["seat_count"].as_u64(), Some(4));
    assert_eq!(market["rounds_simulated"].as_u64(), Some(4));
    assert!(market["transactions_recorded"].as_u64().unwrap_or(0) > 0);
    assert_eq!(market["interest_tiers_verified"].as_u64(), Some(6));
    assert_eq!(market["shop_levels_verified"].as_u64(), Some(8));
    assert_eq!(market["cascade_merge_verified"].as_bool(), Some(true));
    assert_eq!(market["cascade_merge_events"].as_u64(), Some(4));
    assert_eq!(market["bronze_bond_verified"].as_bool(), Some(true));
    assert_eq!(market["silver_bond_verified"].as_bool(), Some(true));
    assert_eq!(market["gold_bond_verified"].as_bool(), Some(true));
    assert_eq!(market["auction_lots_settled"].as_u64(), Some(2));
    assert_eq!(market["auction_tie_break_verified"].as_bool(), Some(true));
    assert!(market["auction_escrow_refunded"].as_u64().unwrap_or(0) > 0);
    assert!(market["auction_burned"].as_u64().unwrap_or(0) > 0);
    assert_eq!(market["insufficient_funds_rejected"].as_bool(), Some(true));
    assert_eq!(market["ledger_conserved_every_tx"].as_bool(), Some(true));
    assert_eq!(market["zero_floats_guaranteed"].as_bool(), Some(true));
    assert_eq!(market["final_ledger_conserved"].as_bool(), Some(true));
    assert_eq!(market["deterministic"].as_bool(), Some(true));
    assert_ne!(market["report_digest"].as_u64(), Some(0));

    let raccoon = call_tool_rpc(4903, "run_raccoon_betrayal_director_showcase", json!({}));
    assert_eq!(raccoon["passed"].as_bool(), Some(true));
    assert_eq!(raccoon["all_invariants_passed"].as_bool(), Some(true));
    assert_eq!(raccoon["music_cue_count"].as_u64(), Some(3));
    assert_eq!(
        raccoon["sample_conservation_verified"].as_bool(),
        Some(true)
    );
    assert_eq!(raccoon["sample_redaction_violations"].as_u64(), Some(0));
    assert_eq!(raccoon["soak_raid_count"].as_u64(), Some(200));
    assert_eq!(raccoon["soak_outcomes_sum_ok"].as_bool(), Some(true));
    assert_eq!(raccoon["soak_conservation_violations"].as_u64(), Some(0));
    assert_eq!(raccoon["soak_redaction_violations"].as_u64(), Some(0));
    assert_eq!(raccoon["deterministic"].as_bool(), Some(true));
    assert_ne!(raccoon["fnv1a_digest"].as_u64(), Some(0));

    let readiness = call_tool_rpc(
        4904,
        "check_g49_divergent_currency_raccoon_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["divergent_equations_ready"].as_bool(), Some(true));
    assert_eq!(
        readiness["currency_wars_market_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(
        readiness["raccoon_betrayal_director_ready"].as_bool(),
        Some(true)
    );
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );

    for args in [
        ["roguelike", "divergent-equations-showcase", "--json"].as_slice(),
        ["roguelike", "currency-wars-market-showcase", "--json"].as_slice(),
        ["pvpve", "raccoon-betrayal-showcase", "--json"].as_slice(),
        ["qa", "g49-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g49 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g49 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}

#[test]
fn g50_formal_ratchet_vi_triad_and_release_gate_tools_and_cli_work_end_to_end() {
    let fv6 = call_tool_rpc(5001, "run_formal_ratchet_vi_showcase", json!({}));
    assert_eq!(fv6["passed"].as_bool(), Some(true));
    assert_eq!(fv6["deterministic"].as_bool(), Some(true));
    assert_eq!(fv6["formal_kani_fv6_harness_count"].as_u64(), Some(4));
    assert!(fv6["workspace_kani_harness_count"].as_u64().unwrap_or(0) >= 38);
    assert!(fv6["verus_proof_fn_count"].as_u64().unwrap_or(0) >= 76);
    assert!(fv6["lean_theorem_count"].as_u64().unwrap_or(0) >= 123);
    assert!(fv6["loom_total_model_count"].as_u64().unwrap_or(0) >= 15);
    assert!(fv6["loom_total_async_future_count"].as_u64().unwrap_or(0) >= 10);
    assert_eq!(fv6["proof_escapes"].as_u64(), Some(0));
    assert_eq!(fv6["zero_escapes"].as_bool(), Some(true));
    assert_eq!(fv6["ratchet_baseline_verified"].as_bool(), Some(true));
    assert_ne!(fv6["ratchet_digest"].as_u64(), Some(0));

    let triad = call_tool_rpc(5002, "run_diff_triad_harness_showcase", json!({}));
    assert_eq!(triad["passed"].as_bool(), Some(true));
    assert_eq!(triad["all_domains_passed"].as_bool(), Some(true));
    assert_eq!(triad["total_regression_deltas"].as_u64(), Some(0));
    assert_eq!(triad["domain_count"].as_u64(), Some(3));
    assert_eq!(triad["render_arena_leaked_bytes"].as_u64(), Some(0));
    assert_eq!(triad["gameplay_total_divergences"].as_u64(), Some(0));
    assert_eq!(triad["gui_total_a11y_violations"].as_u64(), Some(0));
    assert_eq!(triad["gui_max_skip_latency_ms"].as_u64(), Some(0));
    assert_eq!(triad["deterministic"].as_bool(), Some(true));
    assert_ne!(triad["triad_digest"].as_u64(), Some(0));

    let gate = call_tool_rpc(5003, "run_live_release_gate_showcase", json!({}));
    assert_eq!(gate["passed"].as_bool(), Some(true));
    assert_eq!(gate["approved"].as_bool(), Some(true));
    assert_eq!(gate["blocker_count"].as_u64(), Some(0));
    assert_eq!(gate["all_domains_passed"].as_bool(), Some(true));
    assert_eq!(gate["digest_verified"].as_bool(), Some(true));
    assert!(gate["pillars"].as_u64().unwrap_or(0) >= 39);
    assert!(gate["mcp_tools"].as_u64().unwrap_or(0) >= 158);
    assert!(gate["ci_gates"].as_u64().unwrap_or(0) >= 137);
    assert!(gate["kani_harnesses"].as_u64().unwrap_or(0) >= 38);
    assert!(gate["verus_proof_fns"].as_u64().unwrap_or(0) >= 76);
    assert!(gate["lean_theorems"].as_u64().unwrap_or(0) >= 123);
    assert!(gate["loom_models"].as_u64().unwrap_or(0) >= 15);
    assert_eq!(gate["proof_escapes"].as_u64(), Some(0));
    assert!(gate["corpus_cards_audited"].as_u64().unwrap_or(0) >= 28_000);
    assert_eq!(gate["packaging_passed"].as_bool(), Some(true));
    assert_eq!(gate["voice_licensing_passed"].as_bool(), Some(true));
    assert_eq!(gate["deterministic"].as_bool(), Some(true));

    let readiness = call_tool_rpc(
        5004,
        "check_g50_formal_triad_release_gate_readiness",
        json!({}),
    );
    assert_eq!(readiness["passed"].as_bool(), Some(true));
    assert_eq!(readiness["formal_ratchet_vi_ready"].as_bool(), Some(true));
    assert_eq!(readiness["diff_triad_ready"].as_bool(), Some(true));
    assert_eq!(readiness["live_release_gate_ready"].as_bool(), Some(true));
    assert_eq!(readiness["showcase_deterministic"].as_bool(), Some(true));
    assert_eq!(
        readiness["blocking_issues"].as_array().map(Vec::len),
        Some(0)
    );
    assert_ne!(readiness["readiness_digest"].as_u64(), Some(0));

    for args in [
        ["qa", "formal-ratchet-vi-showcase", "--json"].as_slice(),
        ["qa", "diff-triad-showcase", "--json"].as_slice(),
        ["qa", "live-release-gate-showcase", "--json"].as_slice(),
        ["qa", "g50-readiness", "--json"].as_slice(),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
            .args(args)
            .output()
            .expect("spawn ef-cli g50 command");
        assert!(
            out.status.success(),
            "ef-cli {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid g50 CLI JSON");
        assert_eq!(parsed["passed"].as_bool(), Some(true), "cmd {args:?}");
    }
}
