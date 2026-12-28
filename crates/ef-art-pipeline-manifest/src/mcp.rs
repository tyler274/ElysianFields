// SPDX-License-Identifier: MIT
//! Thin transport-agnostic stdio JSON-RPC 2.0 MCP server sharing the exact
//! `serde` DTOs used by the `ef-asset-manifest-cli` binary.

use std::io::{self, BufRead, Write};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::gate::{DistributionProfile, evaluate_distribution_gate};
use crate::manifest::{LfsManifestV1, format_lfs_pointer};

/// Supported MCP protocol revision.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// JSON-RPC 2.0 parse error code.
pub const JSONRPC_PARSE_ERROR: i64 = -32700;
/// JSON-RPC 2.0 invalid request error code.
pub const JSONRPC_INVALID_REQUEST: i64 = -32600;
/// JSON-RPC 2.0 method not found error code.
pub const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
/// JSON-RPC 2.0 invalid params error code.
pub const JSONRPC_INVALID_PARAMS: i64 = -32602;
/// JSON-RPC 2.0 internal error code.
pub const JSONRPC_INTERNAL_ERROR: i64 = -32603;

/// Maximum serialized byte size allowed for a single MCP tool payload.
pub const MAX_MCP_PAYLOAD_BYTES: usize = 262_144;

/// Request DTO for `lfs_manifest_stats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestStatsRequest {
    /// Content-addressed LFS manifest v1 payload.
    pub manifest: LfsManifestV1,
}

/// Request DTO for `lfs_manifest_validate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestValidateRequest {
    /// Content-addressed LFS manifest v1 payload.
    pub manifest: LfsManifestV1,
}

/// Request DTO for `lfs_distribution_gate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistributionGateRequest {
    /// Content-addressed LFS manifest v1 payload.
    pub manifest: LfsManifestV1,
    /// Target distribution profile (`dev` or `commercial`).
    pub profile: DistributionProfile,
}

/// Request DTO for `lfs_format_pointer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatPointerRequest {
    /// Canonical lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Exact payload byte size.
    pub size_bytes: u64,
}

/// Response DTO for `lfs_format_pointer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatPointerResponse {
    /// Validated lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Payload byte size.
    pub size_bytes: u64,
    /// Canonical Git-LFS pointer v1 document.
    pub lfs_pointer_text: String,
}

/// Metadata descriptor returned in `tools/list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpToolDescriptor {
    /// Stable tool identifier.
    pub name: String,
    /// Pure-ASCII tool summary.
    pub description: String,
    /// JSON Schema for tool arguments.
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolCallParams {
    name: String,
    #[serde(default)]
    arguments: Value,
}

/// Returns the deterministic list of MCP tools exposed by this server.
#[must_use]
pub fn mcp_tool_descriptors() -> Vec<McpToolDescriptor> {
    let manifest_schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "entries"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "entries": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "slot_id",
                        "kind",
                        "lfs_object_sha256",
                        "size_bytes",
                        "license_tier",
                        "lfs_pointer_text",
                        "commercial_fallback_id",
                        "prompt_ref_id"
                    ],
                    "properties": {
                        "slot_id": { "type": "string" },
                        "kind": {
                            "type": "string",
                            "enum": [
                                "card_art_2d",
                                "character_rig_3d",
                                "hair_groom_atlas",
                                "gem_intaglio_relief",
                                "kinetic_ui_plate",
                                "weather_texture",
                                "voice_stem",
                                "music_stem"
                            ]
                        },
                        "lfs_object_sha256": { "type": "string", "minLength": 64, "maxLength": 64 },
                        "size_bytes": { "type": "integer", "minimum": 0 },
                        "license_tier": {
                            "type": "string",
                            "enum": [
                                "dev_placeholder_only",
                                "non_commercial_clone",
                                "clean_room_original"
                            ]
                        },
                        "lfs_pointer_text": { "type": "string" },
                        "commercial_fallback_id": { "type": ["string", "null"] },
                        "prompt_ref_id": { "type": "string" }
                    }
                }
            }
        }
    });

    vec![
        McpToolDescriptor {
            name: "lfs_distribution_gate".to_owned(),
            description: "Evaluate an LfsManifestV1 against dev (allow with replacement report) or commercial (fail-closed) policy.".to_owned(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["manifest", "profile"],
                "properties": {
                    "manifest": manifest_schema,
                    "profile": { "type": "string", "enum": ["dev", "commercial"] }
                }
            }),
        },
        McpToolDescriptor {
            name: "lfs_format_pointer".to_owned(),
            description: "Format a canonical Git-LFS v1 pointer text payload from a SHA-256 hex digest and byte size.".to_owned(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["sha256", "size_bytes"],
                "properties": {
                    "sha256": { "type": "string", "minLength": 64, "maxLength": 64 },
                    "size_bytes": { "type": "integer", "minimum": 0 }
                }
            }),
        },
        McpToolDescriptor {
            name: "lfs_manifest_stats".to_owned(),
            description: "Compute content-addressed storage, deduplication, and licensing tier statistics for an LfsManifestV1.".to_owned(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["manifest"],
                "properties": {
                    "manifest": manifest_schema
                }
            }),
        },
        McpToolDescriptor {
            name: "lfs_manifest_validate".to_owned(),
            description: "Validate schema version, pure-ASCII hygiene, SHA-256 format, Git-LFS pointer integrity, and mandatory voice fallback UUIDs.".to_owned(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["manifest"],
                "properties": {
                    "manifest": manifest_schema
                }
            }),
        },
    ]
}

fn jsonrpc_result(id: Value, result: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    })
    .to_string()
}

