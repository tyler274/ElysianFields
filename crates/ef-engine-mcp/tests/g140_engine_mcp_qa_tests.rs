//! QA integration tests for `ef-engine-mcp` verifying MCP JSON-RPC 2.0 schema
//! dispatch, unknown-tool/method error handling, malformed request rejection,
//! offline-by-default invariants, and deterministic digests.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_engine_mcp::{
    DEFAULT_CR_RELATIVE_PATH, EXPECTED_CR_SHA256, EngineMcpError, MCP_PROTOCOL_VERSION, call_tool,
    handle_jsonrpc_message, list_tool_definitions, resolve_default_cr_path, sha256_hex,
};
use serde_json::{Value, json};

fn parse_rpc(raw: &str) -> Value {
    let resp = handle_jsonrpc_message(raw).expect("expected JSON-RPC response");
    serde_json::from_str(&resp).expect("valid JSON-RPC response JSON")
}

#[test]
fn mcp_jsonrpc_dispatch_notifications_and_tool_schema_integrity() {
    // Notifications (omitted id, or explicit notifications/initialized) produce no frame.
    for notif in [
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":9,"method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"ping"}"#,
        r#"{"jsonrpc":"2.0","method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"check_arena_parity_matrix"}}"#,
        r#"{"jsonrpc":"2.0","method":"unknown/notification"}"#,
    ] {
        assert_eq!(handle_jsonrpc_message(notif), None, "notif={notif}");
    }

    // Initialize advertises MCP protocol version and server identity.
    let init = parse_rpc(r#"{"jsonrpc":"2.0","id":"init-1","method":"initialize","params":{}}"#);
    assert_eq!(init["jsonrpc"], "2.0");
    assert_eq!(init["id"], "init-1");
    assert_eq!(init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
    assert_eq!(init["result"]["serverInfo"]["name"], "ef-engine-mcp");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // Ping returns empty object.
    let ping = parse_rpc(r#"{"jsonrpc":"2.0","id":42,"method":"ping"}"#);
    assert_eq!(ping["id"], 42);
    assert_eq!(ping["result"], json!({}));

    // Explicit `"id": null` is treated as a present id and emits a response with `"id": null`.
    let null_ping = parse_rpc(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#);
    assert_eq!(null_ping["id"], Value::Null);
    assert_eq!(null_ping["result"], json!({}));

    let null_init = parse_rpc(r#"{"jsonrpc":"2.0","id":null,"method":"initialize","params":{}}"#);
    assert_eq!(null_init["id"], Value::Null);
    assert_eq!(null_init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);

    let null_list = parse_rpc(r#"{"jsonrpc":"2.0","id":null,"method":"tools/list"}"#);
    assert_eq!(null_list["id"], Value::Null);
    assert!(null_list["result"]["tools"].is_array());

    let null_unknown = parse_rpc(r#"{"jsonrpc":"2.0","id":null,"method":"no_such_method"}"#);
    assert_eq!(null_unknown["id"], Value::Null);
    assert_eq!(null_unknown["error"]["code"], -32601);

    let null_tool = parse_rpc(
        r#"{"jsonrpc":"2.0","id":null,"method":"tools/call","params":{"name":"check_arena_parity_matrix","arguments":{}}}"#,
    );
    assert_eq!(null_tool["id"], Value::Null);
    assert_eq!(null_tool["result"]["isError"], false);

    // tools/list definitions must match list_tool_definitions(), have unique names,
    // valid object schemas, and zero embedded HTTP/HTTPS URLs.
    let defs = list_tool_definitions();
    let list_resp = parse_rpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let listed = list_resp["result"]["tools"]
        .as_array()
        .expect("tools array");
    assert_eq!(listed.len(), defs.len());
    assert!(!defs.is_empty());

    let mut seen = BTreeSet::new();
    for (def, wire) in defs.iter().zip(listed.iter()) {
        assert!(!def.name.trim().is_empty());
        assert!(
            seen.insert(def.name),
            "duplicate tool definition registered: {}",
            def.name
        );
        assert!(!def.description.trim().is_empty());
        let lower_desc = def.description.to_ascii_lowercase();
        assert!(!lower_desc.contains("http://"));
        assert!(!lower_desc.contains("https://"));
        assert_eq!(wire["name"], def.name);
        assert_eq!(def.input_schema["type"], "object");
        assert!(def.input_schema["properties"].is_object());
        assert_eq!(wire["inputSchema"], def.input_schema);
    }

    // Valid offline tools/call succeeds with JSON text payload and isError == false.
    let ok_call = parse_rpc(
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "check_arena_parity_matrix",
                "arguments": null
            }
        })
        .to_string(),
    );
    assert!(ok_call.get("error").is_none());
    assert_eq!(ok_call["result"]["isError"], false);
    let text = ok_call["result"]["content"][0]["text"]
        .as_str()
        .expect("tool content text");
    let decoded: Value = serde_json::from_str(text).expect("tool JSON text");
    assert!(decoded.is_object());
}

#[test]
fn unknown_method_unknown_tool_and_invalid_params_fail_closed() {
    for bad_method in ["resources/unknown", "tools/missing", ""] {
        let resp = parse_rpc(
            &json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": bad_method,
            })
            .to_string(),
        );
        assert_eq!(resp["id"], 10);
        assert_eq!(resp["error"]["code"], -32601);
    }

    for bad_tool in ["does_not_exist", "", "lookup_cr_rule ", "LOOKUP_CR_RULE"] {
        let resp = parse_rpc(
            &json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": {
                    "name": bad_tool,
                    "arguments": {}
                }
            })
            .to_string(),
        );
        assert_eq!(resp["id"], 11);
        assert_eq!(resp["error"]["code"], -32601);
        let msg = resp["error"]["message"].as_str().unwrap_or("");
        assert!(msg.contains("unknown tool"));

        assert!(matches!(
            call_tool(bad_tool, json!({})),
            Err(EngineMcpError::UnknownTool(_))
        ));
    }

    // Domain InvalidParams surfaces as JSON-RPC -32602.
    let missing_query = parse_rpc(
        &json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "lookup_cr_rule",
                "arguments": { "query": "   " }
            }
        })
        .to_string(),
    );
    assert_eq!(missing_query["error"]["code"], -32602);

    let bad_profile = parse_rpc(
        &json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {
                "name": "audit_commercial_audio_gate",
                "arguments": { "distribution_profile": "invalid_profile" }
            }
        })
        .to_string(),
    );
    assert_eq!(bad_profile["error"]["code"], -32602);

    // Direct call_tool rejects non-object arguments.
    assert!(matches!(
        call_tool("check_arena_parity_matrix", json!([])),
        Err(EngineMcpError::InvalidParams(_))
    ));
}

