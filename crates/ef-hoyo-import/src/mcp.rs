//! Lightweight pure-Rust JSON-RPC 2.0 stdio MCP server exposing offline
//! HoYoverse PMX catalog scanning, inspection, Bevy blueprint export, and
//! mirror verification tools.

use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

use bevy_any_hair::DEFAULT_MASTER_GUIDE_COUNT;
use serde_json::{Value, json};

use crate::{
    GameFilter, GroomHairRequest, GroomPreset, Handedness, ImportError,
    contains_forbidden_path_char, default_mirror_root, export_bevy_blueprint, groom_hair,
    inspect_model, scan_catalog, to_ascii_display, verify_mirror,
};

/// Supported MCP protocol version advertised on `initialize`.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// Maximum accepted single JSON-RPC request line length (4 MiB).
pub const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;

const ERR_PARSE_ERROR: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_INTERNAL_ERROR: i64 = -32603;

enum ToolCallError {
    UnknownTool(String),
    InvalidParams(String),
    Domain(ImportError),
}

fn make_error_response(id: Value, code: i64, message: impl Into<String>) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    })
    .to_string()
}

fn make_result_response(id: Value, result: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

/// Returns the JSON Schema tool definitions advertised by `tools/list`.
#[must_use]
pub fn list_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "hoyo_scan_catalog",
            "description": "Scan an offline Phoshco HoYoverse model mirror and report entry counts, present PMX/portrait counts, and missing entries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mirror_root": {
                        "type": "string",
                        "description": "Optional path to the offline Phoshco mirror root directory."
                    },
                    "game": {
                        "type": "string",
                        "enum": ["hsr", "gi", "zzz", "hna", "all"],
                        "default": "all",
                        "description": "Filter catalog counts by game."
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "hoyo_inspect_model",
            "description": "Parse a PMX 2.0/2.1 model (by viewer slug or file path) and return geometry/rig counts, semantic classification tags, and RigPhysicsExtraction.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "Character viewer slug resolved inside mirror_root or direct path to a .pmx file."
                    },
                    "mirror_root": {
                        "type": "string",
                        "description": "Optional path to the offline Phoshco mirror root directory."
                    }
                },
                "required": ["target"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "hoyo_export_bevy_blueprint",
            "description": "Export deterministic bevy_rig_blueprint.json, physics_extraction.json, and manifest.sha256 without copying third-party .pmx or texture binaries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "Character viewer slug resolved inside mirror_root or direct path to a .pmx file."
                    },
                    "out_dir": {
                        "type": "string",
                        "description": "Destination directory for exported JSON and SHA-256 manifest files."
                    },
                    "mirror_root": {
                        "type": "string",
                        "description": "Optional path to the offline Phoshco mirror root directory."
                    },
                    "handedness": {
                        "type": "string",
                        "enum": ["bevy-rh", "pmx-lh"],
                        "default": "bevy-rh",
                        "description": "Target coordinate system convention."
                    }
                },
                "required": ["target", "out_dir"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "hoyo_verify_mirror",
            "description": "Run an offline SHA-256 integrity audit and optional batch PMX parse audit across mirrored character entries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mirror_root": {
                        "type": "string",
                        "description": "Optional path to the offline Phoshco mirror root directory."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Optional maximum number of deterministically ordered entries to audit."
                    },
                    "parse_pmx": {
                        "type": "boolean",
                        "default": false,
                        "description": "Also parse each mirrored .pmx binary during verification."
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "hoyo_groom_hair",
            "description": "Run the deterministic offline bevy-any-hair groom pipeline and emit Wavefront OBJ hair cards plus a JSON groom manifest.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "out_obj": {
                        "type": "string",
                        "description": "Destination path for the ASCII Wavefront .obj hair-card mesh."
                    },
                    "out_json": {
                        "type": "string",
                        "description": "Destination path for the deterministic JSON groom manifest."
                    },
                    "guide_count": {
                        "type": "integer",
                        "minimum": 580,
                        "maximum": 605,
                        "default": DEFAULT_MASTER_GUIDE_COUNT,
                        "description": "Master guide strand count (580..=605, default 592)."
                    },
                    "lod": {
                        "type": "integer",
                        "enum": [0, 1, 2],
                        "default": 0,
                        "description": "Hair-card LOD tier to export (0, 1, or 2)."
                    },
                    "preset": {
                        "type": "string",
                        "enum": ["center-part", "twin-tails", "braided"],
                        "default": "center-part",
                        "description": "Built-in hair flow preset."
                    }
                },
                "required": ["out_obj", "out_json"],
                "additionalProperties": false
            }
        }),
    ]
}

