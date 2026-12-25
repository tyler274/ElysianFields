//! End-to-end integration tests for `ef-engine-mcp` (12 tools, JSON-RPC 2.0, stdio & `ef-cli`).

use std::io::Write;
use std::process::{Command, Stdio};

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

#[test]
fn tools_list_exposes_exactly_twelve_typed_tools() {
    let resp = call_rpc(1, "tools/list", json!({}));
    let tools = resp["result"]["tools"]
        .as_array()
        .expect("tools array in tools/list");
    assert_eq!(tools.len(), 12, "expected exactly 12 MCP tools");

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
fn all_twelve_tools_execute_end_to_end_via_jsonrpc() {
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
    assert_eq!(ci["checks"].as_array().map(Vec::len), Some(6));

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
    assert_eq!(list["result"]["tools"].as_array().map(Vec::len), Some(12));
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
    assert_eq!(list_json["count"].as_u64(), Some(12));
    assert_eq!(list_json["tools"].as_array().map(Vec::len), Some(12));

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
    assert_eq!(verify_json["judge_passed"].as_u64(), Some(20));
    assert_eq!(verify_json["games_played"].as_u64(), Some(120));
    assert_eq!(verify_json["violations"].as_array().map(Vec::len), Some(0));

    let usage_err = Command::new(env!("CARGO_BIN_EXE_ef-cli"))
        .args(["unknown", "cmd"])
        .output()
        .expect("spawn ef-cli bad cmd");
    assert_eq!(usage_err.status.code(), Some(2));
}
