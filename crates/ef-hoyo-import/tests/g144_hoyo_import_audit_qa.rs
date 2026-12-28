//! G144 audit QA suite for `ef-hoyo-import` verifying control/bidi/invisible
//! path rejection across library APIs and the JSON-RPC stdio MCP dispatcher.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use ef_hoyo_import::{
    GroomHairRequest, Handedness, ImportError, export_bevy_blueprint, groom_hair, inspect_model,
    mcp::handle_jsonrpc_message, to_ascii_display,
};

#[test]
fn library_apis_reject_control_and_bidi_characters_in_paths() {
    let mirror = PathBuf::from("nonexistent_mirror_dir");
    for bad in [
        "model\x1B[31m.pmx",
        "model\u{202E}xmp.pmx",
        "model\u{200B}.pmx",
        "model\u{00AD}.pmx",
        "model\u{FEFF}.pmx",
        "model\n.pmx",
    ] {
        let err = inspect_model(bad, &mirror).expect_err("forbidden target must fail");
        assert!(matches!(err, ImportError::ModelNotFound { .. }));
        assert!(err.to_string().is_ascii());

        let export_err =
            export_bevy_blueprint("kafka", &PathBuf::from(bad), &mirror, Handedness::BevyRh)
                .expect_err("forbidden out_dir must fail");
        assert!(matches!(export_err, ImportError::InvalidOutputDir(_)));
        assert!(export_err.to_string().is_ascii());

        let groom_err = groom_hair(&GroomHairRequest::new(
            PathBuf::from(bad),
            PathBuf::from("valid.json"),
        ))
        .expect_err("forbidden out_obj must fail");
        assert!(matches!(
            groom_err,
            ImportError::InvalidGroomParam {
                field: "out_obj",
                ..
            }
        ));

        let groom_json_err = groom_hair(&GroomHairRequest::new(
            PathBuf::from("valid.obj"),
            PathBuf::from(bad),
        ))
        .expect_err("forbidden out_json must fail");
        assert!(matches!(
            groom_json_err,
            ImportError::InvalidGroomParam {
                field: "out_json",
                ..
            }
        ));
    }
}

#[test]
fn mcp_dispatcher_rejects_control_bidi_params_and_escapes_error_text() {
    let cases = [
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "hoyo_inspect_model",
                "arguments": { "target": "kafka\u{202E}fake" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "hoyo_scan_catalog",
                "arguments": { "mirror_root": "bad_mirror/\x07dir" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "hoyo_scan_catalog",
                "arguments": { "game": "bad\u{202E}game" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "hoyo_groom_hair",
                "arguments": { "out_obj": "a\u{200B}.obj", "out_json": "b.json" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "hoyo_export_bevy_blueprint",
                "arguments": {
                    "target": "kafka",
                    "out_dir": "out",
                    "handedness": "bad\x1Bmode"
                }
            }
        }),
    ];

    for payload in cases {
        let resp =
            handle_jsonrpc_message(&payload.to_string()).expect("request must produce response");
        assert!(resp.is_ascii(), "response must stay pure ASCII: {resp}");
        let parsed: serde_json::Value = serde_json::from_str(&resp).expect("valid json response");
        assert_eq!(parsed["error"]["code"], serde_json::json!(-32602));
    }

    assert_eq!(to_ascii_display("a\u{202E}b\x1Bc"), "a\\u{202e}b\\u{1b}c");
}