fn opt_mirror_root(args: &serde_json::Map<String, Value>) -> Result<PathBuf, ToolCallError> {
    match args.get("mirror_root") {
        None | Some(Value::Null) => Ok(default_mirror_root()),
        Some(Value::String(s)) if !s.trim().is_empty() && !contains_forbidden_path_char(s) => {
            Ok(PathBuf::from(s))
        }
        Some(Value::String(s)) if contains_forbidden_path_char(s) => {
            Err(ToolCallError::InvalidParams(
                "parameter 'mirror_root' must not contain control or invisible characters"
                    .to_owned(),
            ))
        }
        Some(_) => Err(ToolCallError::InvalidParams(
            "parameter 'mirror_root' must be a non-empty string".to_owned(),
        )),
    }
}

fn req_nonempty_str<'a>(
    args: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a str, ToolCallError> {
    match args.get(key).and_then(Value::as_str) {
        Some(s) if contains_forbidden_path_char(s) => Err(ToolCallError::InvalidParams(format!(
            "parameter '{key}' must not contain control or invisible characters"
        ))),
        Some(s) if !s.trim().is_empty() => Ok(s),
        _ => Err(ToolCallError::InvalidParams(format!(
            "missing or invalid non-empty string parameter '{key}'"
        ))),
    }
}

