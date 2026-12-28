//! Lightweight pure-Rust stdio JSON-RPC 2.0 MCP server exposing offline
//! gemstone catalog listing, inspection, raytraced analysis, OBJ export,
//! crown/pavilion optimization, and orthographic PMX bust projection tools.

use std::io::{self, BufRead, Read, Write};
use std::path::Path;

use bevy_gemcut_core::intaglio::{CarvingFinish, IntaglioMode};
use serde_json::{Value, json};

use crate::{
    CatalogError, CatalogManifest, IntaglioProjError, IntaglioProjectionAxis,
    IntaglioProjectionConfig, analyze_cut, build_reference_catalog, export_cut_obj, inspect_cut,
    optimize_cut, project_pmx_file_to_heightfield, sample_intaglio_preview_metrics,
    to_ascii_display,
};

/// Supported MCP protocol version advertised on `initialize`.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// Maximum accepted single JSON-RPC request line length (4 MiB).
pub const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;

fn is_invisible_or_bidi_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn contains_forbidden_text_char(s: &str) -> bool {
    s.chars()
        .any(|ch| ch.is_control() || is_invisible_or_bidi_char(ch))
}

const ERR_PARSE_ERROR: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;

enum ToolCallError {
    UnknownTool(String),
    InvalidParams(String),
    Catalog(CatalogError),
    Intaglio(IntaglioProjError),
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
            "name": "gemology_list",
            "description": "List gemstone designs from the built-in 12 clean-room reference cuts or an optional offline catalog manifest JSON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "catalog_path": { "type": "string" },
                    "tag": { "type": "string" },
                    "min_facets": { "type": "integer", "minimum": 0 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gemology_inspect",
            "description": "Inspect geometry, symmetry, gear, RI, facet count, proportions, and watertightness of a preset ID or local .asc/.gem/.gcs file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "catalog_path": { "type": "string" }
                },
                "required": ["target"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gemology_analyze",
            "description": "Run deterministic CPU spectral raytracing for a gemstone design and mineral preset (ISO, COS, Fire, Scintillation, Windowing).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "mineral": { "type": "string", "default": "diamond" },
                    "grid_res": { "type": "integer", "minimum": 4, "maximum": 64, "default": 12 },
                    "spectral_samples": { "type": "integer", "minimum": 1, "maximum": 11, "default": 3 },
                    "catalog_path": { "type": "string" }
                },
                "required": ["target"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gemology_export_obj",
            "description": "Export a sharp-normal Wavefront .obj mesh string and SHA-256 summary for a preset or local design file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "object_name": { "type": "string" },
                    "catalog_path": { "type": "string" }
                },
                "required": ["target"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gemology_optimize",
            "description": "Run deterministic merit-function crown/pavilion angle optimization and emit optimized .asc text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "mineral": { "type": "string", "default": "diamond" },
                    "iterations": { "type": "integer", "minimum": 1, "maximum": 12, "default": 3 },
                    "step_deg": { "type": "number", "default": 2.0 },
                    "catalog_path": { "type": "string" }
                },
                "required": ["target"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gemology_project_intaglio",
            "description": "Project a local PMX bust mesh orthogonally into a normalized ReliefHeightfield with margin and soft bevel for Peak Reverse Intaglio / Essex Crystal carving.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pmx_path": { "type": "string" },
                    "width": { "type": "integer", "minimum": 1, "maximum": 256, "default": 64 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 256, "default": 64 },
                    "axis": {
                        "type": "string",
                        "enum": ["front_neg_z", "front_pos_z", "top_neg_y", "side_neg_x"],
                        "default": "front_neg_z"
                    },
                    "margin": { "type": "number", "default": 0.10 },
                    "max_depth_mm": { "type": "number", "default": 2.4 },
                    "bevel_radius_px": { "type": "integer", "minimum": 0, "maximum": 12, "default": 2 },
                    "bevel_strength": { "type": "number", "default": 0.65 },
                    "bust_top_fraction": { "type": "number" },
                    "invert_depth": { "type": "boolean", "default": false }
                },
                "required": ["pmx_path"],
                "additionalProperties": false
            }
        }),
    ]
}

/// Processes a single JSON-RPC 2.0 request line and returns `Some(response)`
/// or `None` for notifications.
#[must_use]
pub fn handle_request_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(err) => {
            return Some(make_error_response(
                Value::Null,
                ERR_PARSE_ERROR,
                format!("parse error: {err}"),
            ));
        }
    };
    if !req.is_object() {
        return Some(make_error_response(
            Value::Null,
            ERR_INVALID_REQUEST,
            "request must be a JSON object",
        ));
    }

    let id = req.get("id").cloned();
    let Some(method) = req.get("method").and_then(Value::as_str) else {
        return id.map(|resp_id| {
            make_error_response(resp_id, ERR_INVALID_REQUEST, "missing method string")
        });
    };

    // Notifications omit `id` and expect no reply.
    let resp_id = id?;

    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => Some(make_result_response(
            resp_id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ef-gemology-catalog",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        )),
        "ping" => Some(make_result_response(resp_id, json!({}))),
        "tools/list" => Some(make_result_response(
            resp_id,
            json!({ "tools": list_tool_definitions() }),
        )),
        "tools/call" => Some(handle_tools_call(resp_id, &params)),
        _ => Some(make_error_response(
            resp_id,
            ERR_METHOD_NOT_FOUND,
            format!("method not found: {}", to_ascii_display(method)),
        )),
    }
}

