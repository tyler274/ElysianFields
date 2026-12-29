#![forbid(unsafe_code)]

use ef_engine_mcp::mcp::{MCP_PROTOCOL_VERSION, handle_jsonrpc_message};
use serde_json::Value;

#[test]
fn mcp_jsonrpc_rejects_malformed_ids_methods_and_non_object_params() {
    let bad_json = handle_jsonrpc_message("{not-json").expect("error response");
    let v: Value = serde_json::from_str(&bad_json).expect("valid json");
    assert_eq!(v["error"]["code"], -32700);

    let bool_id =
        handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#).expect("resp");
    let v_bool: Value = serde_json::from_str(&bool_id).expect("valid json");
    assert_eq!(v_bool["error"]["code"], -32600);
    assert!(v_bool["id"].is_null());

    let missing_method =
        handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":1}"#).expect("error response");
    let v_m: Value = serde_json::from_str(&missing_method).expect("valid json");
    assert_eq!(v_m["error"]["code"], -32600);

    assert!(
        handle_jsonrpc_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none()
    );

    let bad_params = handle_jsonrpc_message(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nope","arguments":"bad"}}"#,
    )
    .expect("resp");
    let v_p: Value = serde_json::from_str(&bad_params).expect("valid json");
    assert_eq!(v_p["error"]["code"], -32602);
}

#[test]
fn mcp_initialize_and_unknown_tool_return_protocol_compliant_frames() {
    let init = handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":"init-1","method":"initialize"}"#)
        .expect("init response");
    let v: Value = serde_json::from_str(&init).expect("valid json");
    assert_eq!(v["id"], "init-1");
    assert_eq!(v["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);

    let unknown = handle_jsonrpc_message(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"g144_nonexistent_tool","arguments":{}}}"#,
    )
    .expect("unknown response");
    let v_u: Value = serde_json::from_str(&unknown).expect("valid json");
    assert_eq!(v_u["error"]["code"], -32601);
}