fn call_tool(name: &str, args: &serde_json::Map<String, Value>) -> Result<Value, ToolCallError> {
    match name {
        "hoyo_scan_catalog" => {
            let mirror_root = opt_mirror_root(args)?;
            let filter = match args.get("game") {
                None | Some(Value::Null) => GameFilter::All,
                Some(Value::String(s)) => GameFilter::parse_label(s).ok_or_else(|| {
                    ToolCallError::InvalidParams(format!(
                        "invalid 'game' filter: {}",
                        to_ascii_display(s)
                    ))
                })?,
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'game' must be a string".to_owned(),
                    ));
                }
            };
            let report = scan_catalog(&mirror_root, filter).map_err(ToolCallError::Domain)?;
            serde_json::to_value(report)
                .map_err(|err| ToolCallError::Domain(ImportError::Json(err)))
        }
        "hoyo_inspect_model" => {
            let target = req_nonempty_str(args, "target")?;
            let mirror_root = opt_mirror_root(args)?;
            let report = inspect_model(target, &mirror_root).map_err(ToolCallError::Domain)?;
            serde_json::to_value(report)
                .map_err(|err| ToolCallError::Domain(ImportError::Json(err)))
        }
        "hoyo_export_bevy_blueprint" => {
            let target = req_nonempty_str(args, "target")?;
            let out_dir = req_nonempty_str(args, "out_dir")?;
            let mirror_root = opt_mirror_root(args)?;
            let handedness = match args.get("handedness") {
                None | Some(Value::Null) => Handedness::BevyRh,
                Some(Value::String(s)) => Handedness::parse_label(s).ok_or_else(|| {
                    ToolCallError::InvalidParams(format!(
                        "invalid 'handedness': {}",
                        to_ascii_display(s)
                    ))
                })?,
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'handedness' must be a string".to_owned(),
                    ));
                }
            };
            let report =
                export_bevy_blueprint(target, Path::new(out_dir), &mirror_root, handedness)
                    .map_err(ToolCallError::Domain)?;
            serde_json::to_value(report)
                .map_err(|err| ToolCallError::Domain(ImportError::Json(err)))
        }
        "hoyo_verify_mirror" => {
            let mirror_root = opt_mirror_root(args)?;
            let limit = match args.get("limit") {
                None | Some(Value::Null) => None,
                Some(Value::Number(n)) => {
                    let raw = n.as_u64().ok_or_else(|| {
                        ToolCallError::InvalidParams(
                            "parameter 'limit' must be a non-negative integer".to_owned(),
                        )
                    })?;
                    let converted = usize::try_from(raw).map_err(|err| {
                        ToolCallError::InvalidParams(format!(
                            "parameter 'limit' overflows usize: {err}"
                        ))
                    })?;
                    Some(converted)
                }
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'limit' must be an integer".to_owned(),
                    ));
                }
            };
            let parse_pmx_enabled = match args.get("parse_pmx") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'parse_pmx' must be a boolean".to_owned(),
                    ));
                }
            };
            let report = verify_mirror(&mirror_root, limit, parse_pmx_enabled)
                .map_err(ToolCallError::Domain)?;
            serde_json::to_value(report)
                .map_err(|err| ToolCallError::Domain(ImportError::Json(err)))
        }
        "hoyo_groom_hair" => {
            let out_obj = req_nonempty_str(args, "out_obj")?;
            let out_json = req_nonempty_str(args, "out_json")?;
            let guide_count = match args.get("guide_count") {
                None | Some(Value::Null) => DEFAULT_MASTER_GUIDE_COUNT,
                Some(Value::Number(n)) => {
                    let raw = n.as_u64().ok_or_else(|| {
                        ToolCallError::InvalidParams(
                            "parameter 'guide_count' must be a positive integer".to_owned(),
                        )
                    })?;
                    usize::try_from(raw).map_err(|err| {
                        ToolCallError::InvalidParams(format!(
                            "parameter 'guide_count' overflows usize: {err}"
                        ))
                    })?
                }
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'guide_count' must be an integer".to_owned(),
                    ));
                }
            };
            let lod = match args.get("lod") {
                None | Some(Value::Null) => 0u8,
                Some(Value::Number(n)) => {
                    let raw = n.as_u64().ok_or_else(|| {
                        ToolCallError::InvalidParams(
                            "parameter 'lod' must be an integer in [0, 2]".to_owned(),
                        )
                    })?;
                    u8::try_from(raw).map_err(|err| {
                        ToolCallError::InvalidParams(format!(
                            "parameter 'lod' must be 0, 1, or 2, got {raw} ({err})"
                        ))
                    })?
                }
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'lod' must be an integer in [0, 2]".to_owned(),
                    ));
                }
            };
            let preset = match args.get("preset") {
                None | Some(Value::Null) => GroomPreset::CenterPart,
                Some(Value::String(s)) => GroomPreset::parse_label(s).ok_or_else(|| {
                    ToolCallError::InvalidParams(format!(
                        "invalid 'preset': {}",
                        to_ascii_display(s)
                    ))
                })?,
                Some(_) => {
                    return Err(ToolCallError::InvalidParams(
                        "parameter 'preset' must be a string".to_owned(),
                    ));
                }
            };
            let report = groom_hair(&GroomHairRequest {
                out_obj: PathBuf::from(out_obj),
                out_json: PathBuf::from(out_json),
                guide_count,
                lod,
                preset,
            })
            .map_err(ToolCallError::Domain)?;
            serde_json::to_value(report)
                .map_err(|err| ToolCallError::Domain(ImportError::Json(err)))
        }
        other => Err(ToolCallError::UnknownTool(other.to_owned())),
    }
}