/// Runs the blocking newline-delimited JSON-RPC 2.0 MCP server on stdin/stdout.
pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut out = stdout.lock();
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
            let mut discard = [0u8; 4096];
            loop {
                let n = reader.read(&mut discard)?;
                if n == 0 || discard[..n].contains(&b'\n') {
                    break;
                }
            }
            let resp = make_error_response(
                Value::Null,
                ERR_INVALID_REQUEST,
                format!("request line exceeds maximum length of {MAX_MCP_LINE_BYTES} bytes"),
            );
            writeln!(out, "{resp}")?;
            out.flush()?;
            continue;
        }
        if let Some(resp) = handle_request_line(&line) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn handle_tools_call(id: Value, params: &Value) -> String {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return make_error_response(id, ERR_INVALID_PARAMS, "tools/call requires string 'name'");
    };
    let args = params.get("arguments").unwrap_or(&Value::Null);

    match dispatch_tool(name, args) {
        Ok(payload) => make_result_response(
            id,
            json!({
                "content": [
                    {
                        "type": "text",
                        "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned()),
                    }
                ],
                "structuredContent": payload,
                "isError": false
            }),
        ),
        Err(ToolCallError::UnknownTool(msg)) => make_error_response(
            id,
            ERR_INVALID_PARAMS,
            format!("unknown tool: {}", to_ascii_display(&msg)),
        ),
        Err(ToolCallError::InvalidParams(msg)) => make_error_response(id, ERR_INVALID_PARAMS, msg),
        Err(ToolCallError::Catalog(err)) => make_result_response(
            id,
            json!({
                "content": [{ "type": "text", "text": err.to_string() }],
                "isError": true
            }),
        ),
        Err(ToolCallError::Intaglio(err)) => make_result_response(
            id,
            json!({
                "content": [{ "type": "text", "text": err.to_string() }],
                "isError": true
            }),
        ),
    }
}

fn load_optional_catalog(args: &Value) -> Result<Option<CatalogManifest>, ToolCallError> {
    match args.get("catalog_path") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(path)) if contains_forbidden_text_char(path) => {
            Err(ToolCallError::InvalidParams(
                "parameter 'catalog_path' must not contain control or invisible characters"
                    .to_owned(),
            ))
        }
        Some(Value::String(path)) if !path.trim().is_empty() => {
            CatalogManifest::load_json(Path::new(path))
                .map(Some)
                .map_err(ToolCallError::Catalog)
        }
        Some(Value::String(_)) => Ok(None),
        Some(_) => Err(ToolCallError::InvalidParams(
            "parameter 'catalog_path' must be a string".to_owned(),
        )),
    }
}

fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolCallError> {
    match args.get(key).and_then(Value::as_str) {
        Some(s) if contains_forbidden_text_char(s) => Err(ToolCallError::InvalidParams(format!(
            "parameter '{key}' must not contain control or invisible characters"
        ))),
        Some(s) if !s.trim().is_empty() => Ok(s),
        _ => Err(ToolCallError::InvalidParams(format!(
            "missing required string '{key}'"
        ))),
    }
}

