//! Pure-Rust stdio JSON-RPC 2.0 MCP server loop for Elysian Fields.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use crate::EngineMcpError;
use crate::tools::{call_tool, list_tool_definitions};

/// Supported MCP protocol version advertised on `initialize`.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

const ERR_PARSE_ERROR: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_INTERNAL_ERROR: i64 = -32603;

fn make_error_response(id: Value, code: i64, message: impl Into<String>) -> String {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    });
    payload.to_string()
}

fn make_result_response(id: Value, result: Value) -> String {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    });
    payload.to_string()
}

/// Processes a single JSON-RPC 2.0 message line and returns an optional response line.
///
/// Notifications (such as `notifications/initialized`) return `None`.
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

    // Notifications carry no `id` and never produce a response frame.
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
                    "name": "ef-engine-mcp",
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

    let args = match param_obj.get("arguments") {
        None | Some(Value::Null) => Value::Object(serde_json::Map::new()),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => {
            return make_error_response(
                id,
                ERR_INVALID_PARAMS,
                "parameter 'arguments' must be a JSON object",
            );
        }
    };

    match call_tool(tool_name, args) {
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
        Err(EngineMcpError::UnknownTool(name)) => {
            make_error_response(id, ERR_METHOD_NOT_FOUND, format!("unknown tool: {name}"))
        }
        Err(EngineMcpError::InvalidParams(msg)) => make_error_response(id, ERR_INVALID_PARAMS, msg),
        Err(EngineMcpError::Json(err)) => {
            make_error_response(id, ERR_INTERNAL_ERROR, format!("json error: {err}"))
        }
        Err(err) => make_result_response(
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

/// Runs the newline-delimited JSON-RPC 2.0 MCP server loop over `stdin` / `stdout`.
pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break;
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