fn handle_tools_call(id: Value, params: Value) -> String {
    let Some(param_obj) = params.as_object() else {
        return make_error_response(
            id,
            ERR_INVALID_PARAMS,
            "tools/call params must be an object",
        );
    };
    let Some(tool_name) = param_obj.get("name").and_then(Value::as_str) else {
        return make_error_response(id, ERR_INVALID_PARAMS, "missing string parameter 'name'");
    };
    let args_owned = match param_obj.get("arguments") {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => {
            return make_error_response(
                id,
                ERR_INVALID_PARAMS,
                "parameter 'arguments' must be a JSON object",
            );
        }
    };

    match call_tool(tool_name, &args_owned) {
        Ok(value) => {
            let text = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_owned());
            make_result_response(
                id,
                json!({
                    "content": [{
                        "type": "text",
                        "text": text,
                    }],
                    "isError": false,
                }),
            )
        }
        Err(ToolCallError::UnknownTool(name)) => {
            make_error_response(id, ERR_METHOD_NOT_FOUND, format!("unknown tool: {name}"))
        }
        Err(ToolCallError::InvalidParams(msg)) => make_error_response(id, ERR_INVALID_PARAMS, msg),
        Err(ToolCallError::Domain(ImportError::Json(err))) => {
            make_error_response(id, ERR_INTERNAL_ERROR, format!("json error: {err}"))
        }
        Err(ToolCallError::Domain(err)) => make_result_response(
            id,
            json!({
                "content": [{
                    "type": "text",
                    "text": err.to_string(),
                }],
                "isError": true,
            }),
        ),
    }
}

/// Processes a single JSON-RPC 2.0 request line and returns an optional
/// response line. Notifications (such as `notifications/initialized`) return `None`.
#[must_use]
pub fn handle_jsonrpc_message(req: &str) -> Option<String> {
    let parsed: Value = match serde_json::from_str(req) {
        Ok(v) => v,
        Err(err) => {
            return Some(make_error_response(
                Value::Null,
                ERR_PARSE_ERROR,
                format!("parse error: {err}"),
            ));
        }
    };

    let Some(obj) = parsed.as_object() else {
        return Some(make_error_response(
            Value::Null,
            ERR_INVALID_REQUEST,
            "request must be a JSON object",
        ));
    };

    let id_opt = obj.get("id").cloned();
    let jsonrpc_ok = obj.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let method_opt = obj.get("method").and_then(Value::as_str);

    if !jsonrpc_ok {
        return Some(make_error_response(
            id_opt.unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "missing or invalid 'jsonrpc' field (expected '2.0')",
        ));
    }

    let Some(method) = method_opt else {
        return Some(make_error_response(
            id_opt.unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "missing or non-string 'method' field",
        ));
    };

    if method == "notifications/initialized" || id_opt.is_none() {
        return None;
    }

    let id = id_opt.unwrap_or(Value::Null);
    let params = obj.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => Some(make_result_response(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ef-hoyo-import",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        )),
        "ping" => Some(make_result_response(id, json!({}))),
        "tools/list" => Some(make_result_response(
            id,
            json!({
                "tools": list_tool_definitions(),
            }),
        )),
        "tools/call" => Some(handle_tools_call(id, params)),
        other => Some(make_error_response(
            id,
            ERR_METHOD_NOT_FOUND,
            format!("method not found: {other}"),
        )),
    }
}

/// Runs the newline-delimited JSON-RPC 2.0 MCP server loop over `stdin` / `stdout`.
pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader
            .by_ref()
            .take((MAX_MCP_LINE_BYTES + 1) as u64)
            .read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        if bytes > MAX_MCP_LINE_BYTES && !line.ends_with('\n') {
            // Drain the remainder of the oversized line without unbounded buffering.
            let mut discard = [0u8; 4096];
            loop {
                let n = reader.read(&mut discard)?;
                if n == 0 || discard[..n].contains(&b'\n') {
                    break;
                }
            }
            let err_resp = make_error_response(
                Value::Null,
                ERR_INVALID_REQUEST,
                format!("request line exceeds maximum length of {MAX_MCP_LINE_BYTES} bytes"),
            );
            writeln!(writer, "{err_resp}")?;
            writer.flush()?;
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle_jsonrpc_message(trimmed) {
            writeln!(writer, "{response}")?;
            writer.flush()?;
        }
    }

    Ok(())
}