fn wrap_tool_payload(id: Value, value: &impl Serialize, is_error: bool) -> String {
    let serialized = match serde_json::to_string(value) {
        Ok(text) => text,
        Err(err) => {
            return jsonrpc_error(
                id,
                JSONRPC_INTERNAL_ERROR,
                format!("failed to serialize tool response: {err}"),
            );
        }
    };
    if serialized.len() > MAX_MCP_PAYLOAD_BYTES {
        return jsonrpc_error(
            id,
            JSONRPC_INTERNAL_ERROR,
            format!(
                "tool response exceeded max payload cap of {MAX_MCP_PAYLOAD_BYTES} bytes (got {})",
                serialized.len()
            ),
        );
    }
    jsonrpc_result(
        id,
        json!({
            "content": [
                {
                    "type": "text",
                    "text": serialized,
                }
            ],
            "isError": is_error,
        }),
    )
}

fn dispatch_tool_call(id: Value, params: Value) -> String {
    let parsed: ToolCallParams = match serde_json::from_value(params) {
        Ok(call) => call,
        Err(err) => {
            return jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                format!("invalid tools/call params: {err}"),
            );
        }
    };

    match parsed.name.as_str() {
        "lfs_manifest_stats" => {
            let req: ManifestStatsRequest = match serde_json::from_value(parsed.arguments) {
                Ok(req) => req,
                Err(err) => {
                    return jsonrpc_error(
                        id,
                        JSONRPC_INVALID_PARAMS,
                        format!("invalid lfs_manifest_stats arguments: {err}"),
                    );
                }
            };
            let stats = req.manifest.stats();
            wrap_tool_payload(id, &stats, false)
        }
        "lfs_manifest_validate" => {
            let req: ManifestValidateRequest = match serde_json::from_value(parsed.arguments) {
                Ok(req) => req,
                Err(err) => {
                    return jsonrpc_error(
                        id,
                        JSONRPC_INVALID_PARAMS,
                        format!("invalid lfs_manifest_validate arguments: {err}"),
                    );
                }
            };
            let report = req.manifest.validate();
            let is_error = !report.valid;
            wrap_tool_payload(id, &report, is_error)
        }
        "lfs_distribution_gate" => {
            let req: DistributionGateRequest = match serde_json::from_value(parsed.arguments) {
                Ok(req) => req,
                Err(err) => {
                    return jsonrpc_error(
                        id,
                        JSONRPC_INVALID_PARAMS,
                        format!("invalid lfs_distribution_gate arguments: {err}"),
                    );
                }
            };
            let report = evaluate_distribution_gate(&req.manifest, req.profile);
            let is_error = !report.allowed;
            wrap_tool_payload(id, &report, is_error)
        }
        "lfs_format_pointer" => {
            let req: FormatPointerRequest = match serde_json::from_value(parsed.arguments) {
                Ok(req) => req,
                Err(err) => {
                    return jsonrpc_error(
                        id,
                        JSONRPC_INVALID_PARAMS,
                        format!("invalid lfs_format_pointer arguments: {err}"),
                    );
                }
            };
            match format_lfs_pointer(&req.sha256, req.size_bytes) {
                Ok(lfs_pointer_text) => {
                    let response = FormatPointerResponse {
                        sha256: req.sha256,
                        size_bytes: req.size_bytes,
                        lfs_pointer_text,
                    };
                    wrap_tool_payload(id, &response, false)
                }
                Err(err) => jsonrpc_error(id, JSONRPC_INVALID_PARAMS, err.to_string()),
            }
        }
        unknown => jsonrpc_error(
            id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("unknown tool '{unknown}'"),
        ),
    }
}

/// Handles a single newline-delimited JSON-RPC 2.0 request line.
///
/// Returns `None` for empty lines and JSON-RPC notifications (requests without `id`).
#[must_use]
pub fn handle_json_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() > MAX_MCP_PAYLOAD_BYTES {
        return Some(jsonrpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            format!(
                "request exceeded max payload cap of {MAX_MCP_PAYLOAD_BYTES} bytes (got {})",
                trimmed.len()
            ),
        ));
    }

    let request: JsonRpcRequest = match serde_json::from_str(trimmed) {
        Ok(req) => req,
        Err(err) => {
            return Some(jsonrpc_error(
                Value::Null,
                JSONRPC_PARSE_ERROR,
                format!("parse error: {err}"),
            ));
        }
    };

    if request.jsonrpc != "2.0" {
        return Some(jsonrpc_error(
            request.id.unwrap_or(Value::Null),
            JSONRPC_INVALID_REQUEST,
            format!(
                "unsupported jsonrpc version '{}', expected '2.0'",
                request.jsonrpc
            ),
        ));
    }

    let id = request.id?;

    let response = match request.method.as_str() {
        "initialize" => jsonrpc_result(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ef-art-pipeline-manifest",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        ),
        "ping" => jsonrpc_result(id, json!({})),
        "tools/list" => jsonrpc_result(id, json!({ "tools": mcp_tool_descriptors() })),
        "tools/call" => dispatch_tool_call(id, request.params),
        unknown => jsonrpc_error(
            id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("unknown method '{unknown}'"),
        ),
    };

    Some(response)
}

/// Runs the framed newline-delimited stdio JSON-RPC 2.0 MCP loop until EOF.
pub fn serve_mcp<R: BufRead, W: Write>(reader: R, mut writer: W) -> io::Result<()> {
    for line_result in reader.lines() {
        let line = line_result?;
        if let Some(response) = handle_json_line(&line) {
            writer.write_all(response.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    Ok(())
}