fn dispatch_tool(name: &str, args: &Value) -> Result<Value, ToolCallError> {
    match name {
        "gemology_list" => {
            let manifest = match load_optional_catalog(args)? {
                Some(m) => m,
                None => build_reference_catalog().map_err(ToolCallError::Catalog)?,
            };
            let tag = args.get("tag").and_then(Value::as_str);
            let min_facets = args
                .get("min_facets")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let records = manifest.filter(tag, min_facets);
            Ok(json!({
                "schema_version": manifest.schema_version,
                "count": records.len(),
                "records": records,
            }))
        }
        "gemology_inspect" => {
            let target = required_str(args, "target")?;
            let catalog = load_optional_catalog(args)?;
            let report = inspect_cut(target, catalog.as_ref()).map_err(ToolCallError::Catalog)?;
            serde_json::to_value(report).map_err(|e| ToolCallError::InvalidParams(e.to_string()))
        }
        "gemology_analyze" => {
            let target = required_str(args, "target")?;
            let mineral = args
                .get("mineral")
                .and_then(Value::as_str)
                .unwrap_or("diamond");
            let grid_res = args.get("grid_res").and_then(Value::as_u64).unwrap_or(12) as usize;
            let spectral_samples = args
                .get("spectral_samples")
                .and_then(Value::as_u64)
                .unwrap_or(3) as usize;
            let catalog = load_optional_catalog(args)?;
            let report = analyze_cut(
                target,
                mineral,
                grid_res,
                spectral_samples,
                catalog.as_ref(),
            )
            .map_err(ToolCallError::Catalog)?;
            serde_json::to_value(report).map_err(|e| ToolCallError::InvalidParams(e.to_string()))
        }
        "gemology_export_obj" => {
            let target = required_str(args, "target")?;
            let object_name = args.get("object_name").and_then(Value::as_str);
            let catalog = load_optional_catalog(args)?;
            let report = export_cut_obj(target, object_name, catalog.as_ref())
                .map_err(ToolCallError::Catalog)?;
            serde_json::to_value(report).map_err(|e| ToolCallError::InvalidParams(e.to_string()))
        }
        "gemology_optimize" => {
            let target = required_str(args, "target")?;
            let mineral = args
                .get("mineral")
                .and_then(Value::as_str)
                .unwrap_or("diamond");
            let iterations = args.get("iterations").and_then(Value::as_u64).unwrap_or(3) as usize;
            let step_deg = args.get("step_deg").and_then(Value::as_f64).unwrap_or(2.0);
            let catalog = load_optional_catalog(args)?;
            let report = optimize_cut(target, mineral, iterations, step_deg, catalog.as_ref())
                .map_err(ToolCallError::Catalog)?;
            serde_json::to_value(report).map_err(|e| ToolCallError::InvalidParams(e.to_string()))
        }
        "gemology_project_intaglio" => {
            let pmx_path = required_str(args, "pmx_path")?;
            let axis = match args
                .get("axis")
                .and_then(Value::as_str)
                .unwrap_or("front_neg_z")
            {
                "front_neg_z" => IntaglioProjectionAxis::FrontNegZ,
                "front_pos_z" => IntaglioProjectionAxis::FrontPosZ,
                "top_neg_y" => IntaglioProjectionAxis::TopNegY,
                "side_neg_x" => IntaglioProjectionAxis::SideNegX,
                other => {
                    return Err(ToolCallError::InvalidParams(format!(
                        "invalid axis: {}",
                        to_ascii_display(other)
                    )));
                }
            };
            let read_finite_f32 = |key: &str, default: f32| -> Result<f32, ToolCallError> {
                match args.get(key) {
                    None | Some(Value::Null) => Ok(default),
                    Some(v) => {
                        let val = v.as_f64().ok_or_else(|| {
                            ToolCallError::InvalidParams(format!("'{key}' must be a finite number"))
                        })? as f32;
                        if val.is_finite() {
                            Ok(val)
                        } else {
                            Err(ToolCallError::InvalidParams(format!(
                                "'{key}' must be a finite f32"
                            )))
                        }
                    }
                }
            };
            let bust_top_fraction = match args.get("bust_top_fraction") {
                None | Some(Value::Null) => None,
                Some(v) => {
                    let val = v.as_f64().ok_or_else(|| {
                        ToolCallError::InvalidParams(
                            "'bust_top_fraction' must be a finite number".to_owned(),
                        )
                    })? as f32;
                    if !val.is_finite() {
                        return Err(ToolCallError::InvalidParams(
                            "'bust_top_fraction' must be a finite f32".to_owned(),
                        ));
                    }
                    Some(val)
                }
            };
            let cfg = IntaglioProjectionConfig {
                width: usize::try_from(args.get("width").and_then(Value::as_u64).unwrap_or(64))
                    .unwrap_or(usize::MAX),
                height: usize::try_from(args.get("height").and_then(Value::as_u64).unwrap_or(64))
                    .unwrap_or(usize::MAX),
                axis,
                background_margin_frac: read_finite_f32("margin", 0.10)?,
                max_depth_mm: read_finite_f32("max_depth_mm", 2.4)?,
                bevel_radius_px: usize::try_from(
                    args.get("bevel_radius_px")
                        .and_then(Value::as_u64)
                        .unwrap_or(2),
                )
                .unwrap_or(usize::MAX),
                bevel_strength: read_finite_f32("bevel_strength", 0.65)?,
                depth_gamma: 1.0,
                bust_top_fraction,
                invert_depth: args
                    .get("invert_depth")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            };
            let report = project_pmx_file_to_heightfield(Path::new(pmx_path), &cfg)
                .map_err(ToolCallError::Intaglio)?;
            let preview = sample_intaglio_preview_metrics(
                &report,
                IntaglioMode::ReversePavilionIntaglio,
                CarvingFinish::FrostedMatte,
                1.544,
            );
            Ok(json!({
                "width": report.heightfield.width(),
                "height": report.heightfield.height(),
                "max_depth_mm": report.heightfield.max_depth_mm(),
                "source_vertices": report.source_vertices,
                "source_triangles": report.source_triangles,
                "rasterized_triangles": report.rasterized_triangles,
                "covered_pixels": report.covered_pixels,
                "coverage_ratio": report.coverage_ratio,
                "min_depth": report.min_depth,
                "max_depth": report.max_depth,
                "bounds_min": report.bounds_min,
                "bounds_max": report.bounds_max,
                "heightfield_sha256": report.heightfield_sha256,
                "preview": preview,
            }))
        }
        other => Err(ToolCallError::UnknownTool(other.to_owned())),
    }
}
