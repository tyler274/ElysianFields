//! G146.21 E2E QA suite for `ef-engine-mcp`:
//! - JSON-RPC unknown-method / unknown-tool pure-ASCII error label escaping
//! - Control, invisible/bidi, and percent/double-encoding path rejection on tool calls
//! - Bounded `MAX_MCP_LINE_BYTES` constant sanity check

#![forbid(unsafe_code)]

use ef_engine_mcp::mcp::{MAX_MCP_LINE_BYTES, handle_jsonrpc_message, sanitize_ascii_error_label};
use serde_json::{Value, json};

#[test]
fn mcp_error_messages_strip_controls_bidi_and_non_ascii() {
    assert_eq!(MAX_MCP_LINE_BYTES, 4 * 1024 * 1024);

    let dirty =
        "bad\u{0000}\u{001b}\u{0085}\u{00ad}\u{061c}\u{180e}\u{200b}\u{202e}\u{2066}\u{feff}_tool";
    let clean = sanitize_ascii_error_label(dirty);
    assert_eq!(clean, "bad_tool");
    assert!(clean.is_ascii());

    let req = json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": dirty,
            "arguments": {}
        }
    });
    let resp = handle_jsonrpc_message(&req.to_string()).expect("error response");
    let v: Value = serde_json::from_str(&resp).expect("valid json");
    assert_eq!(v["error"]["code"], -32601);
    let msg = v["error"]["message"].as_str().expect("message string");
    assert!(msg.is_ascii());
    assert!(!msg.chars().any(char::is_control));
    assert!(msg.contains("bad_tool"));

    let bad_method_req = json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "foo\u{202e}\u{0085}bar",
    });
    let m_resp = handle_jsonrpc_message(&bad_method_req.to_string()).expect("error response");
    let mv: Value = serde_json::from_str(&m_resp).expect("valid json");
    assert_eq!(mv["error"]["code"], -32601);
    let m_msg = mv["error"]["message"].as_str().expect("message string");
    assert!(m_msg.is_ascii());
    assert!(m_msg.contains("foobar"));
}

#[test]
fn mcp_tools_reject_percent_encoded_and_bidi_path_arguments() {
    for bad_path in [
        "out/%2e%2e/escape",
        "out/%2f/abs",
        "out/%5c/win",
        "out/%00/nul",
        "out/%252e/double",
        "out/%3a/colon",
        "out/%40/at",
        "out/bad\u{0085}dir",
        "out/bad\u{202e}dir",
    ] {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "generate_card_assets",
                "arguments": {
                    "out_dir": bad_path
                }
            }
        });
        let resp = handle_jsonrpc_message(&req.to_string()).expect("error response");
        let v: Value = serde_json::from_str(&resp).expect("valid json");
        let code = v["error"]["code"].as_i64();
        assert_eq!(
            code,
            Some(-32602),
            "expected -32602 for path {bad_path:?}, got {v}"
        );
    }
}