#[test]
fn malformed_jsonrpc_requests_are_rejected_without_panicking() {
    // Parse errors -> -32700.
    for raw in ["{not valid json", "", "   ", "{\"jsonrpc\":\"2.0\""] {
        let resp = parse_rpc(raw);
        assert_eq!(resp["error"]["code"], -32700, "raw={raw:?}");
        assert_eq!(resp["id"], Value::Null);
    }

    // Non-object JSON values -> -32600.
    for raw in ["null", "[]", "[1,2,3]", "42", "true", "\"hello\""] {
        let resp = parse_rpc(raw);
        assert_eq!(resp["error"]["code"], -32600, "raw={raw:?}");
        assert_eq!(resp["id"], Value::Null);
    }

    // Missing or invalid jsonrpc / method fields -> -32600.
    for req in [
        json!({ "id": 1, "method": "ping" }),
        json!({ "jsonrpc": "1.0", "id": 2, "method": "ping" }),
        json!({ "jsonrpc": 2.0, "id": 3, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "id": 4 }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": 99 }),
    ] {
        let resp = parse_rpc(&req.to_string());
        assert_eq!(resp["error"]["code"], -32600, "req={req}");
        assert_eq!(resp["id"], req["id"]);
    }

    // Invalid JSON-RPC id types (bool, array, object) -> -32600 with id: null.
    for bad_id in [
        json!(true),
        json!(false),
        json!([]),
        json!([1, 2]),
        json!({}),
        json!({ "nested": 1 }),
    ] {
        for method in [
            "ping",
            "initialize",
            "tools/list",
            "tools/call",
            "notifications/initialized",
        ] {
            let req = json!({
                "jsonrpc": "2.0",
                "id": bad_id,
                "method": method,
            });
            let resp = parse_rpc(&req.to_string());
            assert_eq!(resp["error"]["code"], -32600, "req={req}");
            assert_eq!(resp["id"], Value::Null, "req={req}");
        }
    }

    // Invalid id takes precedence even when jsonrpc/method are invalid (never echoes bad id).
    let bad_combo = json!({
        "jsonrpc": "1.0",
        "id": { "bad": true },
        "method": 99,
    });
    let combo_resp = parse_rpc(&bad_combo.to_string());
    assert_eq!(combo_resp["error"]["code"], -32600);
    assert_eq!(combo_resp["id"], Value::Null);

    // Malformed tools/call params/name/arguments -> -32602.
    for params in [
        Value::Null,
        json!([]),
        json!("bad"),
        json!({}),
        json!({ "name": 123 }),
        json!({ "name": "check_arena_parity_matrix", "arguments": [] }),
        json!({ "name": "check_arena_parity_matrix", "arguments": "bad" }),
        json!({ "name": "check_arena_parity_matrix", "arguments": 7 }),
    ] {
        let resp = parse_rpc(
            &json!({
                "jsonrpc": "2.0",
                "id": 20,
                "method": "tools/call",
                "params": params,
            })
            .to_string(),
        );
        assert_eq!(resp["error"]["code"], -32602, "params={params}");
    }
}

#[test]
fn offline_by_default_invariants_and_deterministic_digests() {
    // Default CR path is strictly local and matches the declared relative path.
    let cr_path = resolve_default_cr_path();
    let cr_str = cr_path.to_string_lossy();
    assert!(!cr_str.contains("://"));
    assert!(cr_str.ends_with(DEFAULT_CR_RELATIVE_PATH));
    assert_eq!(EXPECTED_CR_SHA256.len(), 64);

    // Non-existent rules_path fails locally as isError: true (zero network fallback).
    let missing = parse_rpc(
        &json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "tools/call",
            "params": {
                "name": "lookup_cr_rule",
                "arguments": {
                    "query": "613",
                    "rules_path": "nonexistent_offline_rules_file_qa.txt"
                }
            }
        })
        .to_string(),
    );
    assert!(missing.get("error").is_none());
    assert_eq!(missing["result"]["isError"], true);
    let err_text = missing["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("");
    assert!(err_text.contains("io error"));

    // Verify crate-exported sha256_hex against FIPS 180-4 vectors.
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // tools/list wire output and SHA-256 digest are deterministic across calls.
    let list_a = handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .expect("list a");
    let list_b = handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .expect("list b");
    assert_eq!(list_a, list_b);
    assert_eq!(sha256_hex(list_a.as_bytes()), sha256_hex(list_b.as_bytes()));

    // Deterministic offline tool outputs match across repeated invocations.
    let parity_a = call_tool("check_arena_parity_matrix", json!({})).expect("parity a");
    let parity_b = call_tool("check_arena_parity_matrix", json!({})).expect("parity b");
    assert_eq!(parity_a, parity_b);

    let audio_a = call_tool(
        "audit_commercial_audio_gate",
        json!({ "distribution_profile": "commercial" }),
    )
    .expect("audio a");
    let audio_b = call_tool(
        "audit_commercial_audio_gate",
        json!({ "distribution_profile": "commercial" }),
    )
    .expect("audio b");
    assert_eq!(audio_a, audio_b);
}
